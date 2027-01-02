#![expect(deprecated)]

mod application;
#[rustfmt::skip]
mod config;
mod engine;
mod expression;
mod gettext;
mod model;
mod rt;
mod utils;
mod view;
mod widget;

use std::ops::ControlFlow;
use std::path::Path;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::OnceLock;

use adw::prelude::*;
use glib::clone;
use gtk::gio;
use gtk::glib;
use smart_default::SmartDefault;

use self::application::Application;
use self::gettext::gettext;

pub(crate) static APPLICATION_OPTS: OnceLock<ApplicationOptions> = OnceLock::new();
pub(crate) static KEYRING: OnceLock<oo7::Keyring> = OnceLock::new();

fn main() -> glib::ExitCode {
    let app = setup_cli(Application::default());

    // Command line handling
    app.connect_handle_local_options(|_, dict| {
        if dict.contains("version") {
            // Print version ...
            println!("pods {}", config::VERSION);
            // ... and exit application.
            ControlFlow::Break(glib::ExitCode::new(0))
        } else {
            let (log_level_filter, log_level) = match dict.lookup::<String>("log-level").unwrap() {
                Some(level) => match log::Level::from_str(&level) {
                    Ok(level) => (level.to_level_filter(), level),
                    Err(_) => {
                        eprintln!(
                            "Invalid log level “{level}”. Use one of: error, warn, info, debug, trace"
                        );
                        return ControlFlow::Break(glib::ExitCode::FAILURE);
                    }
                },
                // Standard log levels if not specified by user
                #[cfg(debug_assertions)]
                None => (log::LevelFilter::Debug, log::Level::Debug),
                #[cfg(not(debug_assertions))]
                None => (log::LevelFilter::Info, log::Level::Info),
            };

            let mut loggers: Vec<Box<dyn log::Log>> = Vec::new();

            let term_logger = simplelog::TermLogger::new(
                log_level_filter,
                simplelog::ConfigBuilder::new()
                    .add_filter_ignore_str("bollard")
                    .build(),
                simplelog::TerminalMode::Mixed,
                simplelog::ColorChoice::Auto,
            );
            loggers.push(term_logger);

            let syslog_formatter = syslog::Formatter3164 {
                facility: syslog::Facility::LOG_USER,
                hostname: None,
                process: String::from("pods"),
                pid: std::process::id(),
            };
            match syslog::unix(syslog_formatter.clone())
                .or_else(|_| syslog::unix_custom(syslog_formatter, "/run/systemd/journal/dev-log"))
            {
                Ok(logger) => {
                    loggers.push(Box::new(syslog::BasicLogger::new(logger)));
                }
                Err(_) => println!("Could not initialize syslog logging."),
            }

            multi_log::MultiLogger::init(loggers, log_level).unwrap();

            glib::log_set_writer_func(clone!(
                #[strong]
                log_level,
                move |glib_log_level, fields| {
                    if (glib_log_level == glib::LogLevel::Debug && log_level >= log::Level::Debug)
                        || (glib_log_level == glib::LogLevel::Info && log_level >= log::Level::Info)
                        || (glib_log_level == glib::LogLevel::Message
                            && log_level >= log::Level::Info)
                        || (glib_log_level == glib::LogLevel::Warning
                            && log_level >= log::Level::Warn)
                        || (glib_log_level == glib::LogLevel::Error
                            && log_level >= log::Level::Error)
                        || (glib_log_level == glib::LogLevel::Critical
                            && log_level >= log::Level::Error)
                    {
                        glib::log_writer_standard_streams(glib_log_level, fields);
                        glib::log_writer_journald(glib_log_level, fields);

                        glib::LogWriterOutput::Handled
                    } else {
                        glib::LogWriterOutput::Unhandled
                    }
                }
            ));

            adw::init().expect("Failed to init GTK/libadwaita");
            sourceview5::init();
            crate::init();

            // Prepare i18n
            gettextrs::bindtextdomain(config::GETTEXT_PACKAGE, localedir())
                .expect("Unable to bind the text domain");
            gettextrs::textdomain(config::GETTEXT_PACKAGE)
                .expect("Unable to switch to the text domain");

            glib::set_application_name(&gettext("Pods"));

            gio::resources_register(
                &gio::Resource::load(pkgdatadir().join("resources.gresource"))
                    .expect("Could not load gresource file"),
            );
            gio::resources_register(
                &gio::Resource::load(pkgdatadir().join("appdata-resources.gresource"))
                    .expect("Could not load gresource file"),
            );
            gio::resources_register(
                &gio::Resource::load(pkgdatadir().join("ui-resources.gresource"))
                    .expect("Could not load UI gresource file"),
            );

            APPLICATION_OPTS.set(ApplicationOptions::default()).unwrap();

            ControlFlow::Continue(())
        }
    });

    rt::Promise::new(async {
        match oo7::Keyring::new().await {
            Ok(keyring) => KEYRING.set(keyring).unwrap(),
            Err(e) => log::error!("Failed to start Secret Service: {e}"),
        }
    })
    .block_on();

    app.run()
}

/// Global options for the application
#[derive(Debug, SmartDefault)]
pub(crate) struct ApplicationOptions {
    #[default(glib::user_config_dir().join("pods"))]
    pub(crate) config_dir: PathBuf,
    #[default(glib::user_runtime_dir().join("podman").join("podman.sock"))]
    pub(crate) unix_socket_path: PathBuf,
}

fn setup_cli(app: Application) -> Application {
    app.add_main_option(
        "version",
        b'v'.into(),
        glib::OptionFlags::NONE,
        glib::OptionArg::None,
        &gettext("Prints application version"),
        None,
    );

    app.add_main_option(
        "log-level",
        b'l'.into(),
        glib::OptionFlags::NONE,
        glib::OptionArg::String,
        &gettext("Specify the minimum log level"),
        Some("error|warn|info|debug|trace"),
    );

    app
}

/// Directory containing the bundled data files (the GResource bundles).
///
/// When running as an AppImage the AppImage is mounted at a random location
/// exposed through the `APPDIR` environment variable, so the compiled-in
/// prefix does not point at the bundled files on the user's system. Resolve
/// the directory relative to the mount point in that case and fall back to
/// the compiled-in directory otherwise (native installs and Flatpak, where
/// the prefix is stable).
fn pkgdatadir() -> PathBuf {
    let appdir = std::env::var_os("APPDIR").map(PathBuf::from);
    appimage_share_dir(appdir.as_deref(), "pods")
        .filter(|dir| dir.join("resources.gresource").is_file())
        .unwrap_or_else(|| PathBuf::from(config::PKGDATADIR))
}

/// Directory containing the translations.
///
/// See [`pkgdatadir`] for why this is resolved relative to `APPDIR` when
/// running as an AppImage.
fn localedir() -> PathBuf {
    let appdir = std::env::var_os("APPDIR").map(PathBuf::from);
    appimage_share_dir(appdir.as_deref(), "locale")
        .unwrap_or_else(|| PathBuf::from(config::LOCALEDIR))
}

fn appimage_share_dir(appdir: Option<&Path>, component: &str) -> Option<PathBuf> {
    let dir = appdir?.join("usr").join("share").join(component);
    dir.is_dir().then_some(dir)
}

fn init() {
    model::init_gobjects();
    view::init_gobjects();
    widget::init_gobjects();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appimage_share_dir_is_none_without_appdir() {
        assert_eq!(appimage_share_dir(None, "pods"), None);
    }

    #[test]
    fn appimage_share_dir_resolves_below_appdir() {
        let root = std::env::temp_dir().join(format!("pods-appimage-test-{}", std::process::id()));
        let pods = root.join("usr").join("share").join("pods");
        std::fs::create_dir_all(&pods).unwrap();

        assert_eq!(appimage_share_dir(Some(&root), "pods"), Some(pods));
        assert_eq!(appimage_share_dir(Some(&root), "missing"), None);

        std::fs::remove_dir_all(&root).unwrap();
    }
}

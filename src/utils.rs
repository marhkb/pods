use std::fmt::Debug;
use std::ops::Deref;
use std::path::PathBuf;

use adw::prelude::*;
use ashpd::desktop::file_chooser::OpenFileRequest;
use ashpd::desktop::file_chooser::SaveFileRequest;
use ashpd::desktop::file_chooser::SelectedFiles;
use gtk::gio;
use gtk::glib;
use gtk::glib::clone;
use gtk::glib::clone::Downgrade;
use smart_default::SmartDefault;

use crate::APPLICATION_OPTS;
use crate::config;
use crate::gettext::gettext;
use crate::gettext::gettext_f;
use crate::gettext::ngettext;
use crate::rt;
use crate::view;

#[macro_export]
macro_rules! export_gobjects {
    ($($vis:vis use $path:path;)*) => {
        $(
            #[allow(unused)]
            $vis use $path;
        )*

        pub(super) fn init_gobjects() {
            $(<$path as gtk::glib::types::StaticType>::static_type();)*
        }
    };
}

#[macro_export]
macro_rules! monad_boxed_type {
    ($vis:vis $boxed:ident($type:ty) $(impls $($trait:tt),+)? $(is $($prop:tt),+)?) => {
        pastey::paste! {
            #[derive(Clone, glib::Boxed, $($($trait),+)?)]
            #[boxed_type(name = "Pds" $boxed "", $($($prop),+)?)]
            $vis struct $boxed($type);
        }

        impl std::ops::Deref for $boxed {
            type Target = $type;

            fn deref(&self) -> &Self::Target {
                &self.0
            }
        }

        impl std::ops::DerefMut for $boxed {
            fn deref_mut(&mut self) -> &mut Self::Target {
                &mut self.0
            }
        }

        impl From<$boxed> for $type {
            fn from(boxed: $boxed) -> Self {
                boxed.0
            }
        }

        impl From<$type> for $boxed {
            fn from(inner: $type) -> Self {
                Self(inner)
            }
        }
    };
}

pub(crate) fn config_dir() -> &'static PathBuf {
    &APPLICATION_OPTS.get().unwrap().config_dir
}

pub(crate) fn unix_socket_url() -> String {
    format!(
        "unix://{}",
        APPLICATION_OPTS
            .get()
            .unwrap()
            .unix_socket_path
            .to_str()
            .unwrap()
    )
}

#[derive(Debug, SmartDefault)]
pub(crate) struct DesktopSettings(
    #[default(gio::Settings::new("org.gnome.desktop.interface"))] gio::Settings,
);

impl Deref for DesktopSettings {
    type Target = gio::Settings;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

#[derive(Debug, SmartDefault)]
pub(crate) struct PodsSettings(#[default(gio::Settings::new(config::APP_ID))] gio::Settings);

impl Deref for PodsSettings {
    type Target = gio::Settings;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

pub(crate) fn human_friendly_duration(mut seconds: i64) -> String {
    let hours = seconds / (60 * 60);
    if hours > 0 {
        seconds %= 60 * 60;
        let minutes = seconds / 60;
        if minutes > 0 {
            seconds %= 60;
            gettext_f("{} h {} min {} s", [hours, minutes, seconds])
        } else {
            gettext_f("{} h {} s", [hours, seconds])
        }
    } else {
        let minutes = seconds / 60;
        if minutes > 0 {
            seconds %= 60;
            if seconds > 0 {
                gettext_f("{} min {} s", [minutes, seconds])
            } else {
                gettext_f("{} min", [minutes])
            }
        } else {
            gettext_f("{} s", [seconds])
        }
    }
}

fn normalize_unix_timestamp(timestamp: i64) -> i64 {
    let abs = timestamp.unsigned_abs();
    if abs >= 1_000_000_000_000_000_000 {
        timestamp / 1_000_000_000
    } else if abs >= 1_000_000_000_000_000 {
        timestamp / 1_000_000
    } else if abs >= 1_000_000_000_000 {
        timestamp / 1_000
    } else {
        timestamp
    }
}

pub(crate) fn date_time_from_unix_local(timestamp: i64) -> Option<glib::DateTime> {
    let normalized = normalize_unix_timestamp(timestamp);
    match glib::DateTime::from_unix_local(normalized) {
        Ok(date_time) => Some(date_time),
        Err(err) => {
            log::warn!(
                "Invalid unix timestamp '{timestamp}' (normalized to '{normalized}'): {err}"
            );
            None
        }
    }
}

pub(crate) fn timespan_now(timestamp: i64) -> glib::TimeSpan {
    let now = glib::DateTime::now_utc().unwrap();
    now.difference(
        &date_time_from_unix_local(timestamp)
            // Keep UI stable when podman returns an invalid/out-of-range timestamp.
            .unwrap_or_else(|| now.clone()),
    )
}

pub(crate) fn human_friendly_timespan(timespan: glib::TimeSpan) -> String {
    let minutes = timespan.as_minutes();
    let hours = timespan.as_hours();

    if minutes < 1 {
        gettext("a few seconds")
    } else if minutes < 60 {
        ngettext("{} minute", "{} minutes", minutes as u32)
    } else if hours < 24 {
        ngettext("{} hour", "{} hours", hours as u32)
    } else {
        let days = timespan.as_days();
        ngettext("{} day", "{} days", days as u32)
    }
}

pub(crate) fn format_ago(timespan: glib::TimeSpan) -> String {
    // Translators: Example: {3 hours} ago, {a few seconds} ago
    gettext_f("{} ago", [human_friendly_timespan(timespan)])
}

pub(crate) fn format_id(id: &str) -> &str {
    let start = id.find(':').map(|pos| pos + 1).unwrap_or(0);
    let end = (start + 12).min(id.len());
    &id[start..end]
}

pub(crate) fn format_if_id(name: &str) -> &str {
    as_id(name).map(|id| &id[..12]).unwrap_or(name)
}

pub(crate) fn application() -> crate::Application {
    gio::Application::default()
        .unwrap()
        .downcast::<crate::Application>()
        .unwrap()
}

pub(crate) fn main_window() -> view::Window {
    application().main_window()
}

pub(crate) fn root<W: IsA<gtk::Widget>>(widget: &W) -> gtk::Window {
    widget.root().unwrap().downcast::<gtk::Window>().unwrap()
}

pub(crate) fn show_toast<W: IsA<gtk::Widget>>(widget: &W, title: impl Into<glib::GString>) {
    ancestor::<adw::ToastOverlay>(widget).add_toast(
        adw::Toast::builder()
            .title(title)
            .timeout(3)
            .priority(adw::ToastPriority::High)
            .build(),
    );
}

/// Shows a toast with a button that opens a dialog containing the full error message, as toasts
/// ellipsize long titles.
pub(crate) fn show_error_toast<W: IsA<gtk::Widget>>(widget: &W, title: &str, msg: &str) {
    let toast_overlay = ancestor::<adw::ToastOverlay>(widget);

    let toast = adw::Toast::builder()
        .title(format!("{title}: {msg}"))
        // Error messages may contain arbitrary characters like `<` or `&`.
        .use_markup(false)
        .button_label(gettext("_Details"))
        .timeout(5)
        .priority(adw::ToastPriority::High)
        .build();

    toast.connect_button_clicked(clone!(
        #[weak]
        toast_overlay,
        #[to_owned]
        title,
        #[to_owned]
        msg,
        move |_| show_error_dialog(&toast_overlay, &title, &msg)
    ));

    toast_overlay.add_toast(toast);
}

fn show_error_dialog<W: IsA<gtk::Widget>>(widget: &W, title: &str, msg: &str) {
    let label = gtk::Label::builder()
        .label(msg)
        .selectable(true)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .xalign(0.0)
        .build();

    let dialog = adw::AlertDialog::builder()
        .heading(title)
        .extra_child(&label)
        .build();

    dialog.add_response("close", &gettext("_Close"));
    dialog.set_default_response(Some("close"));
    dialog.set_close_response("close");
    // Otherwise, the label receives the initial focus, which selects its whole text.
    dialog.set_focus(dialog.default_widget().as_ref());

    dialog.present(Some(widget));
}

pub(crate) fn try_ancestor<A: IsA<gtk::Widget>>(widget: &impl IsA<gtk::Widget>) -> Option<A> {
    widget.ancestor(A::static_type()).and_downcast()
}

pub(crate) fn ancestor<A: IsA<gtk::Widget>>(widget: &impl IsA<gtk::Widget>) -> A {
    try_ancestor(widget).unwrap()
}

pub(crate) fn try_navigation_view(widget: &impl IsA<gtk::Widget>) -> Option<adw::NavigationView> {
    try_ancestor(widget)
}

pub(crate) fn navigation_view(widget: &impl IsA<gtk::Widget>) -> adw::NavigationView {
    ancestor(widget)
}

pub(crate) fn format_option<'a, T>(option: Option<T>) -> String
where
    T: AsRef<str> + 'a,
{
    option.map(|t| String::from(t.as_ref())).unwrap_or_else(||
            // Translators: This string will be shown when a property of an entity like an image is null.
            gettext("<none>"))
}

pub(crate) fn format_iter<'a, I, T>(iter: I, sep: &str) -> String
where
    I: IntoIterator<Item = &'a T>,
    T: AsRef<str> + ?Sized + 'a,
{
    format_option(format_iter_or_none(iter, sep))
}

pub(crate) fn format_iter_or_none<'a, I, T>(iter: I, sep: &str) -> Option<String>
where
    I: IntoIterator<Item = &'a T>,
    T: AsRef<str> + ?Sized + 'a,
{
    let mut iter = iter.into_iter();
    iter.next().map(|first| {
        Some(first)
            .into_iter()
            .chain(iter)
            .map(|some| some.as_ref())
            .collect::<Vec<_>>()
            .join(sep)
    })
}

pub(crate) fn css_classes<W: IsA<gtk::Widget>>(widget: &W) -> Vec<String> {
    widget
        .css_classes()
        .iter()
        .map(glib::GString::to_string)
        .collect::<Vec<_>>()
}

pub(crate) struct ChildIter(Option<gtk::Widget>);
impl<W: IsA<gtk::Widget>> From<&W> for ChildIter {
    fn from(widget: &W) -> Self {
        Self(widget.first_child())
    }
}
impl Iterator for ChildIter {
    type Item = gtk::Widget;

    fn next(&mut self) -> Option<Self::Item> {
        let r = self.0.take();
        self.0 = r.as_ref().and_then(|widget| widget.next_sibling());
        r
    }
}

pub(crate) fn unparent_children<W: IsA<gtk::Widget>>(widget: &W) {
    ChildIter::from(widget).for_each(|child| child.unparent());
}

pub(crate) async fn show_open_file_dialog<W, F>(request: OpenFileRequest, widget: &W, op: F)
where
    W: IsA<gtk::Widget> + Downgrade<Weak = glib::WeakRef<W>>,
    F: Fn(SelectedFiles) + 'static,
{
    show_file_dialog(
        rt::Promise::new(async move { request.send().await.and_then(|files| files.response()) })
            .exec()
            .await,
        widget,
        op,
    );
}

pub(crate) async fn show_save_file_dialog<W, F>(request: SaveFileRequest, widget: &W, op: F)
where
    W: IsA<gtk::Widget> + Downgrade<Weak = glib::WeakRef<W>>,
    F: Fn(SelectedFiles) + 'static,
{
    show_file_dialog(
        rt::Promise::new(async move { request.send().await.and_then(|files| files.response()) })
            .exec()
            .await,
        widget,
        op,
    );
}

fn show_file_dialog<W, F>(files: Result<SelectedFiles, ashpd::Error>, widget: &W, op: F)
where
    W: IsA<gtk::Widget>,
    F: Fn(SelectedFiles),
{
    match files {
        Ok(files) => op(files),
        Err(e) => {
            if !matches!(
                &e,
                ashpd::Error::Portal(ashpd::PortalError::Cancelled(_))
                    | ashpd::Error::Response(ashpd::desktop::ResponseError::Cancelled)
            ) {
                log::warn!("File chooser portal request failed: {e}");
                show_error_toast(
                    widget,
                    &gettext("Could not open file dialog"),
                    &e.to_string(),
                );
            }
        }
    }
}

pub(crate) fn as_id(name: &str) -> Option<&str> {
    name.split_once(':')
        .map(|(_, id)| id)
        .or(Some(name))
        .filter(|name| {
            name.len() == 64
                && name
                    .chars()
                    .all(|c| c.to_ascii_lowercase().is_ascii_hexdigit())
        })
}

pub(crate) fn format_volume_name(name: &str) -> &str {
    as_id(name).map(format_id).unwrap_or(name)
}

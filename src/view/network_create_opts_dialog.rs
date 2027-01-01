use std::cell::OnceCell;

use adw::prelude::*;
use adw::subclass::prelude::*;
use glib::Properties;
use gtk::CompositeTemplate;
use gtk::glib;

use crate::engine;
use crate::gettext::gettext;
use crate::model;
use crate::view;
use crate::widget;

const ACTION_CREATE_NETWORK: &str = "network-create-opts-dialog.create-network";

mod imp {
    use super::*;

    #[derive(Default, Properties, CompositeTemplate)]
    #[properties(wrapper_type = super::NetworkCreateOptsDialog)]
    #[template(resource = "/com/github/marhkb/Pods/ui/view/network_create_opts_dialog.ui")]
    pub(crate) struct NetworkCreateOptsDialog {
        #[property(get, set, construct_only, nullable)]
        pub(super) client: glib::WeakRef<model::Client>,

        #[property(get, set, construct_only)]
        pub(super) opts: OnceCell<model::BoxedNetworkCreateOpts>,

        #[template_child]
        pub(super) name_entry_row: TemplateChild<widget::RandomNameEntryRow>,
        #[template_child]
        pub(super) driver_combo_row: TemplateChild<adw::ComboRow>,
        #[template_child]
        pub(super) network_interface_entry_row: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub(super) subnet_entry_row: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub(super) gateway_entry_row: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub(super) ipv6_switch_row: TemplateChild<adw::SwitchRow>,
        #[template_child]
        pub(super) internal_switch_row: TemplateChild<adw::SwitchRow>,
        #[template_child]
        pub(super) dns_switch_row: TemplateChild<adw::SwitchRow>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for NetworkCreateOptsDialog {
        const NAME: &'static str = "PdsNetworkCreateOptsDialog";
        type Type = super::NetworkCreateOptsDialog;
        type ParentType = adw::Dialog;

        fn class_init(klass: &mut Self::Class) {
            klass.bind_template();
            klass.bind_template_callbacks();

            klass.install_action(ACTION_CREATE_NETWORK, None, |widget, _, _| {
                widget.close_and_create();
            });
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for NetworkCreateOptsDialog {
        fn properties() -> &'static [glib::ParamSpec] {
            Self::derived_properties()
        }

        fn set_property(&self, id: usize, value: &glib::Value, pspec: &glib::ParamSpec) {
            self.derived_set_property(id, value, pspec);
        }

        fn property(&self, id: usize, pspec: &glib::ParamSpec) -> glib::Value {
            self.derived_property(id, pspec)
        }

        fn constructed(&self) {
            self.parent_constructed();

            let opts = self.obj().opts();

            self.name_entry_row.set_text(&opts.name);
            if let Some(position) = self
                .driver_combo_row
                .model()
                .and_downcast::<gtk::StringList>()
                .map(|drivers| drivers.find(&opts.driver))
                .filter(|position| *position != u32::MAX)
            {
                self.driver_combo_row.set_selected(position);
            }
            self.network_interface_entry_row
                .set_text(opts.network_interface.as_deref().unwrap_or_default());
            self.subnet_entry_row
                .set_text(opts.subnet.as_deref().unwrap_or_default());
            self.gateway_entry_row
                .set_text(opts.gateway.as_deref().unwrap_or_default());
            self.ipv6_switch_row.set_active(opts.ipv6);
            self.internal_switch_row.set_active(opts.internal);
            self.dns_switch_row.set_active(opts.dns);
        }
    }

    impl WidgetImpl for NetworkCreateOptsDialog {}

    impl AdwDialogImpl for NetworkCreateOptsDialog {}

    #[gtk::template_callbacks]
    impl NetworkCreateOptsDialog {
        #[template_callback]
        fn on_name_entry_row_notify_text(&self) {
            self.obj().action_set_enabled(
                ACTION_CREATE_NETWORK,
                !self.name_entry_row.text().trim().is_empty(),
            );
        }

        #[template_callback]
        fn interface_title(_: &super::NetworkCreateOptsDialog, selected: u32) -> String {
            if selected == 0 {
                gettext("Bridge Name")
            } else {
                gettext("Parent Interface")
            }
        }

        #[template_callback]
        fn is_bridge(_: &super::NetworkCreateOptsDialog, selected: u32) -> bool {
            selected == 0
        }

        #[template_callback]
        fn is_not_empty(_: &super::NetworkCreateOptsDialog, text: &str) -> bool {
            !text.trim().is_empty()
        }
    }
}

glib::wrapper! {
    pub(crate) struct NetworkCreateOptsDialog(ObjectSubclass<imp::NetworkCreateOptsDialog>)
        @extends gtk::Widget, adw::Dialog,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::ShortcutManager;
}

impl From<&model::Client> for NetworkCreateOptsDialog {
    fn from(value: &model::Client) -> Self {
        Self::new(value, None)
    }
}

impl NetworkCreateOptsDialog {
    pub(crate) fn new(client: &model::Client, opts: Option<model::BoxedNetworkCreateOpts>) -> Self {
        glib::Object::builder()
            .property("client", client)
            .property("opts", opts.unwrap_or_default())
            .build()
    }

    pub(crate) fn close_and_create(&self) {
        self.close();

        let Some(actions) = self.client().map(|client| client.actions()) else {
            return;
        };

        view::ActionDialog::from(&actions.create_network(self.create_opts())).present(Some(self));
    }

    fn create_opts(&self) -> engine::opts::NetworkCreateOpts {
        let imp = self.imp();

        let driver = imp
            .driver_combo_row
            .selected_item()
            .and_downcast::<gtk::StringObject>()
            .unwrap()
            .string();

        engine::opts::NetworkCreateOpts {
            dns: imp.dns_switch_row.is_active() && driver == "bridge",
            driver: driver.into(),
            gateway: entry_text(&imp.gateway_entry_row),
            internal: imp.internal_switch_row.is_active(),
            ipv6: imp.ipv6_switch_row.is_active(),
            name: imp.name_entry_row.text().trim().to_owned(),
            network_interface: entry_text(&imp.network_interface_entry_row),
            subnet: entry_text(&imp.subnet_entry_row),
        }
    }
}

fn entry_text(entry_row: &adw::EntryRow) -> Option<String> {
    Some(entry_row.text().trim().to_owned()).filter(|text| !text.is_empty())
}

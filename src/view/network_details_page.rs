use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use glib::Properties;
use glib::clone;
use glib::closure;
use glib::property::PropertySet;
use gtk::CompositeTemplate;
use gtk::gdk;
use gtk::glib;

use crate::expression::BoolExpressionExt;
use crate::gettext::gettext;
use crate::gettext::gettext_f;
use crate::model;
use crate::utils;
use crate::view;

const ACTION_COPY_NAME_TO_CLIPBOARD: &str = "network-details-page.copy-name-to-clipboard";
const ACTION_COPY_ID_TO_CLIPBOARD: &str = "network-details-page.copy-id-to-clipboard";
const ACTION_INSPECT_NETWORK: &str = "network-details-page.inspect-network";
const ACTION_DELETE_NETWORK: &str = "network-details-page.delete-network";

mod imp {
    use super::*;

    #[derive(Debug, Default, Properties, CompositeTemplate)]
    #[properties(wrapper_type = super::NetworkDetailsPage)]
    #[template(resource = "/com/github/marhkb/Pods/ui/view/network_details_page.ui")]
    pub(crate) struct NetworkDetailsPage {
        #[property(get, set = Self::set_network, construct, explicit_notify, nullable)]
        pub(super) network: glib::WeakRef<model::Network>,

        #[template_child]
        pub(super) created_row: TemplateChild<adw::ActionRow>,
        #[template_child]
        pub(super) subnets_group: TemplateChild<adw::PreferencesGroup>,
        #[template_child]
        pub(super) subnets_list_box: TemplateChild<gtk::ListBox>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for NetworkDetailsPage {
        const NAME: &'static str = "PdsNetworkDetailsPage";
        type Type = super::NetworkDetailsPage;
        type ParentType = adw::NavigationPage;

        fn class_init(klass: &mut Self::Class) {
            klass.bind_template();
            klass.bind_template_callbacks();

            klass.install_action(ACTION_COPY_NAME_TO_CLIPBOARD, None, |widget, _, _| {
                widget.copy_name_to_clipboard();
            });

            klass.install_action(ACTION_COPY_ID_TO_CLIPBOARD, None, |widget, _, _| {
                widget.copy_id_to_clipboard();
            });

            klass.install_action_async(ACTION_INSPECT_NETWORK, None, async |widget, _, _| {
                widget.show_inspection().await;
            });

            klass.install_action_async(ACTION_DELETE_NETWORK, None, async |widget, _, _| {
                widget.delete_network().await;
            });

            klass.add_binding_action(
                gdk::Key::N,
                gdk::ModifierType::CONTROL_MASK,
                view::ContainersGroup::action_create_container(),
            );
            klass.install_action_async(
                view::ContainersGroup::action_create_container(),
                None,
                async |widget, _, _| {
                    widget.create_container().await;
                },
            );
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for NetworkDetailsPage {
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

            let obj = &*self.obj();

            let network_expr = Self::Type::this_expression("network");
            let can_delete_expr = network_expr
                .chain_property::<model::Network>("default")
                .or(network_expr.chain_property::<model::Network>("to-be-deleted"))
                .not();

            can_delete_expr.watch(
                Some(obj),
                clone!(
                    #[weak]
                    obj,
                    #[strong]
                    can_delete_expr,
                    move || obj.action_set_enabled(
                        ACTION_DELETE_NETWORK,
                        can_delete_expr
                            .evaluate_as::<bool, _>(Some(&obj))
                            .unwrap_or(false),
                    )
                ),
            );

            gtk::ClosureExpression::new::<String>(
                &[
                    &Self::Type::this_expression("root")
                        .chain_property::<gtk::Window>("application")
                        .chain_property::<crate::Application>("ticks"),
                    &network_expr.chain_property::<model::Network>("created-at"),
                ],
                closure!(|_: Self::Type, _ticks: u64, created_at: i64| {
                    utils::format_ago(utils::timespan_now(created_at))
                }),
            )
            .bind(&*self.created_row, "subtitle", Some(obj));
        }
    }

    impl WidgetImpl for NetworkDetailsPage {}

    impl NavigationPageImpl for NetworkDetailsPage {}

    #[gtk::template_callbacks]
    impl NetworkDetailsPage {
        #[template_callback]
        fn format_enabled(_: &super::NetworkDetailsPage, enabled: bool) -> String {
            if enabled {
                gettext("Enabled")
            } else {
                gettext("Disabled")
            }
        }

        #[template_callback]
        fn not(_: &super::NetworkDetailsPage, value: bool) -> bool {
            !value
        }

        pub(super) fn set_network(&self, value: Option<&model::Network>) {
            let obj = &*self.obj();
            if obj.network().as_ref() == value {
                return;
            }

            self.subnets_list_box.remove_all();
            self.subnets_group.set_visible(false);

            if let Some(network) = value {
                let subnets = network.subnets();
                self.subnets_group.set_visible(!subnets.is_empty());
                subnets.iter().for_each(|subnet| {
                    self.subnets_list_box.append(
                        &adw::ActionRow::builder()
                            .title(&subnet.subnet)
                            .subtitle(
                                subnet
                                    .gateway
                                    .as_ref()
                                    .map(|gateway| gettext_f("Gateway: {}", [gateway]))
                                    .unwrap_or_else(|| gettext("No Gateway")),
                            )
                            .build(),
                    );
                });

                let handler_id_ref = Rc::new(RefCell::new(None));
                let handler_id = network.connect_deleted(clone!(
                    #[weak]
                    obj,
                    #[strong]
                    handler_id_ref,
                    move |network| {
                        network.disconnect(handler_id_ref.take().unwrap());

                        utils::show_toast(
                            &obj,
                            gettext_f("Network “{}” has been deleted", [network.name()]),
                        );

                        let navigation_view = utils::navigation_view(&obj);
                        navigation_view.pop_to_page(&obj);
                        navigation_view.pop();
                    }
                ));
                handler_id_ref.set(Some(handler_id));
            }

            self.network.set(value);
            obj.notify("network");
        }
    }
}

glib::wrapper! {
    pub(crate) struct NetworkDetailsPage(ObjectSubclass<imp::NetworkDetailsPage>)
        @extends gtk::Widget, adw::NavigationPage,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl From<&model::Network> for NetworkDetailsPage {
    fn from(network: &model::Network) -> Self {
        glib::Object::builder().property("network", network).build()
    }
}

impl NetworkDetailsPage {
    fn copy_to_clipboard<F: Fn(&model::Network) -> String>(&self, op: F) {
        let Some(network) = self.network() else {
            return;
        };
        self.display().clipboard().set_text(&op(&network));

        utils::show_toast(self, gettext("Copied to clipboard"));
    }

    pub(crate) fn copy_name_to_clipboard(&self) {
        self.copy_to_clipboard(model::Network::name);
    }

    pub(crate) fn copy_id_to_clipboard(&self) {
        self.copy_to_clipboard(model::Network::id);
    }

    pub(crate) async fn show_inspection(&self) {
        self.exec_action(async || {
            let Some(network) = self.network() else {
                return;
            };

            let weak_ref = glib::WeakRef::new();
            weak_ref.set(Some(&network));

            utils::navigation_view(self).push(&view::ScalableTextViewPage::from(
                view::Entity::Network(weak_ref),
            ));
        })
        .await;
    }

    pub(crate) async fn delete_network(&self) {
        self.exec_action(async || {
            view::network::delete_network_show_confirmation(self, self.network().as_ref()).await;
        })
        .await;
    }

    pub(crate) async fn create_container(&self) {
        self.exec_action(async || {
            view::network::create_container(self, self.network());
        })
        .await;
    }

    async fn exec_action<F: AsyncFn()>(&self, op: F) {
        if utils::navigation_view(self)
            .visible_page()
            .is_some_and(|page| &page == self)
        {
            op().await;
        }
    }
}

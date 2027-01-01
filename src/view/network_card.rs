use std::cell::RefCell;

use adw::prelude::*;
use adw::subclass::prelude::*;
use glib::Properties;
use glib::clone;
use glib::closure;
use gtk::CompositeTemplate;
use gtk::gdk;
use gtk::glib;

use crate::expression::BoolExpressionExt;
use crate::expression::ExpressionExt;
use crate::gettext::gettext;
use crate::gettext::gettext_f;
use crate::model;
use crate::model::SelectableExt;
use crate::model::SelectableListExt;
use crate::utils;
use crate::view;

const ACTION_DELETE_NETWORK: &str = "network-card.delete-network";

mod imp {
    use super::*;

    #[derive(Debug, Default, Properties, CompositeTemplate)]
    #[properties(wrapper_type = super::NetworkCard)]
    #[template(resource = "/com/github/marhkb/Pods/ui/view/network_card.ui")]
    pub(crate) struct NetworkCard {
        pub(super) bindings: RefCell<Vec<glib::Binding>>,

        #[property(get, set, construct, nullable)]
        pub(super) network: glib::WeakRef<model::Network>,

        #[template_child]
        pub(super) name_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub(super) delete_select_stack: TemplateChild<gtk::Stack>,
        #[template_child]
        pub(super) selection_check_button: TemplateChild<gtk::CheckButton>,
        #[template_child]
        pub(super) public_box: TemplateChild<gtk::Box>,
        #[template_child]
        pub(super) public_icon: TemplateChild<gtk::Image>,
        #[template_child]
        pub(super) dns_box: TemplateChild<gtk::Box>,
        #[template_child]
        pub(super) dns_icon: TemplateChild<gtk::Image>,
        #[template_child]
        pub(super) ipv6_box: TemplateChild<gtk::Box>,
        #[template_child]
        pub(super) ipv6_icon: TemplateChild<gtk::Image>,
        #[template_child]
        pub(super) subnets_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub(super) containers_stack: TemplateChild<gtk::Stack>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for NetworkCard {
        const NAME: &'static str = "PdsNetworkCard";
        type Type = super::NetworkCard;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.bind_template();
            klass.bind_template_callbacks();

            klass.set_css_name("networkcard");

            klass.install_action_async(ACTION_DELETE_NETWORK, None, async |widget, _, _| {
                widget.delete_network().await;
            });
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for NetworkCard {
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
            let default_expr = network_expr.chain_property::<model::Network>("default");
            let to_be_deleted_expr = network_expr.chain_property::<model::Network>("to-be-deleted");

            gtk::ClosureExpression::new::<String>(
                [
                    network_expr
                        .chain_property::<model::Network>("name")
                        .upcast_ref(),
                    to_be_deleted_expr.upcast_ref(),
                ],
                closure!(|_: Self::Type, name: String, to_be_deleted: bool| {
                    if to_be_deleted {
                        format!("<s>{name}</s>")
                    } else {
                        name
                    }
                }),
            )
            .bind(&*self.name_label, "label", Some(obj));

            network_expr
                .chain_property::<model::Network>("network-list")
                .chain_property::<model::NetworkList>("selection-mode")
                .map(|selection_mode: bool| {
                    if selection_mode { "select" } else { "delete" }.to_owned()
                })
                .bind(&*self.delete_select_stack, "visible-child-name", Some(obj));

            // Networks that are predefined by the engine cannot be deleted.
            default_expr
                .not()
                .bind(&*self.selection_check_button, "sensitive", Some(obj));

            obj.bind_badge(
                &network_expr
                    .chain_property::<model::Network>("internal")
                    .not(),
                &self.public_box,
                &self.public_icon,
            );
            obj.bind_badge(
                network_expr.chain_property::<model::Network>("dns"),
                &self.dns_box,
                &self.dns_icon,
            );
            obj.bind_badge(
                network_expr.chain_property::<model::Network>("ipv6"),
                &self.ipv6_box,
                &self.ipv6_icon,
            );

            network_expr
                .chain_property::<model::Network>("subnets")
                .map(|subnets: model::BoxedNetworkSubnets| {
                    if subnets.is_empty() {
                        gettext("No Subnets")
                    } else {
                        utils::format_iter(subnets.iter().map(|subnet| &subnet.subnet), "\n")
                    }
                })
                .bind(&*self.subnets_label, "label", Some(obj));

            network_expr
                .chain_property::<model::Network>("containers")
                .chain_property::<model::SimpleContainerList>("len")
                .map(|len: u32| {
                    if len > 0 {
                        "containers"
                    } else {
                        "no-containers"
                    }
                    .to_owned()
                })
                .bind(&*self.containers_stack, "visible-child-name", Some(obj));

            let can_delete_expr = default_expr.or(&to_be_deleted_expr).not();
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
        }

        fn dispose(&self) {
            utils::unparent_children(&*self.obj());
        }
    }

    impl WidgetImpl for NetworkCard {}

    #[gtk::template_callbacks]
    impl NetworkCard {
        #[template_callback]
        fn on_mouse_1_released(gesture_click: &gtk::GestureClick) {
            gesture_click.set_state(gtk::EventSequenceState::Claimed);
            gesture_click
                .widget()
                .unwrap()
                .downcast::<<Self as ObjectSubclass>::Type>()
                .unwrap()
                .activate();
        }

        #[template_callback]
        fn on_key_pressed(
            &self,
            key: gdk::Key,
            _: u32,
            _: gdk::ModifierType,
            _: &gtk::EventControllerKey,
        ) -> glib::Propagation {
            if matches!(key, gdk::Key::Return | gdk::Key::KP_Enter) {
                self.obj().activate();
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        }

        #[template_callback]
        fn on_notify_network(&self) {
            let mut bindings = self.bindings.borrow_mut();
            while let Some(binding) = bindings.pop() {
                binding.unbind();
            }

            let obj = &*self.obj();

            if let Some(network) = obj.network() {
                let binding = network
                    .bind_property("selected", &*self.selection_check_button, "active")
                    .flags(glib::BindingFlags::SYNC_CREATE | glib::BindingFlags::BIDIRECTIONAL)
                    .build();

                bindings.push(binding);

                obj.update_property(&[gtk::accessible::Property::Label(&gettext_f(
                    "Network “{}”",
                    [network.name()],
                ))]);
            }
        }
    }
}

glib::wrapper! {
    pub(crate) struct NetworkCard(ObjectSubclass<imp::NetworkCard>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl From<&model::Network> for NetworkCard {
    fn from(network: &model::Network) -> Self {
        glib::Object::builder().property("network", network).build()
    }
}

impl NetworkCard {
    pub(crate) fn activate(&self) {
        if let Some(network) = self.network().as_ref() {
            if network
                .network_list()
                .map(|network_list| network_list.is_selection_mode())
                .unwrap_or(false)
            {
                if !network.default() {
                    network.select();
                }
            } else {
                utils::navigation_view(self).push(&view::NetworkDetailsPage::from(network));
            }
        }
    }

    pub(crate) async fn delete_network(&self) {
        view::network::delete_network_show_confirmation(self, self.network().as_ref()).await;
    }

    fn bind_badge(
        &self,
        enabled_expr: impl AsRef<gtk::Expression>,
        badge: &gtk::Box,
        icon: &gtk::Image,
    ) {
        let enabled_expr = enabled_expr.as_ref();

        enabled_expr
            .map(|enabled: bool| {
                if enabled {
                    "success-small-symbolic"
                } else {
                    "error-small-symbolic"
                }
                .to_owned()
            })
            .bind(icon, "icon-name", Some(self));

        let css_classes = utils::css_classes(badge);
        enabled_expr
            .map(move |enabled: bool| {
                css_classes
                    .iter()
                    .cloned()
                    .chain(Some(
                        if enabled {
                            "network-feature-enabled"
                        } else {
                            "network-feature-disabled"
                        }
                        .to_owned(),
                    ))
                    .collect::<Vec<_>>()
            })
            .bind(badge, "css-classes", Some(self));

        enabled_expr
            .map(|enabled: bool| {
                if enabled {
                    gettext("Enabled")
                } else {
                    gettext("Disabled")
                }
            })
            .bind(badge, "tooltip-text", Some(self));
    }
}

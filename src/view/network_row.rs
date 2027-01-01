use std::cell::RefCell;

use adw::prelude::*;
use adw::subclass::prelude::*;
use glib::Properties;
use glib::clone;
use glib::closure;
use gtk::CompositeTemplate;
use gtk::glib;

use crate::expression::BoolExpressionExt;
use crate::expression::ExpressionExt;
use crate::gettext::gettext_f;
use crate::model;
use crate::model::SelectableExt;
use crate::model::SelectableListExt;
use crate::utils;
use crate::view;

const ACTION_DELETE_NETWORK: &str = "network-row.delete-network";

mod imp {
    use super::*;

    #[derive(Debug, Default, Properties, CompositeTemplate)]
    #[properties(wrapper_type = super::NetworkRow)]
    #[template(resource = "/com/github/marhkb/Pods/ui/view/network_row.ui")]
    pub(crate) struct NetworkRow {
        pub(super) bindings: RefCell<Vec<glib::Binding>>,

        #[property(get, set = Self::set_network, construct, explicit_notify, nullable)]
        pub(super) network: glib::WeakRef<model::Network>,

        #[template_child]
        pub(super) check_button_revealer: TemplateChild<gtk::Revealer>,
        #[template_child]
        pub(super) check_button: TemplateChild<gtk::CheckButton>,
        #[template_child]
        pub(super) name_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub(super) description_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub(super) containers_count_bar: TemplateChild<view::ContainersCountBar>,
        #[template_child]
        pub(super) end_box_revealer: TemplateChild<gtk::Revealer>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for NetworkRow {
        const NAME: &'static str = "PdsNetworkRow";
        type Type = super::NetworkRow;
        type ParentType = gtk::ListBoxRow;

        fn class_init(klass: &mut Self::Class) {
            klass.bind_template();

            klass.install_action("network-row.activate", None, |widget, _, _| {
                widget.activate();
            });

            klass.install_action_async(ACTION_DELETE_NETWORK, None, async |widget, _, _| {
                widget.delete_network().await;
            });
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for NetworkRow {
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

            let ticks_expr = Self::Type::this_expression("root")
                .chain_property::<gtk::Window>("application")
                .chain_property::<crate::Application>("ticks");

            let network_expr = Self::Type::this_expression("network");
            let network_name_expr = network_expr.chain_property::<model::Network>("name");
            let network_to_be_deleted_expr =
                network_expr.chain_property::<model::Network>("to-be-deleted");
            let containers_expr = network_expr.chain_property::<model::Network>("containers");

            let selection_mode_expr = network_expr
                .chain_property::<model::Network>("network-list")
                .chain_property::<model::NetworkList>("selection-mode");

            selection_mode_expr.bind(&*self.check_button_revealer, "reveal-child", Some(obj));
            selection_mode_expr
                .not()
                .bind(&*self.end_box_revealer, "reveal-child", Some(obj));

            gtk::ClosureExpression::new::<String>(
                [
                    network_name_expr.upcast_ref(),
                    network_to_be_deleted_expr.upcast_ref(),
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

            let css_classes = utils::css_classes(&*self.name_label);
            containers_expr
                .chain_property::<model::SimpleContainerList>("len")
                .map(move |len: u32| {
                    css_classes
                        .iter()
                        .cloned()
                        .chain(if len == 0 {
                            Some(String::from("dim-label"))
                        } else {
                            None
                        })
                        .collect::<Vec<_>>()
                })
                .bind(&*self.name_label, "css-classes", Some(obj));

            gtk::ClosureExpression::new::<String>(
                [
                    &ticks_expr,
                    &network_expr.chain_property::<model::Network>("driver"),
                    &network_expr.chain_property::<model::Network>("created-at"),
                ],
                closure!(
                    |_: Self::Type, _ticks: u64, driver: String, created_at: i64| {
                        // Translators: This will resolve to sth. like "{a few minutes} old" or "{15 days} old".
                        let age = gettext_f(
                            "{} old",
                            [utils::human_friendly_timespan(utils::timespan_now(
                                created_at,
                            ))],
                        );
                        format!("{driver} · {age}")
                    }
                ),
            )
            .bind(&*self.description_label, "label", Some(obj));

            containers_expr.bind(&*self.containers_count_bar, "container-list", Some(obj));

            let default_expr = network_expr.chain_property::<model::Network>("default");

            // Networks that are predefined by the engine cannot be deleted.
            default_expr
                .not()
                .bind(&*self.check_button, "sensitive", Some(obj));

            let can_delete_expr = default_expr.or(&network_to_be_deleted_expr).not();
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
    }

    impl WidgetImpl for NetworkRow {}
    impl ListBoxRowImpl for NetworkRow {}

    impl NetworkRow {
        pub(super) fn set_network(&self, value: Option<&model::Network>) {
            let obj = &*self.obj();
            if obj.network().as_ref() == value {
                return;
            }

            let mut bindings = self.bindings.borrow_mut();
            while let Some(binding) = bindings.pop() {
                binding.unbind();
            }

            if let Some(network) = value {
                let binding = network
                    .bind_property("selected", &*self.check_button, "active")
                    .flags(glib::BindingFlags::SYNC_CREATE | glib::BindingFlags::BIDIRECTIONAL)
                    .build();

                bindings.push(binding);
            }

            self.network.set(value);
            obj.notify_network();
        }
    }
}

glib::wrapper! {
    pub(crate) struct NetworkRow(ObjectSubclass<imp::NetworkRow>)
        @extends gtk::Widget, gtk::ListBoxRow,
        @implements gtk::Accessible, gtk::Buildable, gtk::Actionable, gtk::ConstraintTarget;
}

impl From<&model::Network> for NetworkRow {
    fn from(network: &model::Network) -> Self {
        glib::Object::builder().property("network", network).build()
    }
}

impl NetworkRow {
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
}

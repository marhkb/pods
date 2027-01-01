use std::cell::Cell;
use std::cell::OnceCell;
use std::sync::OnceLock;

use gio::prelude::*;
use glib::Properties;
use glib::clone;
use glib::subclass::Signal;
use glib::subclass::prelude::*;
use gtk::gio;
use gtk::glib;

use crate::engine;
use crate::model;
use crate::monad_boxed_type;
use crate::rt;

monad_boxed_type!(pub(crate) BoxedNetworkSubnets(Vec<engine::dto::NetworkSubnet>) impls Debug, Default);

mod imp {
    use super::*;

    #[derive(Debug, Default, Properties)]
    #[properties(wrapper_type = super::Network)]
    pub(crate) struct Network {
        #[property(get, set, construct_only, nullable)]
        pub(super) network_list: glib::WeakRef<model::NetworkList>,

        #[property(get = |imp: &Self| imp.containers.get_or_init(Default::default).to_owned())]
        pub(super) containers: OnceCell<model::SimpleContainerList>,
        #[property(get, set, construct_only)]
        pub(super) created_at: OnceCell<i64>,
        #[property(get, set, construct_only)]
        pub(super) default: OnceCell<bool>,
        #[property(get, set, construct_only)]
        pub(super) dns: OnceCell<bool>,
        #[property(get, set, construct_only)]
        pub(super) driver: OnceCell<String>,
        #[property(get, set, construct_only)]
        pub(super) id: OnceCell<String>,
        #[property(get, set, construct_only)]
        pub(super) internal: OnceCell<bool>,
        #[property(get, set, construct_only)]
        pub(super) ipv6: OnceCell<bool>,
        #[property(get, set, construct_only)]
        pub(super) name: OnceCell<String>,
        #[property(get, set)]
        pub(super) selected: Cell<bool>,
        #[property(get, set, construct_only)]
        pub(super) subnets: OnceCell<BoxedNetworkSubnets>,
        #[property(get)]
        pub(super) to_be_deleted: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Network {
        const NAME: &'static str = "PdsNetwork";
        type Type = super::Network;
        type Interfaces = (model::Selectable,);
    }

    impl ObjectImpl for Network {
        fn signals() -> &'static [Signal] {
            static SIGNALS: OnceLock<Vec<Signal>> = OnceLock::new();
            SIGNALS.get_or_init(|| vec![Signal::builder("deleted").build()])
        }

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
            obj.containers().connect_items_changed(clone!(
                #[weak]
                obj,
                move |_, _, _, _| if let Some(network_list) = obj.network_list() {
                    network_list.notify_num_networks();
                }
            ));
        }
    }

    impl Network {
        pub(super) fn set_to_be_deleted(&self, value: bool) {
            let obj = &*self.obj();
            if obj.to_be_deleted() == value {
                return;
            }
            self.to_be_deleted.set(value);
            obj.notify_to_be_deleted();
        }
    }
}

glib::wrapper! {
    pub(crate) struct Network(ObjectSubclass<imp::Network>) @implements model::Selectable;
}

impl Network {
    pub(crate) fn new(network_list: &model::NetworkList, dto: engine::dto::Network) -> Self {
        glib::Object::builder()
            .property("network-list", network_list)
            .property("created-at", dto.created_at)
            .property("default", dto.default)
            .property("dns", dto.dns)
            .property("driver", dto.driver)
            .property("id", dto.id)
            .property("internal", dto.internal)
            .property("ipv6", dto.ipv6)
            .property("name", dto.name)
            .property("subnets", BoxedNetworkSubnets::from(dto.subnets))
            .build()
    }

    pub(crate) fn api(&self) -> Option<engine::api::Network> {
        self.network_list()
            .and_then(|network_list| network_list.api())
            .map(|api| api.get(self.id()))
    }

    /// Predefined networks are never selected since selected networks can only be deleted.
    pub(crate) fn select_if_deletable(&self, value: bool) {
        self.set_selected(value && !self.default());
    }

    /// Deletes this network. All containers that are still connected are disconnected first.
    pub(crate) async fn delete(&self) -> anyhow::Result<()> {
        let Some(api) = self.api() else { return Ok(()) };

        let container_ids = self
            .containers()
            .iter::<model::Container>()
            .filter_map(Result::ok)
            .map(|container| container.id())
            .collect::<Vec<_>>();

        let imp = self.imp();

        imp.set_to_be_deleted(true);

        rt::Promise::new(async move {
            for container_id in container_ids {
                api.disconnect_container(container_id).await?;
            }
            api.remove().await
        })
        .exec()
        .await
        .inspect_err(|e| {
            imp.set_to_be_deleted(false);
            log::error!("Error on removing network: {}", e);
        })
    }

    pub(super) fn emit_deleted(&self) {
        self.emit_by_name::<()>("deleted", &[]);
    }

    pub(crate) fn connect_deleted<F: Fn(&Self) + 'static>(&self, f: F) -> glib::SignalHandlerId {
        self.connect_local("deleted", true, move |values| {
            f(&values[0].get::<Self>().unwrap());

            None
        })
    }
}

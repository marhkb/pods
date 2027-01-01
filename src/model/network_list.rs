use std::borrow::Borrow;
use std::cell::Cell;
use std::cell::OnceCell;
use std::cell::RefCell;
use std::marker::PhantomData;
use std::sync::OnceLock;

use gio::prelude::*;
use gio::subclass::prelude::*;
use glib::Properties;
use glib::clone;
use glib::subclass::Signal;
use gtk::gio;
use gtk::glib;
use indexmap::IndexMap;

use crate::engine;
use crate::model;
use crate::model::prelude::*;
use crate::rt;

mod imp {
    use super::*;

    #[derive(Debug, Default, Properties)]
    #[properties(wrapper_type = super::NetworkList)]
    pub(crate) struct NetworkList {
        pub(super) list: RefCell<IndexMap<String, model::Network>>,

        #[property(get, set, construct_only, nullable)]
        pub(super) client: glib::WeakRef<model::Client>,

        #[property(get = |imp: &Self| imp.initialized.get().is_some(), type = bool)]
        pub(super) initialized: OnceCell<()>,
        #[property(get)]
        pub(super) listing: Cell<bool>,
        #[property(get, set)]
        pub(super) selection_mode: Cell<bool>,

        #[property(get = Self::n_items)]
        _len: PhantomData<u32>,
        #[property(get = |imp: &Self| SelectableListExt::num_selected(&*imp.obj()))]
        _num_selected: PhantomData<u32>,
        #[property(get = |imp: &Self| imp.n_items() - imp.obj().used())]
        _unused: PhantomData<u32>,
        #[property(get = |imp: &Self| imp
            .list
            .borrow()
            .values()
            .filter(|network| network.containers().n_items() > 0)
            .count() as u32
        )]
        _used: PhantomData<u32>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for NetworkList {
        const NAME: &'static str = "PdsNetworkList";
        type Type = super::NetworkList;
        type Interfaces = (gio::ListModel, model::SelectableList);
    }

    impl ObjectImpl for NetworkList {
        fn signals() -> &'static [Signal] {
            static SIGNALS: OnceLock<Vec<Signal>> = OnceLock::new();
            SIGNALS.get_or_init(|| {
                vec![
                    Signal::builder("network-added")
                        .param_types([model::Network::static_type()])
                        .build(),
                    Signal::builder("network-removed")
                        .param_types([model::Network::static_type()])
                        .build(),
                    Signal::builder("containers-of-network-changed")
                        .param_types([model::Network::static_type()])
                        .build(),
                ]
            })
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

            model::SelectableList::bootstrap(obj.upcast_ref());

            obj.connect_items_changed(|self_, _, _, _| self_.notify("len"));

            obj.connect_network_added(|list, _| list.notify_num_networks());
            obj.connect_network_removed(|list, _| list.notify_num_networks());
        }
    }

    impl ListModelImpl for NetworkList {
        fn item_type(&self) -> glib::Type {
            model::Network::static_type()
        }

        fn n_items(&self) -> u32 {
            self.list.borrow().len() as u32
        }

        fn item(&self, position: u32) -> Option<glib::Object> {
            self.list
                .borrow()
                .get_index(position as usize)
                .map(|(_, obj)| obj.upcast_ref())
                .cloned()
        }
    }

    impl NetworkList {
        pub(super) fn set_as_initialized(&self) {
            if self.initialized.set(()).is_ok() {
                self.obj().notify("initialized");
            }
        }

        pub(super) fn set_listing(&self, value: bool) {
            let obj = &*self.obj();
            if obj.listing() == value {
                return;
            }
            self.listing.set(value);
            obj.notify("listing");
        }
    }
}

glib::wrapper! {
    pub(crate) struct NetworkList(ObjectSubclass<imp::NetworkList>)
        @implements gio::ListModel, model::SelectableList;
}

impl From<&model::Client> for NetworkList {
    fn from(client: &model::Client) -> Self {
        glib::Object::builder().property("client", client).build()
    }
}

impl NetworkList {
    pub(crate) fn notify_num_networks(&self) {
        self.notify("unused");
        self.notify("used");
    }

    fn add_network(&self, dto: engine::dto::Network) {
        if self.get_network(&dto.id).is_some() {
            return;
        }

        let network = model::Network::new(self, dto);

        let index = self.len();

        self.imp()
            .list
            .borrow_mut()
            .insert(network.id(), network.clone());

        self.items_changed(index, 0, 1);
        self.network_added(&network);
    }

    fn inspect_and_add_network<F>(&self, id: String, err_op: F)
    where
        F: FnOnce(anyhow::Error) + Clone + 'static,
    {
        let Some(api) = self.api() else { return };

        rt::Promise::new(async move { api.get(&id).inspect().await }).defer(clone!(
            #[weak(rename_to = obj)]
            self,
            move |dto| match dto {
                Ok(dto) => obj.add_network(dto),
                Err(e) => err_op(e),
            }
        ));
    }

    pub(crate) fn get_network<Q: Borrow<str> + ?Sized>(&self, id: &Q) -> Option<model::Network> {
        self.imp().list.borrow().get(id.borrow()).cloned()
    }

    pub(crate) fn remove_network(&self, id: &str) {
        let mut list = self.imp().list.borrow_mut();
        if let Some((idx, _, network)) = list.shift_remove_full(id) {
            drop(list);

            self.items_changed(idx as u32, 1, 0);
            self.emit_by_name::<()>("network-removed", &[&network]);
            network.emit_deleted();
        }
    }

    pub(crate) fn refresh<F>(&self, err_op: F)
    where
        F: FnOnce(anyhow::Error) + Clone + 'static,
    {
        let Some(api) = self.api() else { return };

        self.imp().set_listing(true);

        rt::Promise::new(async move { api.list().await }).defer(clone!(
            #[weak(rename_to = obj)]
            self,
            move |result| {
                match result {
                    Ok(networks) => {
                        let to_remove = obj
                            .imp()
                            .list
                            .borrow()
                            .keys()
                            .filter(|id| !networks.iter().any(|network| &network.id == *id))
                            .cloned()
                            .collect::<Vec<_>>();
                        to_remove.iter().for_each(|id| {
                            obj.remove_network(id);
                        });

                        networks.into_iter().for_each(|network| {
                            if obj.get_network(&network.id).is_none() {
                                obj.add_network(network);
                            }
                        });
                    }
                    Err(e) => {
                        log::error!("Error on retrieving networks: {}", e);
                        err_op(e);
                    }
                }
                let imp = obj.imp();
                imp.set_listing(false);
                imp.set_as_initialized();
            }
        ));
    }

    pub(crate) fn handle_event<F>(&self, event: engine::dto::Event, err_op: F)
    where
        F: FnOnce(anyhow::Error) + Clone + 'static,
    {
        match event {
            engine::Response::Docker(event) => {
                let actor = event.actor.unwrap();
                let id = actor.id.unwrap();

                match event.action.unwrap().as_str() {
                    "destroy" => self.remove_network(&id),
                    "create" => self.inspect_and_add_network(id, err_op),
                    "connect" | "disconnect" => {
                        if let Some(container_id) = actor
                            .attributes
                            .and_then(|mut attributes| attributes.remove("container"))
                        {
                            self.update_container(&container_id);
                        }
                    }
                    other => log::debug!("unhandled network action: {other}"),
                }
            }
            engine::Response::Podman(event) => {
                // This is the ID of the container for "connect" and "disconnect".
                let id = event.actor.id;

                match event.action.as_str() {
                    "remove" => self.remove_network(&id),
                    "create" => self.inspect_and_add_network(id, err_op),
                    "connect" | "disconnect" => self.update_container(&id),
                    other => log::debug!("unhandled network action: {other}"),
                }
            }
        }
    }

    /// Updates the container so that its networks are up to date.
    fn update_container(&self, id: &str) {
        if let Some(container) = self
            .client()
            .and_then(|client| client.containers().get_container(id))
        {
            // The container may already be gone as it's also disconnected on removal.
            container.inspect_and_update(|e| log::debug!("inspect container: {e}"));
        }
    }

    fn network_added(&self, network: &model::Network) {
        self.emit_by_name::<()>("network-added", &[network]);
        network.containers().connect_notify_local(
            Some("len"),
            clone!(
                #[weak(rename_to=obj)]
                self,
                #[weak]
                network,
                move |_, _| {
                    obj.emit_by_name::<()>("containers-of-network-changed", &[&network]);
                }
            ),
        );
    }

    pub(crate) fn connect_network_added<F: Fn(&Self, &model::Network) + 'static>(
        &self,
        f: F,
    ) -> glib::SignalHandlerId {
        self.connect_signal("network-added", f)
    }

    pub(crate) fn connect_network_removed<F: Fn(&Self, &model::Network) + 'static>(
        &self,
        f: F,
    ) -> glib::SignalHandlerId {
        self.connect_signal("network-removed", f)
    }

    pub(crate) fn connect_containers_of_network_changed<F: Fn(&Self, &model::Network) + 'static>(
        &self,
        f: F,
    ) -> glib::SignalHandlerId {
        self.connect_signal("containers-of-network-changed", f)
    }

    fn connect_signal<F: Fn(&Self, &model::Network) + 'static>(
        &self,
        signal: &str,
        f: F,
    ) -> glib::SignalHandlerId {
        self.connect_local(signal, true, move |values| {
            let obj = values[0].get::<Self>().unwrap();
            let network = values[1].get::<model::Network>().unwrap();
            f(&obj, &network);

            None
        })
    }

    pub(crate) fn api(&self) -> Option<engine::api::Networks> {
        self.client()
            .as_ref()
            .map(model::Client::engine)
            .as_deref()
            .map(engine::Engine::networks)
    }
}

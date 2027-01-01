use adw::prelude::*;
use adw::subclass::prelude::*;
use glib::Properties;
use gtk::CompositeTemplate;
use gtk::glib;

use crate::gettext::gettext;
use crate::model;
use crate::utils;
use crate::view;

mod imp {
    use super::*;

    #[derive(Default, Properties, CompositeTemplate)]
    #[properties(wrapper_type = super::NetworksPruneActionView)]
    #[template(resource = "/com/github/marhkb/Pods/ui/view/networks_prune_action_view.ui")]
    pub(crate) struct NetworksPruneActionView {
        #[property(get, set, construct_only, nullable)]
        pub(super) action: glib::WeakRef<model::NetworksPruneAction>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for NetworksPruneActionView {
        const NAME: &'static str = "PdsNetworksPruneActionView";
        type Type = super::NetworksPruneActionView;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for NetworksPruneActionView {
        fn properties() -> &'static [glib::ParamSpec] {
            Self::derived_properties()
        }

        fn set_property(&self, id: usize, value: &glib::Value, pspec: &glib::ParamSpec) {
            self.derived_set_property(id, value, pspec);
        }

        fn property(&self, id: usize, pspec: &glib::ParamSpec) -> glib::Value {
            self.derived_property(id, pspec)
        }

        fn dispose(&self) {
            utils::unparent_children(&*self.obj());
        }
    }

    impl WidgetImpl for NetworksPruneActionView {}
}

glib::wrapper! {
    pub(crate) struct NetworksPruneActionView(ObjectSubclass<imp::NetworksPruneActionView>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl From<&model::NetworksPruneAction> for view::ActionDialog {
    fn from(value: &model::NetworksPruneAction) -> Self {
        Self::new(
            value.upcast_ref(),
            &gettext("Prune Networks"),
            None,
            &glib::Object::builder::<NetworksPruneActionView>()
                .property("action", value)
                .build(),
            400,
        )
    }
}

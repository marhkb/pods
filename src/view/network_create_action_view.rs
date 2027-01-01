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
    #[properties(wrapper_type = super::NetworkCreateActionView)]
    #[template(resource = "/com/github/marhkb/Pods/ui/view/network_create_action_view.ui")]
    pub(crate) struct NetworkCreateActionView {
        #[property(get, set, construct_only, nullable)]
        pub(super) action: glib::WeakRef<model::NetworkCreateAction>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for NetworkCreateActionView {
        const NAME: &'static str = "PdsNetworkCreateActionView";
        type Type = super::NetworkCreateActionView;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for NetworkCreateActionView {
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

    impl WidgetImpl for NetworkCreateActionView {}
}

glib::wrapper! {
    pub(crate) struct NetworkCreateActionView(ObjectSubclass<imp::NetworkCreateActionView>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl From<&model::NetworkCreateAction> for view::ActionDialog {
    fn from(value: &model::NetworkCreateAction) -> Self {
        Self::new(
            value.upcast_ref(),
            &gettext("Create Network"),
            Some(value.opts().name.as_str()),
            &glib::Object::builder::<NetworkCreateActionView>()
                .property("action", value)
                .build(),
            400,
        )
    }
}

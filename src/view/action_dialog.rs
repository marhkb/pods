use std::cell::OnceCell;
use std::marker::PhantomData;

use adw::prelude::*;
use adw::subclass::prelude::*;
use glib::Properties;
use glib::clone;
use gtk::CompositeTemplate;
use gtk::glib;

use crate::expression::ExpressionExt;
use crate::gettext::gettext;
use crate::gettext::gettext_f;
use crate::model;
use crate::model::prelude::*;
use crate::utils;
use crate::view;

const ACTION_CANCEL: &str = "action-dialog.cancel";
const ACTION_VIEW_ARTIFACT: &str = "action-dialog.view-artifact";
const ACTION_EDIT: &str = "action-dialog.edit";

mod imp {
    use super::*;

    #[derive(Default, Properties, CompositeTemplate)]
    #[properties(wrapper_type = super::ActionDialog)]
    #[template(resource = "/com/github/marhkb/Pods/ui/view/action_dialog.ui")]
    pub(crate) struct ActionDialog {
        #[property(get, set = Self::set_action, construct_only, nullable, explicit_notify)]
        pub(super) action: glib::WeakRef<model::Action>,

        #[property(get = Self::title, set, construct_only, nullable)]
        pub(super) title: OnceCell<Option<String>>,
        #[property(get = Self::subtitle, set, construct_only, nullable)]
        pub(super) subtitle: OnceCell<Option<String>>,
        #[property(get = Self::child, set, construct_only, nullable)]
        pub(super) child: OnceCell<Option<gtk::Widget>>,
        #[property(get = Self::produces_artifact)]
        _produces_artifact: PhantomData<bool>,

        #[template_child]
        pub(super) state_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub(super) time_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub(super) stack: TemplateChild<gtk::Stack>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ActionDialog {
        const NAME: &'static str = "PdsActionDialog";
        type Type = super::ActionDialog;
        type ParentType = adw::Dialog;

        fn class_init(klass: &mut Self::Class) {
            klass.bind_template();

            klass.install_action(ACTION_CANCEL, None, |widget, _, _| widget.cancel());
            klass.install_action(ACTION_VIEW_ARTIFACT, None, |widget, _, _| {
                widget.view_artifact();
            });
            klass.install_action(ACTION_EDIT, None, |widget, _, _| widget.edit());
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for ActionDialog {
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

            let action_expr = Self::Type::this_expression("action");
            let action_state_expr = action_expr.chain_property::<model::Action>("state");

            action_state_expr
                .map(|state: model::ActionState| match state {
                    model::ActionState::Cancelled => gettext("Cancelled"),
                    model::ActionState::Failed => gettext("Failed"),
                    model::ActionState::Finished => gettext("Finished"),
                    model::ActionState::Ongoing => gettext("Ongoing"),
                })
                .bind(&*self.state_label, "label", Some(obj));

            action_state_expr
                .map(|state: model::ActionState| {
                    match state {
                        model::ActionState::Ongoing => "ongoing",
                        _ => "finished",
                    }
                    .to_string()
                })
                .bind(&*self.stack, "visible-child-name", Some(obj));
        }
    }

    impl WidgetImpl for ActionDialog {}
    impl AdwDialogImpl for ActionDialog {}

    impl ActionDialog {
        fn set_action(&self, action: Option<&model::Action>) {
            let obj = &*self.obj();
            if obj.action().as_ref() == action {
                return;
            }

            if let Some(action) = action {
                action.connect_state_notify(clone!(
                    #[weak]
                    obj,
                    move |action| obj.update_view(action)
                ));

                if let Some(action) = action.downcast_ref::<model::ArtifactAction>() {
                    action.connect_artifact_notify(clone!(
                        #[weak]
                        obj,
                        move |action| obj.update_view(action.upcast_ref())
                    ));
                }

                obj.update_view(action);

                glib::timeout_add_seconds_local(
                    1,
                    clone!(
                        #[weak]
                        obj,
                        #[weak]
                        action,
                        #[upgrade_or]
                        glib::ControlFlow::Break,
                        move || obj.update_time_label(&action)
                    ),
                );

                obj.update_time_label(action);
            }

            self.action.set(action);
            obj.notify_action();
            obj.notify_produces_artifact();
        }

        fn title(&self) -> Option<String> {
            self.title.get().cloned().flatten()
        }

        fn subtitle(&self) -> Option<String> {
            self.subtitle.get().cloned().flatten()
        }

        fn child(&self) -> Option<gtk::Widget> {
            self.child.get().cloned().flatten()
        }

        fn produces_artifact(&self) -> bool {
            self.obj()
                .action()
                .map(|action| action.is::<model::ArtifactAction>())
                .unwrap_or(false)
        }
    }
}

glib::wrapper! {
    pub(crate) struct ActionDialog(ObjectSubclass<imp::ActionDialog>)
        @extends gtk::Widget, adw::Dialog,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::ShortcutManager;
}

impl From<model::Action> for ActionDialog {
    fn from(value: model::Action) -> Self {
        if let Some(action) = value.downcast_ref::<model::ContainerCommitAction>() {
            Self::from(action)
        } else if let Some(action) = value.downcast_ref::<model::ContainerCopyFromAction>() {
            Self::from(action)
        } else if let Some(action) = value.downcast_ref::<model::ContainerCopyToAction>() {
            Self::from(action)
        } else if let Some(action) = value.downcast_ref::<model::ContainerCreateAction>() {
            Self::from(action)
        } else if let Some(action) = value.downcast_ref::<model::ContainersPruneAction>() {
            Self::from(action)
        } else if let Some(action) = value.downcast_ref::<model::ImageBuildAction>() {
            Self::from(action)
        } else if let Some(action) = value.downcast_ref::<model::ImagePullAction>() {
            Self::from(action)
        } else if let Some(action) = value.downcast_ref::<model::ImagePushAction>() {
            Self::from(action)
        } else if let Some(action) = value.downcast_ref::<model::ImagesPruneAction>() {
            Self::from(action)
        } else if let Some(action) = value.downcast_ref::<model::PodCreateAction>() {
            Self::from(action)
        } else if let Some(action) = value.downcast_ref::<model::PodsPruneAction>() {
            Self::from(action)
        } else if let Some(action) = value.downcast_ref::<model::NetworkCreateAction>() {
            Self::from(action)
        } else if let Some(action) = value.downcast_ref::<model::NetworksPruneAction>() {
            Self::from(action)
        } else if let Some(action) = value.downcast_ref::<model::VolumeCreateAction>() {
            Self::from(action)
        } else if let Some(action) = value.downcast_ref::<model::VolumesPruneAction>() {
            Self::from(action)
        } else {
            unreachable!()
        }
    }
}

impl ActionDialog {
    pub(crate) fn new<W>(
        action: &model::Action,
        title: &str,
        subtitle: Option<&str>,
        child: &W,
        content_height: i32,
    ) -> Self
    where
        W: IsA<gtk::Widget>,
    {
        glib::Object::builder()
            .property("action", action)
            .property("title", title)
            .property("subtitle", subtitle)
            .property("child", child)
            .property("content-height", content_height)
            .build()
    }

    fn update_view(&self, action: &model::Action) {
        let imp = self.imp();

        match action.state() {
            model::ActionState::Cancelled => {
                imp.state_label.remove_css_class("error");
                imp.state_label.add_css_class("warning");
            }
            model::ActionState::Failed => {
                imp.state_label.remove_css_class("warning");
                imp.state_label.add_css_class("error");
            }
            _ => {
                imp.state_label.remove_css_class("error");
                imp.state_label.remove_css_class("warning");
            }
        }

        self.update_time_label(action);

        self.action_set_enabled(ACTION_CANCEL, action.state() == model::ActionState::Ongoing);
        self.action_set_enabled(
            ACTION_VIEW_ARTIFACT,
            action.state() == model::ActionState::Finished
                && action
                    .downcast_ref::<model::ArtifactAction>()
                    .and_then(|action| action.artifact())
                    .is_some(),
        );
        self.action_set_enabled(
            ACTION_EDIT,
            matches!(
                action.state(),
                model::ActionState::Cancelled
                    | model::ActionState::Failed
                    | model::ActionState::Finished
            ),
        );
    }

    fn update_time_label(&self, action: &model::Action) -> glib::ControlFlow {
        let label = &*self.imp().time_label;

        match action.state() {
            model::ActionState::Ongoing => {
                label.set_label(&gettext_f(
                    "since {}",
                    [utils::human_friendly_duration(
                        glib::DateTime::now_local().unwrap().to_unix() - action.start_timestamp(),
                    )],
                ));

                glib::ControlFlow::Continue
            }
            _ => {
                label.set_label(&gettext_f(
                    "after {}",
                    [utils::human_friendly_duration(
                        action.end_timestamp() - action.start_timestamp(),
                    )],
                ));

                glib::ControlFlow::Break
            }
        }
    }

    fn cancel(&self) {
        if let Some(action) = self.action() {
            action.cancel();
        }
    }

    fn view_artifact(&self) {
        let Some(action) = self
            .action()
            .and_then(|action| action.downcast::<model::ArtifactAction>().ok())
        else {
            return;
        };

        let Some(artifact) = action.artifact() else {
            return;
        };

        let page: adw::NavigationPage =
            if let Some(container) = artifact.downcast_ref::<model::Container>() {
                view::ContainerDetailsPage::from(container).upcast()
            } else if let Some(image) = artifact.downcast_ref::<model::Image>() {
                view::ImageDetailsPage::from(image).upcast()
            } else if let Some(network) = artifact.downcast_ref::<model::Network>() {
                view::NetworkDetailsPage::from(network).upcast()
            } else if let Some(volume) = artifact.downcast_ref::<model::Volume>() {
                view::VolumeDetailsPage::from(volume).upcast()
            } else {
                return;
            };

        self.close();

        utils::main_window().navigation_view().push(&page);
    }

    fn edit(&self) {
        let Some(action) = self.action() else {
            return;
        };

        let Some(client) = action
            .action_list()
            .and_then(|action_list| action_list.client())
        else {
            return;
        };

        self.close();

        let dialog: adw::Dialog = if let Some(action) =
            action.downcast_ref::<model::ContainerCommitAction>()
        {
            match action.container() {
                Some(container) => {
                    view::ContainerCommitOptsDialog::new(&container, Some(action.opts())).upcast()
                }

                None => alert_dialog(
                    &gettext("Container Removed"),
                    &gettext("Container cannot be committed because it has been removed"),
                ),
            }
        } else if let Some(action) = action.downcast_ref::<model::ContainerCopyFromAction>() {
            match action.container() {
                Some(container) => view::ContainerCopyFromOptsDialog::new(
                    &container,
                    &action.container_path(),
                    &action.host_path(),
                )
                .upcast(),
                None => alert_dialog(
                    &gettext("Container Removed"),
                    &gettext(
                        "Files cannot be copied anymore because the container has been removed",
                    ),
                ),
            }
        } else if let Some(action) = action.downcast_ref::<model::ContainerCopyToAction>() {
            match action.container() {
                Some(container) => view::ContainerCopyToOptsDialog::new(
                    &container,
                    action.directory(),
                    &action.host_path(),
                    &action.container_path(),
                )
                .upcast(),
                None => alert_dialog(
                    &gettext("Container Removed"),
                    &gettext(
                        "Files cannot be copied anymore because the container has been removed",
                    ),
                ),
            }
        } else if let Some(action) = action.downcast_ref::<model::ContainerCreateAction>() {
            view::ContainerCreateOptsDialog::new(&client, Some(action.opts())).upcast()
        } else if let Some(action) = action.downcast_ref::<model::ContainersPruneAction>() {
            view::ContainersPruneOptsDialog::new(&client, Some(action.opts())).upcast()
        } else if let Some(action) = action.downcast_ref::<model::PodCreateAction>() {
            view::PodCreateOptsDialog::new(&client, Some(action.opts())).upcast()
        } else if action.is::<model::PodsPruneAction>() {
            view::PodsPruneOptsDialog::from(&client).upcast()
        } else if let Some(action) = action.downcast_ref::<model::ImageBuildAction>() {
            view::ImageBuildOptsDialog::new(&client, Some(action.opts())).upcast()
        } else if let Some(action) = action.downcast_ref::<model::ImagePullAction>() {
            view::ImagePullOptsDialog::new(&client, Some(action.opts())).upcast()
        } else if let Some(action) = action.downcast_ref::<model::ImagePushAction>() {
            match action.repo_tag() {
                Some(repo_tag) => {
                    view::RepoTagPushOptsDialog::new(&repo_tag, Some(action.opts())).upcast()
                }
                None => alert_dialog(&gettext("Tag Removed"), &gettext("Cannot push removed tag")),
            }
        } else if let Some(action) = action.downcast_ref::<model::ImagesPruneAction>() {
            view::ImagesPruneOptsDialog::new(&client, Some(action.opts())).upcast()
        } else if let Some(action) = action.downcast_ref::<model::NetworkCreateAction>() {
            view::NetworkCreateOptsDialog::new(&client, Some(action.opts())).upcast()
        } else if let Some(action) = action.downcast_ref::<model::NetworksPruneAction>() {
            view::NetworksPruneOptsDialog::new(&client, Some(action.opts())).upcast()
        } else if let Some(action) = action.downcast_ref::<model::VolumeCreateAction>() {
            view::VolumeCreateOptsDialog::new(&client, Some(action.opts())).upcast()
        } else if let Some(action) = action.downcast_ref::<model::VolumesPruneAction>() {
            view::VolumesPruneOptsDialog::new(&client, Some(action.opts())).upcast()
        } else {
            unreachable!()
        };

        dialog.present(Some(self))
    }
}

fn alert_dialog(heading: &str, body: &str) -> adw::Dialog {
    let dialog = adw::AlertDialog::builder()
        .heading(heading)
        .body(body)
        .build();

    dialog.add_response("close", &gettext("Close"));
    dialog.upcast()
}

use std::cell::Cell;
use std::cell::OnceCell;
use std::path::PathBuf;

use adw::prelude::*;
use anyhow::Context;
use futures::future;
use futures::stream;
use glib::Properties;
use glib::clone;
use glib::subclass::prelude::*;
use gtk::glib;
use tar_codec::ArchiveBuilder;

use crate::model;
use crate::model::prelude::*;
use crate::rt;

#[derive(Debug, Default, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, glib::Enum)]
#[enum_type(name = "PdsContainerCopyToActionOngoingState")]
pub(crate) enum ContainerCopyToActionOngoingState {
    #[default]
    CreateTar = 0,
    UnwrapTar = 1,
    CopyBytes = 2,
}

mod imp {
    use super::*;

    #[derive(Default, Properties)]
    #[properties(wrapper_type = super::ContainerCopyToAction)]
    pub(crate) struct ContainerCopyToAction {
        #[property(get, set, construct_only)]
        pub(super) container: glib::WeakRef<model::Container>,

        #[property(get, set, construct_only)]
        pub(super) directory: OnceCell<bool>,
        #[property(get, set, construct_only)]
        pub(super) host_path: OnceCell<String>,
        #[property(get, set, construct_only)]
        pub(super) container_path: OnceCell<String>,

        #[property(get, set, default)]
        pub(super) ongoing_state: Cell<ContainerCopyToActionOngoingState>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ContainerCopyToAction {
        const NAME: &'static str = "PdsContainerCopyToAction";
        type Type = super::ContainerCopyToAction;
        type ParentType = model::Action;
    }

    impl ObjectImpl for ContainerCopyToAction {
        fn properties() -> &'static [glib::ParamSpec] {
            Self::derived_properties()
        }

        fn set_property(&self, id: usize, value: &glib::Value, pspec: &glib::ParamSpec) {
            self.derived_set_property(id, value, pspec);
        }

        fn property(&self, id: usize, pspec: &glib::ParamSpec) -> glib::Value {
            self.derived_property(id, pspec)
        }
    }
}

glib::wrapper! {
    pub(crate) struct ContainerCopyToAction(ObjectSubclass<imp::ContainerCopyToAction>)
        @extends model::Action, model::ArtifactAction;
}

impl ContainerCopyToAction {
    pub(crate) fn new(
        action_list: &model::ActionList,
        container: &model::Container,
        directory: bool,
        host_path: &str,
        container_path: &str,
    ) -> Self {
        model::Action::builder::<Self>(action_list)
            .property("container", container)
            .property("directory", directory)
            .property("host-path", host_path)
            .property("container-path", container_path)
            .build()
            .exec()
    }

    fn exec(self) -> Self {
        let abort_registration = self.setup_abort_handle();

        rt::Promise::new({
            let host_path = self.host_path();
            let directory = self.directory();

            async move {
                let mut encoder = tar_codec::TarEncoder::new(Vec::new()).builder();

                future::Abortable::new(
                    async move {
                        if directory {
                            encoder
                                .add_directory_all(&host_path)
                                .await
                                .context("Failed to encode directory as tar archive")
                        } else {
                            match tar_codec::FilePayload::from_path(&host_path).await {
                                Ok(file) => encoder
                                    .add_file(
                                        PathBuf::from(host_path).file_name().unwrap(),
                                        file,
                                        tar_codec::EntryMetadata::default(),
                                    )
                                    .await
                                    .context("Failed to encode file as tar archive"),
                                Err(e) => Err(e.into()),
                            }
                        }
                        .map(|_| encoder)
                    },
                    abort_registration,
                )
                .await
            }
        })
        .defer(clone!(
            #[weak(rename_to = obj)]
            self,
            move |encoder| if let Ok(encoder) = encoder {
                match encoder {
                    Ok(encoder) => {
                        obj.set_ongoing_state(ContainerCopyToActionOngoingState::UnwrapTar);

                        let abort_registration = obj.setup_abort_handle();
                        rt::Promise::new(future::Abortable::new(
                            encoder.finish_into_inner(),
                            abort_registration,
                        ))
                        .defer(clone!(
                            #[weak]
                            obj,
                            move |encoder| if let Ok(encoder) = encoder {
                                match encoder {
                                    Ok(encoder) => {
                                        obj.set_ongoing_state(
                                            ContainerCopyToActionOngoingState::CopyBytes,
                                        );

                                        let abort_registration = obj.setup_abort_handle();

                                        let Some(api) =
                                            obj.container().and_then(|container| container.api())
                                        else {
                                            return;
                                        };

                                        rt::Promise::new({
                                            let container_path = obj.container_path();
                                            async move {
                                                stream::Abortable::new(
                                                    api.copy_to(
                                                        container_path,
                                                        encoder.into_inner(),
                                                    ),
                                                    abort_registration,
                                                )
                                                .await
                                            }
                                        })
                                        .defer(clone!(
                                            #[weak]
                                            obj,
                                            move |result| if result.is_ok() {
                                                obj.set_state(model::ActionState::Finished);
                                            }
                                        ));
                                    }
                                    Err(e) => obj.set_failed(&e.to_string()),
                                }
                            }
                        ));
                    }
                    Err(e) => obj.set_failed(&e.to_string()),
                }
            }
        ));

        self
    }
}

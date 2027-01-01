use crate::engine;

#[derive(Debug)]
pub(crate) enum Network {
    Docker { docker: bollard::Docker, id: String },
    Podman(podman_api::api::Network),
}

impl Network {
    pub(crate) async fn inspect(&self) -> anyhow::Result<engine::dto::Network> {
        match self {
            Self::Docker { docker, id } => docker
                .inspect_network(id, None)
                .await
                .map_err(anyhow::Error::from)
                .map(Into::into),
            Self::Podman(network) => network
                .inspect()
                .await
                .map_err(anyhow::Error::from)
                .map(Into::into),
        }
    }

    pub(crate) async fn json(&self) -> anyhow::Result<String> {
        match self {
            Self::Docker { docker, id } => docker
                .inspect_network(id, None)
                .await
                .map_err(anyhow::Error::from)
                .and_then(|response| {
                    serde_json::to_string_pretty(&response).map_err(anyhow::Error::from)
                }),
            Self::Podman(network) => network
                .inspect()
                .await
                .map_err(anyhow::Error::from)
                .and_then(|response| {
                    serde_json::to_string_pretty(&response).map_err(anyhow::Error::from)
                }),
        }
    }

    pub(crate) async fn disconnect_container(&self, container_id: String) -> anyhow::Result<()> {
        match self {
            Self::Docker { docker, id } => docker
                .disconnect_network(
                    id,
                    bollard::plugin::NetworkDisconnectRequest {
                        container: container_id,
                        force: Some(true),
                    },
                )
                .await
                .map_err(anyhow::Error::from),
            Self::Podman(network) => network
                .disconnect_container(
                    &podman_api::opts::NetworkDisconnectOpts::builder()
                        .container(container_id)
                        .force(true)
                        .build(),
                )
                .await
                .map_err(anyhow::Error::from),
        }
    }

    pub(crate) async fn remove(&self) -> anyhow::Result<()> {
        match self {
            Self::Docker { docker, id } => {
                docker.remove_network(id).await.map_err(anyhow::Error::from)
            }
            // Forced removal is avoided on purpose since Podman would also remove the containers.
            Self::Podman(network) => network
                .delete()
                .await
                .map(|_| ())
                .map_err(anyhow::Error::from),
        }
    }
}

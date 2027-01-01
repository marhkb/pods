use crate::engine;

pub(crate) enum Networks {
    Docker(bollard::Docker),
    Podman(podman_api::api::Networks),
}

impl Networks {
    pub(crate) fn get(&self, id: impl Into<String>) -> engine::api::Network {
        match self {
            Self::Docker(docker) => engine::api::Network::Docker {
                docker: docker.clone(),
                id: id.into(),
            },
            Self::Podman(networks) => engine::api::Network::Podman(networks.get(id.into())),
        }
    }
}

impl Networks {
    pub(crate) async fn create(
        &self,
        opts: engine::opts::NetworkCreateOpts,
    ) -> anyhow::Result<String> {
        match self {
            Self::Docker(docker) => docker
                .create_network(opts.into())
                .await
                .map_err(anyhow::Error::from)
                .map(|response| response.id),
            Self::Podman(networks) => networks
                .create(&opts.into())
                .await
                .map_err(anyhow::Error::from)
                .map(|network| network.id.unwrap()),
        }
    }

    pub(crate) async fn list(&self) -> anyhow::Result<Vec<engine::dto::Network>> {
        match self {
            Self::Docker(docker) => docker
                .list_networks(Option::<bollard::query_parameters::ListNetworksOptions>::None)
                .await
                .map_err(anyhow::Error::from)
                .map(|networks| networks.into_iter().map(Into::into).collect()),
            Self::Podman(networks) => networks
                .list(&Default::default())
                .await
                .map_err(anyhow::Error::from)
                .map(|networks| networks.into_iter().map(Into::into).collect()),
        }
    }

    pub(crate) async fn prune(
        &self,
        opts: engine::opts::NetworksPruneOpts,
    ) -> anyhow::Result<engine::dto::NetworksPruneReport> {
        match self {
            Self::Docker(docker) => docker
                .prune_networks(Some(bollard::query_parameters::PruneNetworksOptions::from(
                    opts,
                )))
                .await
                .map_err(anyhow::Error::from)
                .map(Into::into),
            Self::Podman(networks) => networks
                .prune(&opts.into())
                .await
                .map_err(anyhow::Error::from)
                .map(Into::into),
        }
    }
}

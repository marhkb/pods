pub(crate) struct NetworksPruneReport {
    pub(crate) deleted: Vec<String>,
}

impl From<bollard::plugin::NetworkPruneResponse> for NetworksPruneReport {
    fn from(value: bollard::plugin::NetworkPruneResponse) -> Self {
        Self {
            deleted: value.networks_deleted.unwrap_or_default(),
        }
    }
}

impl From<Vec<podman_api::models::NetworkPruneReport>> for NetworksPruneReport {
    fn from(value: Vec<podman_api::models::NetworkPruneReport>) -> Self {
        Self {
            deleted: value
                .into_iter()
                .filter(|report| {
                    report
                        .error
                        .as_ref()
                        .inspect(|e| log::warn!("error pruning network: {e}"))
                        .is_none()
                })
                .filter_map(|report| report.name)
                .collect(),
        }
    }
}

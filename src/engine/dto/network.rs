use gtk::glib;

#[derive(Debug)]
pub(crate) struct Network {
    pub(crate) id: String,
    pub(crate) created_at: i64,
    /// Whether this network is predefined by the engine and thus cannot be removed.
    pub(crate) default: bool,
    pub(crate) dns: bool,
    pub(crate) driver: String,
    pub(crate) internal: bool,
    pub(crate) ipv6: bool,
    pub(crate) name: String,
    pub(crate) subnets: Vec<NetworkSubnet>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct NetworkSubnet {
    pub(crate) gateway: Option<String>,
    pub(crate) subnet: String,
}

macro_rules! impl_from_docker_network {
    ($docker_model:ty) => {
        impl From<$docker_model> for Network {
            fn from(value: $docker_model) -> Self {
                let id = value.id.unwrap();
                let name = value.name.unwrap_or_else(|| id.clone());
                let driver = value.driver.unwrap_or_default();
                let default = matches!(name.as_str(), "bridge" | "host" | "none");

                Self {
                    created_at: value
                        .created
                        .and_then(|created| glib::DateTime::from_iso8601(&created, None).ok())
                        .map(|created| created.to_unix())
                        .unwrap_or(0),
                    default,
                    // The embedded DNS server is only available in user-defined networks.
                    dns: !default,
                    // The "none" network has no external connectivity at all.
                    internal: value.internal.unwrap_or(false) || driver == "null",
                    ipv6: value.enable_ipv6.unwrap_or(false),
                    subnets: value
                        .ipam
                        .and_then(|ipam| ipam.config)
                        .unwrap_or_default()
                        .into_iter()
                        .filter_map(|config| {
                            config.subnet.map(|subnet| NetworkSubnet {
                                gateway: config.gateway.filter(|gateway| !gateway.is_empty()),
                                subnet,
                            })
                        })
                        .collect(),
                    id,
                    driver,
                    name,
                }
            }
        }
    };
}

impl_from_docker_network!(bollard::plugin::Network);
impl_from_docker_network!(bollard::plugin::NetworkInspect);

impl From<podman_api::models::Network> for Network {
    fn from(value: podman_api::models::Network) -> Self {
        let id = value.id.unwrap();
        let name = value.name.unwrap_or_else(|| id.clone());

        Self {
            created_at: value
                .created
                .map(|created| created.timestamp())
                .unwrap_or(0),
            default: name == "podman",
            dns: value.dns_enabled.unwrap_or(false),
            driver: value.driver.unwrap_or_default(),
            internal: value.internal.unwrap_or(false),
            ipv6: value.ipv_6_enabled.unwrap_or(false),
            subnets: value
                .subnets
                .unwrap_or_default()
                .into_iter()
                .filter_map(|subnet| {
                    subnet.subnet.map(|cidr| NetworkSubnet {
                        gateway: subnet.gateway.filter(|gateway| !gateway.is_empty()),
                        subnet: cidr,
                    })
                })
                .collect(),
            id,
            name,
        }
    }
}

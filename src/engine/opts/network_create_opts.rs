use std::collections::HashMap;

use smart_default::SmartDefault;

#[derive(Clone, SmartDefault)]
pub(crate) struct NetworkCreateOpts {
    // Podman only
    #[default(true)]
    pub(crate) dns: bool,
    #[default("bridge".to_owned())]
    pub(crate) driver: String,
    pub(crate) gateway: Option<String>,
    pub(crate) internal: bool,
    pub(crate) ipv6: bool,
    #[default(names::Generator::default().next().unwrap_or_default())]
    pub(crate) name: String,
    /// Name of the bridge or the parent interface if the driver is not "bridge".
    pub(crate) network_interface: Option<String>,
    pub(crate) subnet: Option<String>,
}

impl From<NetworkCreateOpts> for bollard::plugin::NetworkCreateRequest {
    fn from(value: NetworkCreateOpts) -> Self {
        let interface_option = if value.driver == "bridge" {
            "com.docker.network.bridge.name"
        } else {
            "parent"
        };

        Self {
            name: value.name,
            driver: Some(value.driver),
            enable_ipv6: Some(value.ipv6),
            internal: Some(value.internal),
            ipam: value.subnet.map(|subnet| bollard::plugin::Ipam {
                config: Some(vec![bollard::plugin::IpamConfig {
                    subnet: Some(subnet),
                    gateway: value.gateway,
                    ..Default::default()
                }]),
                ..Default::default()
            }),
            options: value
                .network_interface
                .map(|interface| HashMap::from([(interface_option.to_owned(), interface)])),
            ..Default::default()
        }
    }
}

impl From<NetworkCreateOpts> for podman_api::opts::NetworkCreateOpts {
    fn from(value: NetworkCreateOpts) -> Self {
        let mut builder = Self::builder()
            .dns_enabled(value.dns)
            .driver(value.driver)
            .internal(value.internal)
            .ipv6_enabled(value.ipv6)
            .name(value.name);

        if let Some(interface) = value.network_interface {
            builder = builder.network_interface(interface);
        }

        if let Some(subnet) = value.subnet {
            builder = builder.subnets([podman_api::models::Subnet {
                gateway: value.gateway,
                lease_range: None,
                subnet: Some(subnet),
            }]);
        }

        builder.build()
    }
}

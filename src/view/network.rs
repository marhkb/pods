use adw::prelude::*;
use glib::clone::Downgrade;
use gtk::glib;

use crate::engine;
use crate::gettext::gettext;
use crate::gettext::gettext_f;
use crate::gettext::ngettext;
use crate::model;
use crate::utils;
use crate::view;

pub(crate) async fn delete_network_show_confirmation<W>(
    widget: &W,
    network: Option<&model::Network>,
) where
    W: IsA<gtk::Widget> + Downgrade<Weak = glib::WeakRef<W>>,
{
    let Some(network) = network else {
        return;
    };

    let num_containers = network.containers().len();

    if num_containers > 0 {
        let dialog = adw::AlertDialog::builder()
            .heading(gettext("Delete Network?"))
            .body(ngettext(
                "{} container uses this network and will be disconnected from it",
                "{} containers use this network and will be disconnected from it",
                num_containers,
            ))
            .build();

        dialog.add_responses(&[
            ("cancel", &gettext("_Cancel")),
            ("delete", &gettext("_Delete")),
        ]);
        dialog.set_default_response(Some("cancel"));
        dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);

        if "delete" != dialog.choose_future(Some(widget)).await {
            return;
        }
    }

    delete_network(widget, network).await;
}

pub(crate) async fn delete_network<W: IsA<gtk::Widget>>(widget: &W, network: &model::Network) {
    if let Err(e) = network.delete().await {
        utils::show_error_toast(
            widget,
            // Translators: The "{}" is a placeholder for the network name.
            &gettext_f("Could not delete network “{}”", [network.name()]),
            &e.to_string(),
        );
    }
}

pub(crate) fn create_container<W: IsA<gtk::Widget>>(widget: &W, network: Option<model::Network>) {
    let Some(network) = network else { return };

    let Some(client) = network
        .network_list()
        .and_then(|network_list| network_list.client())
    else {
        return;
    };

    view::ContainerCreateOptsDialog::new(
        &client,
        Some(
            engine::opts::ContainerCreateOpts {
                network: Some(network.name()),
                ..Default::default()
            }
            .into(),
        ),
    )
    .present(Some(widget));
}

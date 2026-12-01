use std::{
    collections::{BTreeMap, HashSet},
    net::{Ipv4Addr, TcpListener, UdpSocket},
};

use axum::{
    Json,
    extract::{Path, Query, State},
};
use protect_axum::authorities::AuthDetails;
use rand::{RngExt, distr::Alphanumeric};
use serde::{Deserialize, Serialize};

use crate::{
    api::{
        routes::{AuthUser, ensure_any_authority},
        state::AppState,
    },
    db::{handles, models::Role},
    utils::{
        config::{DEFAULT_INGEST_PORT, LiveInput},
        errors::ServiceError,
    },
};

const DEFAULT_SRT_PORT: u16 = 9000;
/// Ports that are searched for a free one, starting at the default port.
const PORT_SEARCH_RANGE: u16 = 2000;
/// Long enough to resist guessing, and inside the 10 to 79 characters that
/// SRT accepts as a passphrase.
const LINK_KEY_LENGTH: usize = 24;

#[derive(Debug, Deserialize)]
pub struct IngestLinkQuery {
    backend: String,
}

/// A listener address that no other live input uses, with a random key.
#[derive(Debug, Serialize)]
pub struct IngestLink {
    backend: String,
    identifier: String,
    options: BTreeMap<String, String>,
}

fn link_key() -> String {
    rand::rng()
        .sample_iter(&Alphanumeric)
        .take(LINK_KEY_LENGTH)
        .map(char::from)
        .collect()
}

/// A port the system would hand to a listener of `backend` right now.
fn port_is_free(backend: &str, port: u16) -> bool {
    let address = (Ipv4Addr::UNSPECIFIED, port);

    if backend == "srt" {
        UdpSocket::bind(address).is_ok()
    } else {
        TcpListener::bind(address).is_ok()
    }
}

fn free_port(backend: &str, assigned: &HashSet<u16>) -> Option<u16> {
    let first = if backend == "srt" {
        DEFAULT_SRT_PORT
    } else {
        DEFAULT_INGEST_PORT
    };

    (first..first.saturating_add(PORT_SEARCH_RANGE))
        .find(|port| !assigned.contains(port) && port_is_free(backend, *port))
}

fn ingest_link(backend: &str, port: u16, key: String) -> IngestLink {
    let mut options = BTreeMap::new();
    let identifier = if backend == "srt" {
        options.insert("passphrase".to_string(), key);

        format!("srt://0.0.0.0:{port}")
    } else {
        format!("rtmp://0.0.0.0:{port}/live/{key}")
    };

    IngestLink {
        backend: backend.to_string(),
        identifier,
        options,
    }
}

/// **Generate a link for a new live input**
///
/// Returns a listener address on a port that no live input of any channel
/// uses, protected by a random key: the stream key of an RTMP link, or the
/// passphrase of an SRT link.
///
/// ```BASH
/// curl -X GET 'http://127.0.0.1:8787/api/ingest/1/link?backend=rtmp' -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn generate_ingest_link(
    State(state): State<AppState>,
    Path(channel): Path<i32>,
    user: AuthUser,
    details: AuthDetails<Role>,
    Query(query): Query<IngestLinkQuery>,
) -> Result<Json<IngestLink>, ServiceError> {
    ensure_any_authority(&details, &[&Role::GlobalAdmin, &Role::ChannelAdmin])?;
    user.ensure_channel_or_admin(channel)?;

    if !matches!(query.backend.as_str(), "rtmp" | "srt") {
        return Err(ServiceError::BadRequest(
            "unsupported live input backend".to_string(),
        ));
    }

    let assigned: HashSet<u16> =
        handles::select_live_input_identifiers(&state.pool, &query.backend)
            .await?
            .into_iter()
            .filter_map(|identifier| {
                LiveInput {
                    backend: query.backend.clone(),
                    identifier,
                    ..LiveInput::default()
                }
                .listen_port()
                .ok()
            })
            .collect();
    let port = free_port(&query.backend, &assigned)
        .ok_or_else(|| ServiceError::Conflict("no free listener port found".to_string()))?;

    Ok(Json(ingest_link(&query.backend, port, link_key())))
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use crate::utils::config::LiveInput;

    use super::{LINK_KEY_LENGTH, free_port, ingest_link, link_key};

    #[test]
    fn generated_links_are_valid_listeners_with_distinct_keys() {
        let first = link_key();
        let second = link_key();

        assert_eq!(first.len(), LINK_KEY_LENGTH);
        assert_ne!(first, second);

        let rtmp = ingest_link("rtmp", 1940, first.clone());
        let srt = ingest_link("srt", 9004, second.clone());

        assert_eq!(rtmp.identifier, format!("rtmp://0.0.0.0:1940/live/{first}"));
        assert!(rtmp.options.is_empty());
        assert_eq!(srt.identifier, "srt://0.0.0.0:9004");
        assert_eq!(srt.options["passphrase"], second);

        for link in [rtmp, srt] {
            let input = LiveInput {
                backend: link.backend.clone(),
                identifier: link.identifier,
                options: link.options,
                ..LiveInput::default()
            };

            assert!(input.listen_port().is_ok());
            ff_engine::validate_input_protocol_options(&input.backend, &input.options).unwrap();
        }
    }

    #[test]
    fn assigned_ports_are_not_offered_again() {
        let assigned: HashSet<u16> = (1936..1946).collect();
        let port = free_port("rtmp", &assigned).unwrap();

        assert!(port >= 1946);
    }
}

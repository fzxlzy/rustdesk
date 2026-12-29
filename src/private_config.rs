//! Single point of configuration for a private (self-hosted) build.
//!
//! Goal: an organization member installs the client, types in their account
//! password, and nothing else. No "ID/relay server" screen, no key copy/paste,
//! no official RustDesk endpoints.
//!
//! Only ONE value has to be filled in before building:
//!   - `SERVER_HOST`: the hbbs host (domain or IP)
//!
//! The public key is not part of the build anymore. The account API (running
//! beside hbbs on `RENDEZVOUS_PORT - 2`) returns it in `/api/login` and
//! `/api/currentUser`, and the Flutter side applies it to the `key` option.
//! That makes key rotation a server-side-only operation: no client rebuild,
//! no key copied into installers, no key typed by users.
//!
//! Everything else is derived: the API server is `http://<host>:21114`,
//! the relay server is the same host.
//!
//! The values are injected at runtime into `config::OVERWRITE_SETTINGS` (the
//! highest-priority, in-memory layer of `Config::get_option`) and
//! `config::EXE_RENDEZVOUS_SERVER` (the highest-priority rendezvous source).
//! Nothing is written to the user's config file, and the settings are locked
//! by `is_option_can_save`, so they cannot be changed from the settings UI.
//!
//! Note: option names are written as literals on purpose. The client and the
//! server pin different revisions of the `hbb_common` submodule, so relying on
//! its `keys::` constants would make this file brittle across upgrades.

use hbb_common::log;

/// hbbs host. Leaving this empty disables the private build (upstream behavior).
pub const SERVER_HOST: &str = "";

/// Optional preloaded hbbs public key. Leave empty (recommended): the key is
/// delivered by the account API after login. Setting this locks the key at
/// build time via `OVERWRITE_SETTINGS` and prevents login-time delivery from
/// updating it, so it is only useful for offline / pre-login setups.
pub const SERVER_KEY: &str = "";

/// Optional API base URL. Empty means auto-derive `http://<host>:21114`.
/// Set this only when the API is behind a TLS reverse proxy or a non-default port.
pub const API_SERVER: &str = "";

/// Optional relay host. Empty means use `SERVER_HOST`.
pub const RELAY_SERVER: &str = "";

#[inline]
pub fn is_private_build() -> bool {
    !SERVER_HOST.is_empty()
}

/// Restore P2P capabilities that upstream disables for non-official servers.
///
/// `common::get_local_option` forces `enable-udp-punch`, `enable-ipv6-punch`
/// and `enable-webrtc` to "N" when the rendezvous server is not a rustdesk.com
/// host, which pushes traffic onto hbbr for private deployments. These are
/// defaults (not overrides), so a user can still change them later.
fn restore_p2p_defaults() {
    // get_local_option() reads LocalConfig::get_option(), which resolves
    // OVERWRITE_LOCAL_SETTINGS -> LOCAL_CONFIG.options -> DEFAULT_LOCAL_SETTINGS.
    // A non-empty default is enough: get_local_option() only forces "N" when
    // the resolved value is empty, so we leave the user free to override it.
    let Ok(mut defaults) = hbb_common::config::DEFAULT_LOCAL_SETTINGS.write() else {
        return;
    };
    for key in ["enable-udp-punch", "enable-ipv6-punch", "enable-webrtc"] {
        defaults
            .entry(key.to_owned())
            .or_insert_with(|| "Y".to_owned());
    }
}

/// Apply the private configuration. Called once, very early, from
/// `common::global_init()` so every platform and every process type sees it.
pub fn apply() {
    if !is_private_build() {
        return;
    }

    let relay = if RELAY_SERVER.is_empty() {
        SERVER_HOST
    } else {
        RELAY_SERVER
    };

    // OVERWRITE_SETTINGS outranks the on-disk config and DEFAULT_SETTINGS.
    // `is_option_can_save` refuses to persist a key present here, so the
    // network settings become effectively read-only.
    if let Ok(mut overwrite) = hbb_common::config::OVERWRITE_SETTINGS.write() {
        overwrite.insert("custom-rendezvous-server".to_owned(), SERVER_HOST.to_owned());
        if !API_SERVER.is_empty() {
            overwrite.insert("api-server".to_owned(), API_SERVER.to_owned());
        }
        overwrite.insert("relay-server".to_owned(), relay.to_owned());
        if !SERVER_KEY.is_empty() {
            overwrite.insert("key".to_owned(), SERVER_KEY.to_owned());
        }
    }

    // EXE_RENDEZVOUS_SERVER is the first source in Config::get_rendezvous_server
    // and Config::get_rendezvous_servers, so the built-in rs-ny.rustdesk.com
    // constant can never be reached in a private build.
    if let Ok(mut exe_server) = hbb_common::config::EXE_RENDEZVOUS_SERVER.write() {
        *exe_server = SERVER_HOST.to_owned();
    }

    restore_p2p_defaults();
    log::info!(
        "Private build active: rendezvous={}, api={}, key={}",
        SERVER_HOST,
        if API_SERVER.is_empty() {
            "auto (host:21114)"
        } else {
            API_SERVER
        },
        if SERVER_KEY.is_empty() {
            "delivered by account API on login"
        } else {
            "preloaded"
        }
    );
}

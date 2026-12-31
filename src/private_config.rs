//! Single point of configuration for a private (self-hosted) build.
//!
//! Goal: an organization member installs the client, types in their account
//! password, and nothing else. No "ID/relay server" screen, no key copy/paste,
//! no official RustDesk endpoints.
//!
//! Only ONE value has to be filled in before building:
//!   - `SERVER_HOST`: the API server host (domain or IP)
//!
//! Everything about the actual connection is delivered by the account API
//! after login (`/api/login`, and `/api/currentUser` on session restore):
//!   - `key`                      -> `key`
//!   - `rendezvous_server`        -> `custom-rendezvous-server`
//!   - `relay_server`             -> `relay-server`
//!
//! The Flutter side writes these into the service config via `mainSetOption`;
//! `CheckIfRestart` then restarts the rendezvous mediator so they take effect
//! immediately. That makes key rotation and moving hbbs/hbbr a server-side
//! only operation: no client rebuild, no addresses baked into installers.
//!
//! Therefore the ONLY thing locked at build time is `api-server`, so the
//! client knows where to log in. It is injected into
//! `config::OVERWRITE_SETTINGS` (the highest-priority, in-memory layer of
//! `Config::get_option`). Nothing is written to the user's config file.
//!
//! `custom-rendezvous-server`, `relay-server` and `key` are deliberately NOT
//! in `OVERWRITE_SETTINGS`: `is_option_can_save` refuses to persist any key
//! present there, which would block the login-delivered values. Likewise
//! `EXE_RENDEZVOUS_SERVER` is left empty because it outranks
//! `custom-rendezvous-server`. Until login, `RendezvousMediator::start_all`
//! sees no rendezvous host in a private build and starts no connection at
//! all, so the built-in official server is never contacted.
//!
//! Note: option names are written as literals on purpose. The client and the
//! server pin different revisions of the `hbb_common` submodule, so relying on
//! its `keys::` constants would make this file brittle across upgrades.

use hbb_common::log;

/// hbbs/API host. Leaving this empty disables the private build (upstream behavior).
pub const SERVER_HOST: &str = "";

/// Optional API base URL override. Empty means derive `http://<host>:21114`.
/// Set this only when the API is behind a TLS reverse proxy or a non-default port.
pub const API_SERVER: &str = "";

#[inline]
pub fn is_private_build() -> bool {
    !SERVER_HOST.is_empty()
}

/// Custom IDs in a private build are digits only, 6-16 characters.
///
/// Upstream `hbb_common::is_valid_custom_id` requires a leading letter and
/// lives in the untouched submodule, so private builds use their own check.
/// Keep in sync with `changeIdDialog`'s rules and the server's
/// `is_valid_private_id` in rendezvous_server.rs.
#[inline]
pub fn is_valid_private_id(id: &str) -> bool {
    id.len() >= 6 && id.len() <= 16 && id.bytes().all(|b| b.is_ascii_digit())
}

/// The API base URL the client must know before it can log in.
pub fn api_server() -> String {
    if !API_SERVER.is_empty() {
        API_SERVER.to_owned()
    } else {
        format!("http://{}:21114", SERVER_HOST)
    }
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

    // The API address is the only build-time setting. OVERWRITE_SETTINGS
    // outranks the on-disk config and DEFAULT_SETTINGS; `is_option_can_save`
    // refuses to persist a key present here, so it is effectively read-only.
    // All other endpoints stay writable on purpose: they arrive on login.
    if let Ok(mut overwrite) = hbb_common::config::OVERWRITE_SETTINGS.write() {
        overwrite.insert("api-server".to_owned(), api_server());
    }

    // EXE_RENDEZVOUS_SERVER is the first source in Config::get_rendezvous_server,
    // so leaving it empty is required for a login-delivered
    // `custom-rendezvous-server` to win. `RendezvousMediator::start_all` skips
    // connecting entirely while that option is empty in a private build, so
    // the built-in official rendezvous server is never reached either.
    if let Ok(mut exe_server) = hbb_common::config::EXE_RENDEZVOUS_SERVER.write() {
        exe_server.clear();
    }

    restore_p2p_defaults();
    log::info!(
        "Private build active: api={}, hbbs/relay/key delivered on login",
        api_server()
    );
}

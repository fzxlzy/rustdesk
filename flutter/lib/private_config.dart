/// Private (self-hosted) build settings for the Flutter UI.
///
/// Generated/managed by `private_build.py` together with `src/private_config.rs`.
/// Do not edit by hand: only the server address has to be filled in with that
/// script and it writes both files.
///
/// In a private build all external brand URLs are empty, so no link can ever
/// navigate a member to rustdesk.com. `launchExternal*` in common.dart turns
/// an empty URL into a no-op.

import 'dart:async';
import 'dart:convert';

import 'package:flutter/foundation.dart';
import 'package:url_launcher/url_launcher.dart';

import 'models/platform_model.dart';

const bool kPrivateBuild = false;

/// Organization name shown in the UI. Empty keeps the upstream brand.
const String kBrandName = 'RustDesk';

/// External URLs. Empty in a private build.
const String kBrandHomeUrl = 'https://rustdesk.com';
const String kPrivacyUrl = 'https://rustdesk.com/privacy.html';
const String kDownloadUrl = 'https://rustdesk.com/download';
const String kPricingUrl = 'https://rustdesk.com/pricing';
const String kDocsLinuxUrl = 'https://rustdesk.com/docs/en/client/linux/';

/// Self-hosted sign-up page served by the account API at `/register`.
/// Injected by `private_build.py` from --host / --api; empty when not private.
const String kRegisterUrl = '';

/// Open our own sign-up page. `launchExternal` in common.dart is a no-op in
/// private builds, but this URL is fixed at build time and always points at
/// the organization's own server, so it needs a dedicated launcher.
Future<void> launchPrivateRegisterPage() async {
  if (!kPrivateBuild || kRegisterUrl.isEmpty) return;
  final uri = Uri.tryParse(kRegisterUrl);
  if (uri == null) return;
  if (await canLaunchUrl(uri)) {
    await launchUrl(uri);
  }
}

/// Applies the connection config delivered by the self-hosted account API in
/// `/api/login` and `/api/currentUser`: the hbbs public key, the rendezvous
/// (ID) server and the relay server.
///
/// This is what makes "compile in only the API address, get everything else on
/// login" possible: the installer contains no key and no hbbs/hbbr addresses.
/// All three options are merged into the full option set and written in one
/// `mainSetOptions` call, so the Rust side builds a single `CheckIfRestart` and
/// restarts the rendezvous mediator once with every new value already in
/// place. `mainSetOptions` REPLACES the whole set on the Rust side (see
/// `ui_interface::try_set_options`), so sending only these three keys would
/// wipe every other option, including the UI's `OPTIONS` snapshot used by
/// `mainGetApiServer()`. Upstream/official responses have none of these
/// fields, so this is a no-op there.
void applyPrivateServerConfig({
  String? key,
  String? rendezvousServer,
  String? relayServer,
}) {
  if (!kPrivateBuild) return;
  final patch = <String, String>{};
  if (key != null && key.isNotEmpty) patch['key'] = key;
  if (rendezvousServer != null && rendezvousServer.isNotEmpty) {
    patch['custom-rendezvous-server'] = rendezvousServer;
  }
  if (relayServer != null && relayServer.isNotEmpty) {
    patch['relay-server'] = relayServer;
  }
  if (patch.isEmpty) return;
  unawaited(_applyPrivateServerConfig(patch));
}

/// Derive the hbbs/relay hosts from the baked-in API address.
///
/// A private deployment keeps the API, hbbs and hbbr on one host. When hbbs is
/// started without `-r`/`RELAY`, `server_settings()` cannot resolve a host and
/// the login response carries empty `rendezvous_server` / `relay_server`. In
/// that case fall back to the API host plus the default hbbs (21116, added by
/// the Rust side) and relay (21117) ports, so configuring one domain is always
/// enough to get online. IPv6 hosts are re-bracketed for `host:port` use.
Map<String, String> _deriveServerConfig(String api) {
  final trimmed = api.trim();
  if (trimmed.isEmpty) return <String, String>{};
  final uri = Uri.tryParse(trimmed.contains('://') ? trimmed : 'http://$trimmed');
  var host = uri?.host ?? '';
  if (host.isEmpty) return <String, String>{};
  if (host.contains(':')) host = '[$host]';
  return <String, String>{
    'custom-rendezvous-server': host,
    'relay-server': '$host:21117',
  };
}

Future<void> _applyPrivateServerConfig(Map<String, String> patch) async {
  // The account API normally delivers all three values. Fill in the two hosts
  // from the baked API address when they are missing, otherwise an empty
  // login-delivered host leaves `start_all`'s private guard with no server to
  // connect to and the device never registers with hbbs.
  if (!patch.containsKey('custom-rendezvous-server') ||
      !patch.containsKey('relay-server')) {
    final derived = _deriveServerConfig(await bind.mainGetApiServer());
    for (final e in derived.entries) {
      patch.putIfAbsent(e.key, () => e.value);
    }
  }
  if (patch.isEmpty) return;
  final Map<String, dynamic> current;
  try {
    current = jsonDecode(await bind.mainGetOptions()) as Map<String, dynamic>;
  } catch (e) {
    debugPrint('Failed to read options for private server config: $e');
    return;
  }
  final options = <String, String>{
    for (final e in current.entries)
      if (e.value is String) e.key: e.value as String,
  };
  // Session restore sends the same values again; skip the IPC round-trip so it
  // does not trigger a needless rendezvous mediator restart.
  var changed = false;
  for (final e in patch.entries) {
    if (options[e.key] != e.value) {
      options[e.key] = e.value;
      changed = true;
    }
  }
  if (!changed) return;
  await bind.mainSetOptions(json: jsonEncode(options));
}

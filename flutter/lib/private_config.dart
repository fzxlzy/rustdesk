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

/// Applies the hbbs public key delivered by the self-hosted account API in
/// `/api/login` and `/api/currentUser`.
///
/// This is what makes "configure one server address, get the key on login"
/// possible: the installer contains no key, only `SERVER_HOST`. Writing the
/// option through the Rust bridge persists it in the service config and makes
/// the rendezvous mediator reconnect with the new key immediately.
/// Upstream/official responses have no `key`, so this is a no-op there.
void applyPrivateServerKey(String? key) {
  if (!kPrivateBuild || key == null || key.isEmpty) return;
  unawaited(bind.mainSetOption(key: 'key', value: key));
}

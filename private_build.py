#!/usr/bin/env python3
"""Configure a private (self-hosted) RustDesk build in ONE command.

    python private_build.py --host rd.example.com

The API server address is the ONLY value that has to be configured. Everything
about the actual connection -- hbbs host, relay host and public key -- is
delivered by the account API after the user logs in, so none of it is baked
into the installer and all of it can be changed purely server-side.

This is the only configuration step for the client. It writes the two files
that make up the single configuration point:

    src/private_config.rs           Rust side (API address only)
    flutter/lib/private_config.dart  Dart side (brand / external links)

Everything else is derived: API = http://<host>:21114, sign-up page =
<api>/register, P2P options restored, official endpoints and update checks
disabled. Use --reset to restore the upstream (non-private) behavior.
"""

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent
RUST_CFG = ROOT / "src" / "private_config.rs"
DART_CFG = ROOT / "flutter" / "lib" / "private_config.dart"

OFFICIAL_URLS = {
    "kBrandHomeUrl": "https://rustdesk.com",
    "kPrivacyUrl": "https://rustdesk.com/privacy.html",
    "kDownloadUrl": "https://rustdesk.com/download",
    "kPricingUrl": "https://rustdesk.com/pricing",
    "kDocsLinuxUrl": "https://rustdesk.com/docs/en/client/linux/",
}


def replace_const(text: str, name: str, value: str, rust_type: str = "&str") -> str:
    """Replace a `const NAME` declaration, preserving its doc comment."""
    if rust_type == "bool":
        pattern = rf'(const bool {name} = )[^;]+;'
        repl = rf'\g<1>{value};'
    else:
        pattern = rf'(const String {name} = )[^;]+;'
        escaped = value.replace("\\", "\\\\").replace("'", "\\'")
        repl = rf"\g<1>'{escaped}';"
    new, n = re.subn(pattern, repl, text, count=1)
    if n != 1:
        raise RuntimeError(f"Could not find const {name} in {text[:80]}")
    return new


def configure_rust(host: str, api: str) -> None:
    text = RUST_CFG.read_text(encoding="utf-8")
    text = re.subn(
        r'(pub const SERVER_HOST: &str = )"[^"]*";',
        rf'\g<1>"{host}";', text, count=1)[0]
    text = re.subn(
        r'(pub const API_SERVER: &str = )"[^"]*";',
        rf'\g<1>"{api}";', text, count=1)[0]
    RUST_CFG.write_text(text, encoding="utf-8", newline="\n")


def configure_dart(private: bool, brand: str, register_url: str) -> None:
    text = DART_CFG.read_text(encoding="utf-8")
    text = replace_const(text, "kPrivateBuild", "true" if private else "false", "bool")
    text = replace_const(text, "kBrandName", brand or "RustDesk")
    text = replace_const(text, "kRegisterUrl", register_url if private else "")
    for name, official in OFFICIAL_URLS.items():
        text = replace_const(text, name, "" if private else official)
    DART_CFG.write_text(text, encoding="utf-8", newline="\n")


def main() -> int:
    p = argparse.ArgumentParser(description="One-command private build configuration")
    p.add_argument("--host", help="API server host (domain or IP), e.g. rd.example.com")
    p.add_argument("--api", default="", help="API base URL (default: derive http://<host>:21114)")
    p.add_argument("--brand", default="", help="organization name shown in the UI")
    p.add_argument("--reset", action="store_true", help="restore upstream behavior")
    args = p.parse_args()

    if args.reset:
        configure_rust("", "")
        configure_dart(False, "", "")
        print("Reset to upstream (official) behavior.")
        return 0
    if not args.host:
        p.error("--host is required (or use --reset)")

    api = args.api or f"http://{args.host}:21114"
    register_url = api.rstrip("/") + "/register"
    configure_rust(args.host, args.api)
    configure_dart(True, args.brand, register_url)
    print("Private build configured:")
    print(f"  API      : {api}")
    print(f"  register : {register_url}")
    print(f"  brand    : {args.brand or 'RustDesk'}")
    print("  hbbs / relay / key : delivered by the account API on login")
    print("\nNext: python build.py --flutter --no-drm   (then package/distribute)")
    return 0


if __name__ == "__main__":
    sys.exit(main())

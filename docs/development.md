# Development reference

## Development

Install stable Rust (GPUI requires the current stable toolchain), Node.js 24+
and your platform tools, then:

```sh
npm ci
npm run dev
npm run dev -- --settings
npm run check
npm test
npm run test:ui
npm run build
```

`METRA_CONFIG_DIR` selects isolated test settings. Closing a panel keeps Metra
running. The native UI lives in `desktop-gpui/` and shares the root collector,
SQLite settings and updater. `npm run dev` builds the native executable directly.

macOS requires Xcode command line tools. Windows requires Visual Studio C++
build tools and the Windows SDK. Linux requires Clang, CMake, pkg-config,
Fontconfig, XKB, Wayland development libraries and a Vulkan driver; positioned
overlays use X11/XWayland. See [Linux setup](linux.md).

The collector builds without Node, Tauri, GTK or a webview:

```sh
cargo build --release --locked --no-default-features --target-dir target/collector
target/collector/release/metra --usage-json
target/collector/release/metra --watch-json
```

Watch mode accepts `refresh` lines on stdin and exits when stdin closes. See the [Omarchy integration](../integrations/omarchy/README.md).

## Packaging and updates

For local macOS installation, first run `npm run setup:local-signing` once, then build the `.app` and run `npm run install:local`. It backs up the previous app, preserves settings, clears extended attributes and verifies the local signature.

The setup creates a persistent self-signed `Metra Local Development` identity in the default user Keychain, restricted to use by `codesign`. It does not add a trusted system root and is not a Developer ID for public distribution. Installation pins the designated requirement to `dev.metra.desktop` and the certificate fingerprint; missing or ambiguous identities fail instead of falling back to ad-hoc signing. `METRA_LOCAL_SIGNING_IDENTITY` can select another unique certificate name. Keep the same certificate and private key across updates.

Cursor compatibility mode prefers the CLI access token (`cursor-access-token` / `cursor-user` in the macOS Keychain, otherwise the CLI `auth.json` in `~/.cursor` on macOS, `%APPDATA%/Cursor` on Windows or `$XDG_CONFIG_HOME/cursor` on Linux). It skips expired JWTs and falls back to the desktop token when CLI credentials are unavailable or usage authentication rejects them. CLI Keychain reads are cached for 10 seconds. Refused reads wait 10 minutes before another probe, with file and desktop fallback still available.

On macOS, the desktop fallback accesses Cursor's item through Security.framework. Choose Always Allow on the first system prompt to remember access for Metra. Imported tokens from either source are stored in Metra's `dev.metra.desktop.cursor-token` login Keychain item and zeroized process memory. Restart reuse requires a matching SHA-256 fingerprint of the local token. A changed or malformed record is removed before reimport. Cursor's decryption key stays in its original Keychain item. Keep that item's access restricted to authorized apps.

On Windows, the desktop fallback opens Cursor's state database and `Local State` read-only. Metra uses current-user DPAPI and authenticated AES-GCM for the encrypted desktop format. The token cache stays in memory. If Metra cannot decrypt a local token, it shows the read error and keeps the last successful usage reading. When every queried usage endpoint returns HTTP 401, Metra clears the rejected token cache and retries with the desktop credential once.

Removing the local desktop token or disabling compatibility mode clears the desktop token cache.

```sh
npm ci
node scripts/package-native.mjs
# macOS universal DMG:
rustup target add aarch64-apple-darwin x86_64-apple-darwin
node scripts/package-native.mjs --universal
```

`scripts/package-native.mjs` delegates to the GPUI packager. It builds the native
binary, then reuses the existing Tauri bundler metadata and NSIS hooks for macOS
and Windows; Linux uses a native Debian package without GTK/WebKit dependencies.
Public names remain unchanged: macOS DMG, Windows per-user NSIS and portable EXE,
and Linux Debian package. No WebView runtime is required. `CARGO_TARGET_DIR`
selects the Rust build directory; bundler staging is `target/gpui-package/`.

macOS packaging retains both `.app` and DMG. `npm run install:local` installs
`target/gpui-package/release/bundle/macos/Metra.app`; pass a different `.app` path
as an argument when installing a universal build. Local packages can use
`APPLE_SIGNING_IDENTITY` from the build machine's Keychain and default to ad-hoc signing.
The local installer applies the persistent signing identity described above.

For tagged macOS releases, configure the GitHub `release` environment with the
original Tauri Developer ID secret names. Set
`APPLE_CERTIFICATE` to the Base64 encoding of a password-protected Developer ID
Application PKCS#12 export containing the certificate and its private key. Set
`APPLE_CERTIFICATE_PASSWORD` to its export password. The bundler imports the
identity for signing. Release CI verifies the application identifier and the
Developer ID signature on both architectures inside the finished DMG. When
both secrets are absent, CI reports that it is producing an ad-hoc build.
Keep the same Apple developer team and bundle identifier across updates so
Keychain can recognize the application when a certificate is renewed.

`npm run build:portable` builds the release executable in
`desktop-gpui/target/release/`; `npm run package` creates named release assets.

### Release tags and update feeds

The GitHub `release` environment accepts only `v*` tags. GitHub rejects deployments from `main`. Merge the version changes, release notes and any workflow changes into remote `main` first. Check out the selected release commit, run `git fetch origin main` and confirm `git merge-base --is-ancestor HEAD FETCH_HEAD` succeeds before creating and pushing the version tag.

The first deployment runs as part of the release whose tag contains the shared workflow. To retry a feed sync or trigger one from another app, select a published Metra tag containing that workflow, starting with `v0.6.9`. For example, run `gh workflow run update-feed.yml --repo eyotang/Metra --ref v0.6.9`. The tag selects the workflow code. Each app’s latest stable release supplies its manifest.

Metra checks for a newer stable version with one HTTPS GET for `latest.json` on Cloudflare Workers Static Assets. If the file is unavailable or invalid, it requests the same asset from the latest public GitHub Release. The manifest contains the version, release notes and the Windows x64 installer signature. When the user accepts an update, the installed Windows app downloads the installer from the matching GitHub tag, verifies it with the embedded Minisign public key, and launches NSIS with `/S /NS`. Windows portable, macOS and Linux open the release page for manual installation.

The native app retries failed checks after 5, 10 and 20 minutes, then waits 24 hours. A successful check restores the daily schedule. Manual failures during a retry sequence or the 24-hour wait after exhaustion leave the pending timer in place. For a 403 or 429 response from either host, the updater observes `Retry-After` in seconds and, when `X-RateLimit-Remaining` is zero, `X-RateLimit-Reset`.

The standalone `tools/release-sign` reads `METRA_SIGNING_PRIVATE_KEY` and the optional `METRA_SIGNING_PRIVATE_KEY_PASSWORD`. Release CI uses the existing signing key and publishes both `latest.json` and the detached Windows `.sig` for compatibility with installed clients.

One Cloudflare Worker named `desktop-updates` serves every registered application. Metra reads `/metra/latest.json`. To add an application, map its directory name to its public GitHub repository in [apps.json](../packaging/cloudflare/apps.json). Its latest stable release must include a `latest.json` asset whose `version` matches the release tag, with an optional leading `v` in the tag. Each application continues to publish and sign its own installers.

The shared deployment reads the current registry from `main` and stages every application's manifest in a fresh directory. It checks each GitHub asset's SHA-256 digest before publishing the complete directory tree. If any source fails validation, the previous deployment continues serving all applications. After uploading, the workflow verifies every public URL byte for byte and lists the URLs in the run summary. [Cloudflare Static Assets](https://developers.cloudflare.com/workers/static-assets/)

Set `CLOUDFLARE_ACCOUNT_ID` and `CLOUDFLARE_API_TOKEN` in the GitHub `release` environment. Use the account ID from Workers & Pages, scope the token to that account and enable its `workers.dev` subdomain. Metra syncs automatically after the signed assets are public. Other apps need permission to dispatch the shared workflow. [Cloudflare deployment credentials](https://developers.cloudflare.com/workers/ci-cd/external-cicd/github-actions/)

With Cloudflare’s granular roles, creating `desktop-updates` requires **Admin** at the Workers product scope. An administrator can create the Worker in the dashboard first, then grant the deployment token **Editor** for that Worker and **Metadata Read-Only** at the Workers product scope for the account subdomain lookup. [Workers roles and scopes](https://developers.cloudflare.com/workers/authorization/workers/) · [Subdomain API permissions](https://developers.cloudflare.com/api/workers/subdomains/methods/get/)

If `release-feed-url` returns HTTP 403 before packaging, check the account ID, the token’s account scope and any client IP restrictions affecting GitHub Actions. After correcting access, use `gh run rerun <release-run-id> --failed --repo eyotang/Metra` to resume the original tag build. A feed-only sync reads the latest public release, which can still be the previous version.

Release builds resolve the feed URL from the account’s Workers subdomain. To use an existing custom domain, set the GitHub Actions variable `METRA_UPDATE_FEED_URL` to the full HTTPS URL of its `latest.json`. For a source build, set the same environment variable before running Cargo. A build with no configured URL reads the public [GitHub Releases manifest](https://github.com/eyotang/Metra/releases/latest/download/latest.json).

### Desktop runtime and verification

Controls use GPUI Kit, with embedded fonts and locale data. Provider refreshes,
settings saves, sign-in and update operations run off the UI thread. The runtime
owns state independently of panel windows, preserving edits across refreshes.

Native CI checks provider contracts, seven-language formatting, lifecycle,
bubble input, offscreen recovery and legacy configuration migration on Linux,
macOS and Windows. Packaging validates Windows PE resources/DPI metadata and
macOS identity, signing, architecture and DMG integrity. Windows installers retain
the v0.2.2 silent-upgrade acceptance test. Real mixed-DPI dragging still requires
hardware acceptance. See [migration acceptance](migrations/gpui-parity.md) for
current evidence and remaining checks.

The previous Tauri/WebView implementation remains as a regression reference:
`npm run dev:legacy`, `npm run build:legacy`, `npm run frontend:build` and
`npm run test:legacy-ui` (after `npx playwright install chromium webkit`). Its
native acceptance scripts exercise the reference implementation, not GPUI.
Normal npm build/package commands produce GPUI artifacts.

## Code layout

| Path | Responsibility |
| --- | --- |
| `desktop-gpui/src/` | GPUI views, tray runtime and native window adapters |
| `src/geometry.rs`, `src/platform.rs` | Shared geometry, startup registration and native input |
| `src/providers/`, `src/service.rs` | Account discovery and usage collection |
| `src/settings.rs`, `src/settings_change.rs`, `src/model.rs` | SQLite settings, commands and data model |
| `src/headless.rs`, `src/updater.rs` | JSON transport and signed updates |
| `tauri.conf.json`, `packaging/` | Installer metadata and compatibility hooks |
| `scripts/package-gpui*.mjs`, `scripts/smoke-gpui.mjs` | Native packaging and lifecycle acceptance |
| `frontend/`, `src/app.rs`, `tests/ui/` | Legacy shell and browser regression reference |

[MIT License](../LICENSE). GPUI/GPUI Kit use Apache-2.0 and ICU4X uses Unicode-3.0;
notices are bundled in `assets/THIRD_PARTY_NOTICES.txt`. Inter retains its OFL
license in `assets/fonts/`.

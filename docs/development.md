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

### Tool discovery

At startup, Metra checks installation and sign-in for Cursor, Codex, Claude
Code and Antigravity CLI (`agy`). In **Settings**, installed tools that require
sign-in have a **Sign in** button next to their name. Complete sign-in in the
window that opens. Metra checks again automatically. **Rescan tools** runs
another check on demand.

The dashboard shows every signed-in tool. The checkboxes in **Settings →
Provider display** control which tools appear in the bubble and status bar.
Hidden tools continue to refresh. Metra adds each provider once and retains
its visibility, order, label and color across sign-outs and reinstalls.
Reading precise Cursor usage still requires explicit consent.

Auto-dock is on by default. Turning it off in Settings keeps it off across
restarts.

For development, use `METRA_CURSOR_PATH`, `METRA_CODEX_PATH`,
`METRA_CLAUDE_PATH` or `METRA_AGY_PATH` to point to a specific CLI executable.
The Antigravity collector uses [`agy usage --json`](https://antigravity.google/docs/cli/commands/usage/)
in CLI 1.5.22 and later. Gemini API key sign-in does not support that command.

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

After GitHub publishes the signed packages, `update-feed.yml` downloads the latest stable release’s `latest.json`. It checks the asset's SHA-256 digest and version, then commits the exact file to `metra/latest.json` on the `main` branch of [eyotang/app-update](https://github.com/eyotang/app-update). If another application pushes first, the workflow retries on the latest commit. Identical files produce no commit.

Metra checks for a newer stable version with one HTTPS GET for `latest.json` on Cloudflare Workers Static Assets. If the file is unavailable or invalid, it requests the same asset from the latest public GitHub Release. The manifest contains the version, release notes and a URL and Minisign signature for each supported package.

Background checks only show a bubble dot, tray menu item and banner. **Check for updates** in the usage panel starts downloading the matching package from the GitHub tag as soon as it finds a newer version. The panel shows progress and speed, or a six-second notice if Metra is current. If the build has no matching signed package, Metra opens the GitHub release page.

Metra verifies the download with its embedded Minisign public key. Users can cancel and discard the update or continue in the same panel.

| Manifest platform | Package | Action after verification |
| --- | --- | --- |
| `windows-x86_64` | Windows x64 installer | **Restart now** launches NSIS with `/S /NS`. The installer restarts Metra. |
| `windows-x86_64-portable` | Portable EXE | **Show in folder** reveals the new executable in Downloads. |
| `darwin-universal` | Universal DMG | **Open package** opens the disk image from Downloads for manual installation. |
| `linux-x86_64` | Debian package | **Open package** opens the DEB from Downloads for manual installation. |

The native app retries failed checks after 5, 10 and 20 minutes, then waits 24 hours. A successful check restores the daily schedule. Manual failures during a retry sequence or the 24-hour wait after exhaustion leave the pending timer in place. For a 403 or 429 response from either host, the updater observes `Retry-After` in seconds and, when `X-RateLimit-Remaining` is zero, `X-RateLimit-Reset`.

The standalone `tools/release-sign` reads `METRA_SIGNING_PRIVATE_KEY` and the optional `METRA_SIGNING_PRIVATE_KEY_PASSWORD`. Release CI signs all four packages and verifies each signature against the embedded key. It passes the three additional signatures to `scripts/generate-latest-json.mjs` via `--signatures-dir`. Only the Windows installer retains a public detached `.sig` alongside `latest.json` for compatibility with installed clients.

The Metra `release` environment needs a credential that can push to `eyotang/app-update`. Configure `APP_UPDATE_TOKEN` with **Contents** read and write access to that repository or `APP_UPDATE_DEPLOY_KEY` with the private half of a dedicated writable deploy key. Each application publishes only its own directory.

The `app-update` repository holds the Cloudflare credentials and deployment workflow. Every push to its `main` branch queues a deployment of all application manifests to the existing `app-update` Worker. The workflow verifies each manifest at `/<app>/latest.json`. Only `/metra/latest.json` serves the Metra manifest on this Worker. The deployment token needs **Editor** for the existing Worker. [Workers roles and scopes](https://developers.cloudflare.com/workers/authorization/workers/)

Recover a failed release at the step where it stopped.

- If GitHub has yet to publish the packages, rerun the failed jobs of the original tag build.
- If the packages are public and the manifest commit is missing, dispatch `gh workflow run update-feed.yml --repo eyotang/Metra --ref v0.6.10` or use a later published tag. The tag selects the workflow code. The most recent stable release supplies the manifest. The unpublished `v0.6.9` tag predates this workflow.
- If the commit is present and deployment failed, rerun [the deployment in app-update](https://github.com/eyotang/app-update/actions/workflows/deploy.yml) on `main`. For a Cloudflare 403, check the account ID, token scope and IP restrictions in that repository.

Release builds use `https://app-update.bensetang.workers.dev/metra/latest.json` directly. To use an existing custom domain, set the GitHub Actions variable `METRA_UPDATE_FEED_URL` to the full HTTPS URL of its `latest.json`. For a source build, set the same environment variable before running Cargo. A build with no configured URL reads the public [GitHub Releases manifest](https://github.com/eyotang/Metra/releases/latest/download/latest.json).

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

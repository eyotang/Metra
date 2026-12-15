# Metra

**English** · [简体中文](README.zh-CN.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Русский](README.ru.md)

## Overview

**Your AI coding usage, at a glance.**

Keep Cursor, Codex and Claude Code limits, tokens and costs in a small desktop companion. Available on **macOS, Windows and Linux**.

- **Always within reach.** Drag the floating bubble anywhere, dock it at the edge, or use the status bar.
- **One place for three tools.** See available quotas, reset times and usage without switching apps.
- **Make it yours.** Customize provider order, labels, colors and refresh intervals. Seven interface languages, with automatic detection.

The desktop interface uses GPUI and GPUI Kit, with no WebView runtime.

| Usage details | Display settings |
| :---: | :---: |
| <img src="docs/assets/readme/usage-demo.png" alt="Usage details" width="320"> | <img src="docs/assets/readme/settings-demo.png" alt="Display settings" width="320"> |

Current interface with simulated usage data; no real account information. Available data varies by provider and sign-in method.

## Get started

**[Download the latest release](https://github.com/eyotang/Metra/releases/latest)**

| Platform | Choose | Install |
| --- | --- | --- |
| macOS | `*-macos-universal.dmg` | Open the DMG and drag Metra to Applications. |
| Windows x64 | `*-windows-x64-setup.exe` | Run the installer, or use the portable EXE. |
| Linux x64 | `*-linux-x64.deb` | Install the package: `sudo apt install ./Metra-*-linux-x64.deb`. |

On macOS, after moving the app to Applications, run this before the first launch to remove the quarantine attribute:

```sh
sudo xattr -dr com.apple.quarantine /Applications/Metra.app
```

When upgrading from an ad-hoc signed build to a Developer ID release, Keychain may ask for access again. Choose **Always Allow** for Metra to remember access to that item across updates signed by the same team.

Launch Metra, sign in to the tools you use, then click the bubble to see usage. Enable **Cursor compatibility** in Settings if you want exact Cursor usage; it requires your consent to read local credentials. Drag the bubble to reposition it, including across monitors on Windows. With auto-dock on, it tucks against the edge of the monitor where you drop it.

Use Settings to change the language, refresh interval or launch-at-startup. Closing a panel keeps Metra running; quit from Settings or the tray menu.

Metra checks for updates at startup and daily while running. It reads its update manifest from `/metra/latest.json` on Cloudflare. If that request fails, it reads the same file from GitHub Releases. If both fail, Metra retries after 5, 10 and 20 minutes and respects any longer wait the server requests. After three failed retries, the next automatic check is 24 hours later.

A dot on the floating bubble and a tray menu item indicate an available update. You can also choose **Check for updates** in the usage panel. If Metra is up to date, a message appears at the bottom of the panel for six seconds. The Windows x64 installed version can apply signed updates in Metra. The Windows portable version, macOS and Linux open the GitHub release page for manual installation.

[Linux setup](docs/linux.md) · [Omarchy widget](integrations/omarchy/README.md)

## Develop & contribute

Install **Node.js 24+**, **stable Rust** and the platform tools below. Fork this repository and clone your fork, then run from its root:

| Platform | Tools |
| --- | --- |
| macOS | Xcode command line tools |
| Windows | Visual Studio C++ build tools, Windows SDK |
| Linux | Clang, CMake, pkg-config, Fontconfig, XKB, Wayland, Vulkan; X11/XWayland |

```sh
npm ci
npm run dev
```

Before submitting a PR:

```sh
npm run check
npm test
npm run test:ui
```

Start in `desktop-gpui/src/` for UI, `src/providers/` for collectors, and `src/service.rs` for refresh logic. Use `METRA_CONFIG_DIR` for isolated test settings.

Open a focused PR explaining the problem, the change and how you verified it. Include screenshots for UI changes; update all seven translation catalogs and README editions when affected.

On macOS, Metra stores the imported Cursor sign-in token in its own system Keychain item and caches it in memory. A changed local token or failed authentication triggers reimport. Signing out of Cursor or disabling compatibility mode clears the cache. The Cursor decryption key is not copied; credentials never enter settings files or logs.

Cursor usage prefers the CLI sign-in and falls back to the desktop app when unavailable or rejected. On Windows, Metra reads encrypted desktop tokens with the current Windows account. If decryption fails, Metra reports the error and keeps the last successful usage reading.

For a local macOS install, run `npm run setup:local-signing` once, then `npm run build` and `npm run install:local`. Reuse the same signing identity across updates so Keychain access remains bound to Metra.

[Build, packaging and collector reference](docs/development.md) · [Issues](https://github.com/eyotang/Metra/issues) · [Pull requests](https://github.com/eyotang/Metra/pulls)

[MIT licensed.](LICENSE)

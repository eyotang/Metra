# Metra

**English** · [简体中文](README.zh-CN.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Русский](README.ru.md)

## Overview

**Your AI coding usage, at a glance.**

Track quotas, token counts and costs for Cursor, Codex, Claude Code and Antigravity CLI (`agy`) on **macOS, Windows and Linux**.

- **Always within reach.** Drag the floating bubble anywhere, dock it at the edge, or use the status bar.
- **All your tools in one place.** See available quotas, reset times and usage without switching apps.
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

Metra scans for installed tools at startup. In **Settings**, click **Sign in** next to a tool and finish signing in. Metra checks again automatically. To find a newly installed tool, click **Rescan tools**.

The usage panel shows all tools you’re signed in to. Metra adds each tool once and keeps its order, label and color across sign-outs and reinstalls.

In **Settings → Provider display**, select the tools to show in the bubble and status bar. Metra still detects hidden tools automatically and shows them in the usage panel. Your choices persist across restarts.

Click the bubble to see usage. For exact Cursor usage, enable **Cursor compatibility** in Settings and allow Metra to read local credentials.

Drag the bubble to reposition it, including across monitors on Windows. By default, when you release the bubble, it slides to the edge of the current monitor and shrinks. If you turn off **Auto-dock** in Settings, it stays off until you turn it back on.

Use Settings to change the language, refresh interval or launch-at-startup. Closing a panel keeps Metra running; quit from Settings or the tray menu.

Metra checks for updates at startup and daily while running. It reads its update manifest from `/metra/latest.json` on Cloudflare. If that request fails, it reads the same file from GitHub Releases. If both fail, Metra retries after 5, 10 and 20 minutes and respects any longer wait the server requests. After three failed retries, the next automatic check is 24 hours later.

Background checks only announce new versions with a dot on the bubble, a tray menu item and a banner. Click **Check for updates** in the usage panel to download any available update immediately and see progress and speed in place. If Metra is up to date, a message appears at the bottom of the panel for six seconds.

After signature verification, choose **Restart now** to update an installed copy of Metra on Windows x64. On macOS and Linux x64, choose **Open package** to open the DMG or DEB in Downloads and finish installation manually. On Windows x64 portable, **Show in folder** reveals the new EXE in Downloads. Choose **Cancel** to discard the update. If no signed package is available for your build, Metra opens the GitHub release page.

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

Metra reads Antigravity quotas with `agy usage --json`. To use a specific `agy` executable, set `METRA_AGY_PATH` to its full path.

Open a focused PR explaining the problem, the change and how you verified it. Include screenshots for UI changes; update all seven translation catalogs and README editions when affected.

On macOS, Metra stores the imported Cursor sign-in token in its own system Keychain item and caches it in memory. A changed local token or failed authentication triggers reimport. Signing out of Cursor or disabling compatibility mode clears the cache. The Cursor decryption key is not copied; credentials never enter settings files or logs.

Cursor usage prefers the CLI sign-in and falls back to the desktop app when unavailable or rejected. On Windows, Metra reads encrypted desktop tokens with the current Windows account. If decryption fails, Metra reports the error and keeps the last successful usage reading.

For a local macOS install, run `npm run setup:local-signing` once, then `npm run build` and `npm run install:local`. Reuse the same signing identity across updates so Keychain access remains bound to Metra.

[Build, packaging and collector reference](docs/development.md) · [Issues](https://github.com/eyotang/Metra/issues) · [Pull requests](https://github.com/eyotang/Metra/pulls)

[MIT licensed.](LICENSE)

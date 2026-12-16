# Metra

[English](README.md) · **简体中文** · [日本語](README.ja.md) · [한국어](README.ko.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Русский](README.ru.md)

## 软件介绍

**AI 编程用量，一眼掌握。**

在桌面一角查看 Cursor、Codex、Claude Code 和 Antigravity CLI（`agy`）的额度、Token 与费用。支持 **macOS、Windows 和 Linux**。

- **随时看，不打断。** 悬浮球自由拖动、吸边收起，也可切换状态栏模式。
- **多种工具，一处查看。** 快速了解可用额度、重置时间和使用情况。
- **按你的习惯来。** 自定义服务顺序、标签、颜色和刷新周期；支持七种界面语言与自动识别。

桌面界面使用 GPUI 和 GPUI Kit，无需 WebView 运行时。

| 用量详情 | 显示设置 |
| :---: | :---: |
| <img src="docs/assets/readme/usage-demo.png" alt="用量详情" width="320"> | <img src="docs/assets/readme/settings-demo.png" alt="显示设置" width="320"> |

当前界面，使用模拟用量展示，不含真实账号信息。可显示的数据取决于服务及登录方式。

## 使用说明

**[下载最新版本](https://github.com/eyotang/Metra/releases/latest)**

| 系统 | 选择文件 | 安装方式 |
| --- | --- | --- |
| macOS | `*-macos-universal.dmg` | 打开 DMG，将 Metra 拖入 Applications。 |
| Windows x64 | `*-windows-x64-setup.exe` | 运行安装包，或使用便携 EXE。 |
| Linux x64 | `*-linux-x64.deb` | 安装软件包：`sudo apt install ./Metra-*-linux-x64.deb`。 |

macOS：将应用移入 Applications 后，首次启动前执行，移除隔离标记：

```sh
sudo xattr -dr com.apple.quarantine /Applications/Metra.app
```

从临时签名版升级到 Developer ID 签名版时，钥匙串可能会再次询问是否允许 Metra 访问某个项目。选择**始终允许**后，同一开发团队签名的后续版本可以沿用该项目的授权。

Metra 启动时自动扫描已安装的工具。在**设置**中点击工具名称旁的**登录**，按提示完成登录后，Metra 会自动检测。新安装工具后，可点击**重新扫描**。

用量面板显示所有已登录的工具。每个工具只添加一次，退出登录或卸载后仍保留原来的顺序、标签和颜色。

在**设置 → 服务显示**中，勾选要在悬浮球和状态栏显示的服务。取消勾选后，Metra 仍会自动检测该服务并在用量面板显示。重启后会保留你的选择。

点击悬浮球即可查看用量。要查看 Cursor 精确用量，请在设置中开启 **Cursor 个人兼容模式**，并授权 Metra 读取本地凭据。

拖动悬浮球即可调整位置，在 Windows 上也可以拖到其他显示器。**自动吸边**默认开启，松手后悬浮球会滑向当前屏幕边缘并收起。手动关闭后，重启 Metra 也会保留该选择。

在设置中调整语言、刷新周期和开机启动。关闭面板后继续后台运行；退出请使用设置或托盘菜单。

Metra 会在启动时检查更新，运行期间每天检查一次。它先从 Cloudflare 的 `/metra/latest.json` 读取 Metra 更新清单，请求失败时再从 GitHub Releases 读取同一份文件。如果两处都失败，Metra 会依次等待 5、10、20 分钟重试，并遵守服务器要求的更长等待时间。三次重试都失败后，下次自动检查在 24 小时后。

后台检查发现新版时，只会通过悬浮球圆点、托盘菜单和面板横幅提醒你。在用量面板点击**检查更新**，发现新版就会立即下载，并在原处显示进度和速度。如果已是最新版本，面板底部的提示会在 6 秒后自动消失。

签名验证通过后，Windows x64 安装版可点击**立即重启**完成更新。macOS 和 Linux x64 可点击**打开安装包**，手动安装“下载”文件夹中的 DMG 或 DEB。Windows x64 便携版可点击**在文件夹中显示**查看下载的新版 EXE。点击**取消**可丢弃本次更新。如果没有适用的签名安装包，Metra 会打开 GitHub 发布页。

[Linux 配置](docs/linux.md) · [Omarchy 插件](integrations/omarchy/README.md)

## 开发贡献指南

准备 **Node.js 24+**、**稳定版 Rust** 和下表中的系统工具。Fork 本仓库并克隆你的 Fork，在项目根目录运行：

| 系统 | 开发工具 |
| --- | --- |
| macOS | Xcode 命令行工具 |
| Windows | Visual Studio C++ 构建工具、Windows SDK |
| Linux | Clang, CMake, pkg-config, Fontconfig, XKB, Wayland, Vulkan; X11/XWayland |

```sh
npm ci
npm run dev
```

提交 PR 前验证：

```sh
npm run check
npm test
npm run test:ui
```

修改界面从 `desktop-gpui/src/` 入手，采集逻辑看 `src/providers/`，刷新逻辑看 `src/service.rs`。使用 `METRA_CONFIG_DIR` 隔离测试配置。

Metra 通过 `agy usage --json` 读取 Antigravity 额度。如需指定 `agy` 可执行文件，请将 `METRA_AGY_PATH` 设为其完整路径。

每个 PR 聚焦一个问题，说明改动原因、效果和验证方式；界面改动附截图。涉及文案或说明时，同步更新七种语言的翻译和 README。

在 macOS 上，Metra 将导入的 Cursor 登录令牌保存到自己的系统钥匙串条目，并缓存在内存中。本地令牌变化或认证失效时重新导入；退出 Cursor 登录或关闭兼容模式时清除缓存。不复制 Cursor 解密密钥，凭据不会写入设置文件或日志。

Cursor 用量优先复用 CLI 登录，凭据不可用或认证失败时回退到桌面应用。在 Windows 上，Metra 使用当前系统账户解密桌面版令牌。解密失败时会显示错误，并保留上次成功读取的用量。

macOS 本地安装：首次运行 `npm run setup:local-signing`，之后运行 `npm run build` 和 `npm run install:local`。更新时复用同一签名身份，使钥匙串授权绑定到 Metra。

[构建、打包与采集器参考](docs/development.md) · [Issues](https://github.com/eyotang/Metra/issues) · [Pull requests](https://github.com/eyotang/Metra/pulls)

[采用 MIT 许可证。](LICENSE)

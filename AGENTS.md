# macOS 本地安装

交付 macOS 本地安装时，构建完成后使用 `npm run install:local`。这个入口负责备份、保留配置、每次执行 `xattr -cr`、复查隔离属性及验证签名；脚本成功后才算安装完成。

# 多语言与 README

应用支持英语（en）、简体中文（zh-CN）、日语（ja）、韩语（ko）、法语（fr）、德语（de）、俄语（ru）。新增或修改界面文案时同步维护 `assets/locales/` 中全部语言，保持键名和占位符一致；新增语言时同时接通语言菜单、设置序列化和系统语言识别，并验证语言切换与设置往返保存。

README 以 `README.md` 为英语入口，其他版本为 `README.zh-CN.md`、`README.ja.md`、`README.ko.md`、`README.fr.md`、`README.de.md`、`README.ru.md`。每份 README 顶部提供完整语言导航；功能、安装、构建和更新说明发生变化时同步维护各语言版本。 README 正文统一按「软件介绍 → 使用说明 → 开发贡献指南」排列：介绍配当前界面的脱敏演示截图，使用说明优先给出最新版本下载和按系统安装步骤，贡献指南包含开发启动、验证和 PR 指引；保持简洁，详细构建与架构说明放入 `docs/development.md`。

# 发布分支与标签

每次发布新版本，必须先将本次发布的改动（含版本号和发布说明）合入远端 `main`。检出 `main` 上选定的发布提交，执行 `git fetch origin main`，再运行 `git merge-base --is-ancestor HEAD FETCH_HEAD`。只有检查成功，才在该提交上创建并推送 `v<版本号>` 标签，触发发布。

# 发布环境与更新清单

GitHub 的 `release` 环境只允许 `v*` 标签部署。首次上线和发布流程变更都随包含相应工作流的正式版本标签生效。从 `main` 直接运行会被环境保护规则拒绝。手动补发清单时，使用指向 `app-update` 的已发布 Metra 标签（自 `v0.6.10` 起），例如 `gh workflow run update-feed.yml --ref v0.6.10`。`v0.6.9` 发布失败，其标签保留用于追溯。

正式构建使用公开地址 `https://app-update.bensetang.workers.dev/metra/latest.json`。部署令牌应对目标账号下的现有 Worker `app-update` 有编辑权限。若发布在公开安装包前失败，修复后重跑原标签发布任务的失败步骤。单独同步清单只会读取当前公开的稳定版。详见[发布与更新说明](docs/development.md#release-tags-and-update-feeds)。

GitHub Release 公开后，统一由 `update-feed.yml` 读取 `main` 上的 `packaging/cloudflare/apps.json`，汇总所有已登记应用的最新稳定版清单，按应用目录一次性部署到共享 Worker。发布完成前，确认公网 `/metra/latest.json` 的版本与本次标签一致，文件与 GitHub Release 的 `latest.json` 逐字节相同。兼容地址 `/` 和 `/latest.json` 也应直接返回同一文件。

# 发布描述

创建或编辑发布说明（`docs/releases/<tag>.md` 和 GitHub Release 正文）时，始终先写完整英语部分，再写中文部分。每次发布都保留 macOS 的 `xattr` 说明及以下命令，说明在将应用移入 Applications 后、首次启动前执行，用于移除隔离标记：

```sh
sudo xattr -dr com.apple.quarantine /Applications/Metra.app
```

发布前检查两种语言的顺序及 `xattr` 命令均存在；编辑已有草稿时同步更新 GitHub Release 正文。

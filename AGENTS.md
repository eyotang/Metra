# macOS 本地安装

交付 macOS 本地安装时，构建完成后使用 `npm run install:local`。这个入口负责备份、保留配置、每次执行 `xattr -cr`、复查隔离属性及验证签名；脚本成功后才算安装完成。

# 多语言与 README

应用支持英语（en）、简体中文（zh-CN）、日语（ja）、韩语（ko）、法语（fr）、德语（de）、俄语（ru）。新增或修改界面文案时同步维护 `assets/locales/` 中全部语言，保持键名和占位符一致；新增语言时同时接通语言菜单、设置序列化和系统语言识别，并验证语言切换与设置往返保存。

README 以 `README.md` 为英语入口，其他版本为 `README.zh-CN.md`、`README.ja.md`、`README.ko.md`、`README.fr.md`、`README.de.md`、`README.ru.md`。每份 README 顶部提供完整语言导航；功能、安装、构建和更新说明发生变化时同步维护各语言版本。 README 正文统一按「软件介绍 → 使用说明 → 开发贡献指南」排列：介绍配当前界面的脱敏演示截图，使用说明优先给出最新版本下载和按系统安装步骤，贡献指南包含开发启动、验证和 PR 指引；保持简洁，详细构建与架构说明放入 `docs/development.md`。

# 发布分支与标签

每次发布新版本，必须先将本次发布的改动（含版本号和发布说明）合入远端 `main`。检出 `main` 上选定的发布提交，执行 `git fetch origin main`，再运行 `git merge-base --is-ancestor HEAD FETCH_HEAD`。只有检查成功，才在该提交上创建并推送 `v<版本号>` 标签，触发发布。

# 发布环境与更新清单

Metra 的 GitHub `release` 环境只允许 `v*` 标签。首次上线和发布流程变更都随包含相应工作流的正式版本标签生效。从 `main` 直接运行会被该环境拒绝。`v0.6.9` 发布失败，其标签保留用于追溯。

GitHub Release 公开后，`update-feed.yml` 校验最新稳定版 `latest.json` 的版本和 SHA-256，再将原文件提交到 `eyotang/app-update` 仓库 `main` 分支的 `metra/latest.json`。只修改 Metra 目录。若其他应用抢先推送，拉取最新 `main` 后重试，内容相同则跳过提交。

`app-update` 仓库每次收到 `main` 推送后，统一校验和发布所有应用目录到同名 Cloudflare Worker。发布完成前，确认公网 [Metra 清单](https://app-update.bensetang.workers.dev/metra/latest.json) 版本与本次标签一致，文件与 GitHub Release 的 `latest.json` 逐字节相同。兼容地址 `/` 和 `/latest.json` 也应直接返回同一文件。

若安装包尚未公开，修复后重跑原标签发布任务的失败步骤。若清单尚未提交，使用已发布的 Metra 标签（自 `v0.6.10` 起）补发，例如 `gh workflow run update-feed.yml --repo eyotang/Metra --ref v0.6.10`。若清单已提交但部署失败，重跑 `app-update` 仓库的部署任务。详见[发布与更新说明](docs/development.md#release-tags-and-update-feeds)。

# 发布描述

创建或编辑发布说明（`docs/releases/<tag>.md` 和 GitHub Release 正文）时，始终先写完整英语部分，再写中文部分。每次发布都保留 macOS 的 `xattr` 说明及以下命令，说明在将应用移入 Applications 后、首次启动前执行，用于移除隔离标记：

```sh
sudo xattr -dr com.apple.quarantine /Applications/Metra.app
```

发布前检查两种语言的顺序及 `xattr` 命令均存在；编辑已有草稿时同步更新 GitHub Release 正文。

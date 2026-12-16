# Metra

[English](README.md) · [简体中文](README.zh-CN.md) · **日本語** · [한국어](README.ko.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Русский](README.ru.md)

## ソフトウェア紹介

**AI コーディングの使用量を、ひと目で。**

Cursor、Codex、Claude Code、Antigravity CLI（`agy`）の利用枠・トークン数・費用をデスクトップの片隅に。**macOS・Windows・Linux** に対応。

- **作業を止めずに確認。** バブルを自由に移動し、画面端に収納。ステータスバー表示も選べます。
- **複数のツールをまとめて確認。** 残りの利用枠、リセット時刻、使用状況を一覧できます。
- **自分好みに。** 表示順、ラベル、色、更新間隔を調整。7言語と自動検出に対応。

デスクトップ UI は GPUI と GPUI Kit を使用し、WebView ランタイムは不要です。

| 使用量の詳細 | 表示設定 |
| :---: | :---: |
| <img src="docs/assets/readme/usage-demo.png" alt="使用量の詳細" width="320"> | <img src="docs/assets/readme/settings-demo.png" alt="表示設定" width="320"> |

現在の画面を模擬データで表示しています。実際のアカウント情報は含みません。取得できる情報はサービスとログイン方法により異なります。

## 使い方

**[最新版をダウンロード](https://github.com/eyotang/Metra/releases/latest)**

| OS | ファイル | インストール |
| --- | --- | --- |
| macOS | `*-macos-universal.dmg` | DMG を開き、Metra を Applications にドラッグ。 |
| Windows x64 | `*-windows-x64-setup.exe` | インストーラーを実行するか、ポータブル EXE を使用してください。 |
| Linux x64 | `*-linux-x64.deb` | `sudo apt install ./Metra-*-linux-x64.deb` でインストール。 |

macOS：Applications に移動後、初回起動前に以下を実行し、隔離属性を削除します。

```sh
sudo xattr -dr com.apple.quarantine /Applications/Metra.app
```

アドホック署名版から Developer ID 署名版に更新すると、キーチェーンが再びアクセス許可を求める場合があります。Metra に対して「常に許可」を選ぶと、同じ開発チームが署名した以降のバージョンでも、その項目への許可を引き継げます。

Metra は起動時にインストール済みのツールを検索します。「設定」でツール名の横にある「ログイン」を選び、画面の案内に従ってログインすると、Metra が自動で再確認します。新しいツールをインストールしたら「ツールを再検索」を選んでください。

使用量パネルにはログイン中のすべてのツールが表示されます。各ツールは初回のみ追加され、ログアウトやアンインストールの後も表示順・ラベル・色は保存されます。

「設定」→「サービス表示」で、バブルとステータスバーに表示するサービスにチェックを入れます。チェックを外しても、Metra はそのサービスを自動検出し、使用量パネルに表示します。再起動後も選択は保持されます。

バブルをクリックすると使用量を確認できます。Cursor の正確な使用量を確認するには、設定で **Cursor 個人互換モード** を有効にし、ローカル認証情報の読み取りに同意してください。

バブルはドラッグで移動でき、Windows では別のモニターにも移せます。初期設定では、バブルを離すとそのモニターの端まで滑って収納されます。**自動吸着**をオフにすると、再起動後もオフのままです。

設定で言語、更新間隔、自動起動を変更できます。パネルを閉じても動作は継続します。終了は設定またはトレイメニューから。

Metra は起動時と、その後は実行中に 1 日 1 回、更新を確認します。まず Cloudflare の `/metra/latest.json` から Metra の更新情報を取得し、失敗した場合は GitHub Releases から同じファイルを取得します。両方に失敗すると、5 分、10 分、20 分と間隔を延ばして再試行します。サーバーがそれより長い待機時間を指定した場合は、その時間に従います。3 回とも失敗した場合、次の自動確認は 24 時間後です。

バックグラウンドでの確認では、バブル上の点、トレイメニュー、バナーで新しいバージョンをお知らせするだけです。使用量パネルで **更新を確認** を選ぶと、新しいバージョンが見つかり次第ダウンロードが始まり、その場に進捗と速度が表示されます。すでに最新版の場合は、パネル下部にメッセージが 6 秒間表示されます。

署名の検証後、Windows x64 のインストール版では **今すぐ再起動** を選ぶと更新が適用されます。macOS と Linux x64 では **パッケージを開く** で「ダウンロード」フォルダの DMG または DEB を開き、手動でインストールします。Windows x64 のポータブル版では **フォルダーに表示** で同じフォルダ内の新しい EXE を確認できます。**キャンセル** を選ぶと更新を破棄できます。対応する署名付きパッケージがない場合は、GitHub のリリースページが開きます。

[Linux 設定](docs/linux.md) · [Omarchy ウィジェット](integrations/omarchy/README.md)

## 開発・貢献ガイド

**Node.js 24+**、**安定版 Rust** と下記の開発ツールを用意します。リポジトリを Fork してクローンし、ルートで実行：

| OS | 開発ツール |
| --- | --- |
| macOS | Xcode コマンドラインツール |
| Windows | Visual Studio C++ ビルドツール、Windows SDK |
| Linux | Clang, CMake, pkg-config, Fontconfig, XKB, Wayland, Vulkan; X11/XWayland |

```sh
npm ci
npm run dev
```

PR の提出前に確認：

```sh
npm run check
npm test
npm run test:ui
```

UI は `desktop-gpui/src/`、収集処理は `src/providers/`、更新処理は `src/service.rs` から。`METRA_CONFIG_DIR` でテスト設定を分離できます。

Metra は `agy usage --json` で Antigravity の利用枠を取得します。特定の `agy` 実行ファイルを使うには、`METRA_AGY_PATH` にフルパスを設定してください。

PR は1つの課題に絞り、理由・変更内容・検証方法を記載してください。UI 変更にはスクリーンショットを添付し、関連する翻訳と README は7言語を同期してください。

macOS では、取り込んだ Cursor のログイントークンを Metra 専用のシステムキーチェーン項目とメモリに保存します。ローカルトークンの変更や認証失効時に再取得し、Cursor のログアウトや互換モードの無効化時に削除します。Cursor の復号鍵はコピーせず、認証情報を設定ファイルやログに記録しません。

Cursor の使用量取得は CLI のログインを優先し、利用不可または認証失敗時にはデスクトップアプリに切り替えます。Windows では、現在の Windows アカウントでデスクトップ版のトークンを復号します。復号に失敗するとエラーを表示し、前回取得できた使用量を保持します。

macOS へのローカルインストールは、初回のみ `npm run setup:local-signing` を実行し、その後 `npm run build` と `npm run install:local` を実行します。更新時も同じ署名 ID を使い、キーチェーンの許可を Metra に紐付けます。

[ビルド・パッケージ・コレクターの詳細](docs/development.md) · [Issues](https://github.com/eyotang/Metra/issues) · [Pull requests](https://github.com/eyotang/Metra/pulls)

[MIT ライセンス。](LICENSE)

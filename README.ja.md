<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme-banner-dark.png">
  <img src="docs/assets/readme-banner-light.png" alt="ShinkiEMU — クロスプラットフォーム対応のビジュアルノベルライブラリ＆ネイティブコア">
</picture>

# ShinkiEMU

**名作ビジュアルノベルを、いまの PC とスマートフォンでネイティブに。**

[![Release](https://img.shields.io/github/v/release/Project-Shinkirou/ShinkiEMU?include_prereleases&sort=date&label=release&color=0284c7)](https://github.com/Project-Shinkirou/ShinkiEMU/releases)
[![License](https://img.shields.io/badge/license-GPL--3.0--only-0f244d)](LICENSE-GPL-3.0)
[![Discussions](https://img.shields.io/github/discussions/Project-Shinkirou/ShinkiEMU?color=d97706)](https://github.com/Project-Shinkirou/ShinkiEMU/discussions)

[English](README.md) · [简体中文](README.zh-CN.md) · 日本語

[ポータル](https://project-shinkirou.github.io/ja/shinkiemu/) · [ダウンロード](https://project-shinkirou.github.io/ja/shinkiemu/#download) · [互換性](https://project-shinkirou.github.io/ja/shinkiemu/compatibility/) · [コア](https://project-shinkirou.github.io/ja/shinkiemu/cores/) · [パッチ](https://project-shinkirou.github.io/ja/shinkiemu/patches/) · [ドキュメント](docs/ja/index.md) · [Discussions](https://github.com/Project-Shinkirou/ShinkiEMU/discussions)

</div>

---

ShinkiEMU は、PC とモバイル向けのビジュアルノベルライブラリ管理＆モジュール式ネイティブ実行ホストです。ロケール変更ツール不要でローカル作品を整理し、ネイティブコアのオンデマンド導入、NextMoe / VNDB メタデータ取得、購入済み PC 作品のダウンロード、純粋 WGSL 高画質アップスケールや AI リアルタイム翻訳、安全なコミュニティパッチ適用をひとつにまとめています。

> [!IMPORTANT]
> **無料・オープンソース · ベータ版**
> - **ShinkiEMU は完全無料のオープンソースソフトウェアです。**[公式ポータル](https://project-shinkirou.github.io/ja/shinkiemu/#download)または [GitHub Releases](https://github.com/Project-Shinkirou/ShinkiEMU/releases) からのみ入手してください。有料で購入された場合は返金を求め、転売者を通報してください。
> - エンジンを認識できても、作品を最後までプレイできるとは限りません。作品と環境ごとの実測結果は[互換性一覧](https://project-shinkirou.github.io/ja/shinkiemu/compatibility/)をご覧ください。

## 主な特徴

- **モジュール式ネイティブコア** — 各コアは元のエンジンの VM・描画・音声・メニュー・セーブ仕様を保ち、Shift-JIS/CP932 をネイティブ処理します。デスクトップ版と Android では検証済みコアパッケージをオンデマンド導入でき、iOS と OpenHarmony は 0 コア基本パッケージに `shinki-pack` または GitHub Actions でコアを組み込めます。
- **統一ライブラリとメタデータ** — **84 のビジュアルノベルエンジン系統**を自動検出し、デスクトップの光学ディスク直接読み込み、5 軸絞り込み検索、NextMoe / VNDB 作品情報と Bangumi 手動進捗同期、日本語・英語・簡体字中国語の 3 言語 UI、ライト／ダークテーマ、デスクトップコントローラー操作に対応しています。
- **ストア連携ダウンロード** — Manager 内で **Steam** や **DLsite** にサインインし、所有済みの PC 版作品を直接ライブラリへダウンロード可能。Steam は差分更新と整合性検証に対応し、認証情報は OS の安全な資格情報ストアのみに保存されます。*（DMM GAMES/FANZA は現在サインインのみ対応）*
- **純粋 WGSL フィルター＆AI リアルタイム翻訳** — 全プラットフォーム共通の Anime4K v4.0.1、AMD FSR 1.0、xBRZ、Deband、SharpBilinear、Lanczos3、Real-ESRGAN AnimeVideo v3（変換済み重み対応）を内蔵し、デスクトップでは Magpie v4 HLSL も利用可能。さらに OpenAI / Anthropic / Gemini / DeepSeek / Ollama / LM Studio など 11 種のプリセットによるリアルタイム LLM 翻訳を搭載しています。
- **サンドボックス化 Luau パッチ** — [パッチライブラリ](https://project-shinkirou.github.io/ja/shinkiemu/patches/)のレビュー済みレシピやローカルの `.luau`/ZIP を安全に適用。標準では別フォルダへ出力し元データを保護し、上書きモードでもハッシュ検証付きバックアップからワンクリックで復元できます。

## スクリーンショット

<table>
  <tr>
    <td width="50%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/assets/shots/dark/library-ja.webp">
        <img src="docs/assets/shots/light/library-ja.webp" alt="ShinkiEMU Manager ライブラリ画面">
      </picture>
    </td>
    <td width="50%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/assets/shots/dark/cores-ja.webp">
        <img src="docs/assets/shots/light/cores-ja.webp" alt="ShinkiEMU Manager コア管理画面">
      </picture>
    </td>
  </tr>
  <tr>
    <td align="center"><sub>ゲームライブラリと起動</sub></td>
    <td align="center"><sub>コア管理カタログ</sub></td>
  </tr>
</table>

パッチ画面や設定画面を含むその他のスクリーンショットは [ShinkiEMU 公式ポータル](https://project-shinkirou.github.io/ja/shinkiemu/)でご覧いただけます。

## 3 ステップで始める

1. **ダウンロード** — [ポータル](https://project-shinkirou.github.io/ja/shinkiemu/#download)または [GitHub Releases](https://github.com/Project-Shinkirou/ShinkiEMU/releases) からプラットフォーム向け Manager を入手します（Windows ZIP、Linux AppImage、macOS Universal DMG、Android 汎用 APK、iOS/OHOS 基本パッケージ）。
2. **ゲームを追加** — Manager を起動し、ライブラリ上部からフォルダを追加するか、**ダウンロード**画面から購入済み PC 作品を取得します。Linux では[実行時ライブラリ](docs/ja/troubleshooting.md#linux-デスクトップランタイムと-appimage)を先に導入してください。
3. **コアを入れて起動** — デスクトップと Android では**コア**画面から対応コアを導入し（iOS / OpenHarmony は[モバイルガイド](docs/ja/mobile-guide.md)参照）、ライブラリで作品を選んで起動します。

詳しくは[クイックスタート](docs/ja/quick-start.md)、[ユーザーガイド](docs/ja/user-guide.md)、[モバイル導入・コア組み込みガイド](docs/ja/mobile-guide.md)をご覧ください。

## 対応プラットフォームとコア

ShinkiEMU は **Windows x64**、**Linux x64**、**macOS（Apple Silicon / Intel）**、**Android 9+**、**iOS 16+**、**OpenHarmony**に対応し、**84 のビジュアルノベルエンジン系統**を自動検出し、**18 のネイティブコアパッケージ**（15 の専用エンジン系統＋`CrySirror` 内の 33 論理コア）を提供しています。最新のビルド対象とポリシーは [`build/cores.toml`](build/cores.toml) を参照してください。

**[Web 版 Manager を開く](https://project-shinkirou.github.io/shinkiemu/manager/stable/)** · デスクトップ版の Chrome または Edge で公式カタログから Web 用コアをインストールしてください。 [Web](Platforms/Web/README.md) · [CoreKit v4](docs/zh-cn/corekit-v4.md)

<details>
<summary><strong>ネイティブコアの対応環境</strong></summary>

| エンジン系統 | コア | Windows | Linux | macOS | Android | iOS | OpenHarmony |
|---|---|---|---|---|---|---|---|
| FVP | [`rfvp`](docs/ja/cores/rfvp.md) | ✓ | ✓ | ✓ | 動的導入 | Framework | — |
| SiglusEngine | [`siglus_rs`](docs/ja/cores/siglus-rs.md) | ✓ | ✓ | ✓ | 動的導入 | Framework | — |
| Artemis | [`art3m1s-core`](docs/ja/cores/art3m1s-core.md) | ✓ | ✓ | ✓ | 動的導入 | — | — |
| Musica | [`shinki.emu.musica`](docs/ja/cores/shinki-emu-musica.md) | ✓ | ✓ | ✓ | 動的導入 | Framework | HAP |
| Musica | [`ReMinori`](docs/ja/cores/reminori.md) | ✓ | ✓ | ✓ | — | Framework | — |
| CMVS | [`shinki.emu.cmvs`](docs/ja/cores/shinki-emu-cmvs.md) | ✓ | ✓ | ✓ | 動的導入 | Framework | HAP（ARM64） |
| CMVS / CVNS | [`cmvs-rs`](docs/ja/cores/cmvs-rs.md) | ✓ | ✓ | ✓ | — | — | — |
| KiriKiri | [`kirikiroid2-web`](docs/ja/cores/kirikiroid2-web.md) | ✓ | ✓ | ✓ | 動的導入 | — | — |
| KiriKiri | [`krkr2`](docs/ja/cores/krkr2.md) | — | — | — | 動的導入 | Framework | — |
| MAGES. | [`impacto`](docs/ja/cores/impacto.md) | ✓ | ✓ | ✓ | 動的導入 | — | — |
| Ren'Py | [`renpy`](docs/ja/cores/renpy.md) | ✓ | ✓ | ✓ | 動的導入 | — | — |
| SoftPAL | [`sena-rs`](docs/ja/cores/sena-rs.md) | ✓ | ✓ | ✓ | — | Framework | — |
| BGI / Ethornell | [`ethornell-rs`](docs/ja/cores/ethornell-rs.md) | ✓ | ✓ | ✓ | 動的導入 | Framework | — |
| ADV32 | [`shinki.emu.adv32`](docs/ja/cores/shinki-emu-adv32.md) | ✓ | ✓ | ✓ | 動的導入（ARM64） | — | HAP（ARM64） |
| Lucifen | [`shinki.emu.lucifen`](docs/ja/cores/shinki-emu-lucifen.md) | ✓ | ✓ | ✓ | 動的導入 | — | HAP（ARM64） |
| FlyingShine DSF | [`shinki.emu.flyingshine-dsf`](docs/ja/cores/flyingshine-dsf.md) | ✓ | — | — | — | — | — |
| 複数エンジン（33） | [`CrySirror`](docs/ja/cores/crysirror.md) | ✓ | ✓ | ✓ | 動的導入 | — | — |
| Leaf | [`whitealbum2-Android`](docs/ja/cores/whitealbum2-android.md) | ✓ | ✓ | ✓ | ✓（実験的） | — | — |

- **✓** は独立ビルド対象、**動的導入**は Android Manager の `android_dynamic` ポリシーで検証・導入される独立 ZIP、**Framework** と **HAP** は `shinki-pack` または `assemble-mobile.yml` で 0 コアの iOS `.ipa` / OpenHarmony `.hap` 基本パッケージに組み込めるコアです。

</details>

<details>
<summary><strong>全 18 コアの対応形式とセーブ仕様を見る</strong></summary>

| コア | エンジン系統 | 主な対応形式と範囲 |
|---|---|---|
| [`rfvp`](docs/ja/cores/rfvp.md) | FVP | HCB バイトコード |
| [`siglus_rs`](docs/ja/cores/siglus-rs.md) | SiglusEngine | `Scene.pck` / Steam シーンパッケージと `Select.ini` |
| [`sena-rs`](docs/ja/cores/sena-rs.md) | SoftPAL | `SCRIPT.SRC` バイトコードと `.DAT` テーブル（オリジナル版・Steam 版 Koikake） |
| [`ethornell-rs`](docs/ja/cores/ethornell-rs.md) | BGI / Ethornell | BCS シナリオ、BP システムプログラム、DSC 圧縮アーカイブ |
| [`ReMinori`](docs/ja/cores/reminori.md) | Musica | PAZ アーカイブ（eden* を基準に実装） |
| [`shinki.emu.musica`](docs/ja/cores/shinki-emu-musica.md) | Musica | PAZ アーカイブと SC スクリプト。元形式および汎用セーブ対応 |
| [`art3m1s-core`](docs/ja/cores/art3m1s-core.md) | Artemis | `system.ini`、PFS（PF6/PF8）アーカイブ、`.pfs.NNN` パッチボリューム |
| [`renpy`](docs/ja/cores/renpy.md) | Ren'Py | 公式の Ren'Py 8.5.3 ランタイムを実行 |
| [`shinki.emu.cmvs`](docs/ja/cores/shinki-emu-cmvs.md) | CMVS | CPZ5 アーカイブと PS2A スクリプト |
| [`cmvs-rs`](docs/ja/cores/cmvs-rs.md) | CMVS / CVNS | [上流に登録された作品](https://github.com/Shizuku-in/cmvs-rs/blob/7887d98425ad15e22f993111d293fbc7a41ab54c/crates/cmvs-profile-research/profiles/games.txt)のみ。独自 CMVS コアと共存 |
| [`kirikiroid2-web`](docs/ja/cores/kirikiroid2-web.md) | KiriKiri | XP3 アーカイブと KAG/TJS スクリプト |
| [`krkr2`](docs/ja/cores/krkr2.md) | KiriKiri | 独立したネイティブ C++ コア、XP3 アーカイブと KAG/TJS スクリプト（Android / iOS） |
| [`impacto`](docs/ja/cores/impacto.md) | MAGES. | MAGES. SC3 スクリプト、MPK/CPK と作品ごとのプロファイル設定 |
| [`shinki.emu.adv32`](docs/ja/cores/shinki-emu-adv32.md) | ADV32 | 独自のネイティブ CIRCUS ADV32 エンジン実装（`AdvData/MES/start.mes`） |
| [`shinki.emu.lucifen`](docs/ja/cores/shinki-emu-lucifen.md) | Lucifen | 独自のネイティブ Lucifen 実装（`SCRIPT.LPK` / `LPK1` / `gameinit.sob`） |
| [`shinki.emu.flyingshine-dsf`](docs/ja/cores/flyingshine-dsf.md) | FlyingShine DSF | PackOnly/PackPlus `.pd` コンテナ、`.dsf` テキストスクリプト、原版 `player000`/`player001`–`player101` セーブ |
| [`CrySirror`](docs/ja/cores/crysirror.md) | 複数エンジン（33） | 単一ライブラリ多エンジンコア（QLIE、AVG32、RealLive、CatSystem2、NScripter 等 33 論理コア） |
| [`whitealbum2-Android`](docs/ja/cores/whitealbum2-android.md) | Leaf | 実験的 Leaf ネイティブコア（`KCAP` / `LAC` アーカイブと `BNR`/`TXT` シナリオ） |

外部コアはアップストリームのセーブ場所・形式を維持します。ShinkiEMU 自身がゲームフォルダ内に生成するファイルはすべて `<game>/.shinki/` 以下に格納されます。セーブのバックアップや移行を行う前にゲームを終了してください。

</details>

## エコシステムとアーキテクチャ

ShinkiEMU は **Manager・ツール群** と **各エンジンコア** を分離し、安定した C ABI v3 契約を通じて各コアが独立して開発・リリースできる構成になっています：

```mermaid
flowchart LR
  Manager["ShinkiEMU<br/>Manager · Headless · Patch · Pack"]
  Metadata["shinki-metadata<br/>互換性 · コアカタログ · パッチ"]
  CoreKit["ShinkiEMU-CoreKit<br/>C ABI v3 · Rust SDK · Core CI"]
  Cores["独立コアリポジトリ<br/>shinki-emu-* とアダプターフォーク"]
  Roukaku["RoukakuEngine<br/>共有ランタイム・メディア基盤"]

  Manager <-->|"動的ロード (C ABI v3)"| Cores
  Metadata -.->|"スナップショット同期"| Manager
  Manager --> CoreKit
  Cores --> CoreKit
  Manager --> Roukaku
  Cores --> Roukaku
```

- **UI、ストア連携、フィルター、リアルタイム翻訳、エンジン検出、パッチ、パッケージングの改善** → **このリポジトリ**（`ShinkiEMU`）へ PR を送ってください（[アーキテクチャ案内](docs/ja/architecture.md)）。
- **互換性レポートや Luau パッチの投稿** → [`shinki-metadata`](https://github.com/Project-Shinkirou/shinki-metadata) へ提出してください。
- **新規コアの開発やエンジン固有の不具合修正** → [`ShinkiEMU-CoreKit`](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit) または [`Project-Shinkirou`](https://github.com/Project-Shinkirou) 配下の対象コアリポジトリから着手してください（[コア開発ガイド](docs/ja/core-development.md)）。

## コミュニティと参加方法

リポジトリのスキルに対応した AI 開発ツールで ShinkiEMU のソースフォルダーを開き、希望を普段の言葉で伝えてください。要望や不具合の報告にビルドは不要です。

> Android で『Summer Pockets』を遊びたい。対応状況を調べて、既に要望があれば協力できることを教えて。

コードを書かなくても ShinkiEMU に貢献できる方法が数多くあります（詳しくは[プレイヤー向けコミュニティ参加ガイド](docs/ja/community-guide.md)）：

- **互換性レポートの投稿** — 動作確認した作品を Manager 内の「互換性を報告」または[互換性レポートフォーム](https://github.com/Project-Shinkirou/shinki-metadata/issues/new?template=compatibility.yml)から共有してください。
- **ディスカッションへの参加** — 質問、フィルター設定や翻訳プロンプト共有、機能アイデアは [GitHub Discussions](https://github.com/Project-Shinkirou/ShinkiEMU/discussions) へどうぞ。
- **翻訳・ドキュメント改善** — 日本語・英語・簡体字中国語のドキュメントや UI 翻訳（`.po`）の改善をブラウザー上だけでも行えます。
- **Luau パッチの投稿** — [Luau パッチ作成ガイド](docs/ja/patch-authoring.md)を参照し、[パッチ投稿フォーム](https://github.com/Project-Shinkirou/shinki-metadata/issues/new?template=patch.yml)から提出できます。
- **開発・コア移植** — [CONTRIBUTING.md](CONTRIBUTING.md)、[アーキテクチャ案内](docs/ja/architecture.md)、[コア開発ガイド](docs/ja/core-development.md)、および [`.agents/skills/`](.agents/skills/) をご覧ください。

> [!NOTE]
> **プロジェクトの支援について：** Project-Shinkirou では**金銭的な寄付を受け付けていません**。GitHub の Star、正確な互換性レポートの提供、Discussions での助け合い、パッチや翻訳・PR の投稿が最大の支援になります。

### 問題の報告

- まず [FAQ](https://project-shinkirou.github.io/ja/shinkiemu/faq/) と[トラブルシューティング](docs/ja/troubleshooting.md)をご確認ください。
- [バグ報告](https://github.com/Project-Shinkirou/ShinkiEMU/issues/new?template=bug.yml) · [互換性レポート](https://github.com/Project-Shinkirou/shinki-metadata/issues/new?template=compatibility.yml) · [Luau パッチ投稿](https://github.com/Project-Shinkirou/shinki-metadata/issues/new?template=patch.yml) · [ゲーム・エンジン・機能の要望](https://github.com/Project-Shinkirou/ShinkiEMU/issues/new?template=feature_request.yml)
- **セキュリティ脆弱性：** 公開 Issue ではなく [GitHub Security Advisories](https://github.com/Project-Shinkirou/ShinkiEMU/security/advisories/new) から非公開でご報告ください（[SECURITY.md](SECURITY.md)）。

## ドキュメント

| トピック | 日本語 | English | 简体中文 |
|---|---|---|---|
| 概要 | [概要](docs/ja/index.md) | [index](docs/en/index.md) | [概览](docs/zh-cn/index.md) |
| クイックスタート | [クイックスタート](docs/ja/quick-start.md) | [quick-start](docs/en/quick-start.md) | [快速上手](docs/zh-cn/quick-start.md) |
| ユーザーガイド | [ユーザーガイド](docs/ja/user-guide.md) | [user-guide](docs/en/user-guide.md) | [用户指南](docs/zh-cn/user-guide.md) |
| モバイルガイド | [モバイルガイド](docs/ja/mobile-guide.md) | [mobile-guide](docs/en/mobile-guide.md) | [移动端指南](docs/zh-cn/mobile-guide.md) |
| トラブルシューティング | [トラブルシューティング](docs/ja/troubleshooting.md) | [troubleshooting](docs/en/troubleshooting.md) | [故障排查](docs/zh-cn/troubleshooting.md) |
| プレイヤー参加ガイド | [コミュニティ参加ガイド](docs/ja/community-guide.md) | [community-guide](docs/en/community-guide.md) | [玩家社区指南](docs/zh-cn/community-guide.md) |
| コントリビュート | [コントリビュート](docs/ja/contributing.md) | [contributing](docs/en/contributing.md) | [贡献指南](docs/zh-cn/contributing.md) |
| メタデータとパッチ | [メタデータとパッチ](docs/ja/metadata.md) | [metadata](docs/en/metadata.md) | [元数据与补丁](docs/zh-cn/metadata.md) |
| アーキテクチャ案内 | [アーキテクチャ案内](docs/ja/architecture.md) | [architecture](docs/en/architecture.md) | [系统架构导览](docs/zh-cn/architecture.md) |
| ソースからのビルド | [ソースからのビルド](docs/ja/build-and-release.md) | [build-and-release](docs/en/build-and-release.md) | [从源码构建](docs/zh-cn/build-and-release.md) |
| コア開発・移植 | [コア開発・移植ガイド](docs/ja/core-development.md) | [core-development](docs/en/core-development.md) | [核心开发指南](docs/zh-cn/core-development.md) |
| コア ABI と SDK | [コア ABI と SDK](docs/ja/core-abi.md) | [core-abi](docs/en/core-abi.md) | [核心 ABI 与 SDK](docs/zh-cn/core-abi.md) |
| Luau パッチ作成 | [Luau パッチ作成](docs/ja/patch-authoring.md) | [patch-authoring](docs/en/patch-authoring.md) | [Luau 补丁指南](docs/zh-cn/patch-authoring.md) |
| ヘッドレス実行 | [ヘッドレス実行](docs/ja/headless.md) | [headless](docs/en/headless.md) | [无窗口运行](docs/zh-cn/headless.md) |
| CLI・環境変数 | [CLI リファレンス](docs/ja/cli-reference.md) | [cli-reference](docs/en/cli-reference.md) | [CLI 参考](docs/zh-cn/cli-reference.md) |
| リリース手順書 | [リリース手順書](docs/ja/release-runbook.md) | [release-runbook](docs/en/release-runbook.md) | [发布维护手册](docs/zh-cn/release-runbook.md) |

## 謝辞

外部コアは、以下のオープンソースエンジン実装を利用しています。作者とコントリビューターの皆様に感謝します。`shinki.emu.musica`、`shinki.emu.cmvs`、`shinki.emu.adv32`、`shinki.emu.lucifen` は ShinkiEMU の独自実装です。

| コア | エンジン系統 | アップストリーム | 作者・組織 | ライセンス |
|---|---|---|---|---|
| `rfvp` | FVP | [xmoezzz/rfvp](https://github.com/xmoezzz/rfvp) | xmoe（[@xmoezzz](https://github.com/xmoezzz)） | [MPL-2.0](https://github.com/xmoezzz/rfvp/blob/99435f22e94eaec27c0c1b9f22cc2a6b1910d7d1/LICENSE) |
| `siglus_rs` | SiglusEngine | [xmoezzz/siglus_rs](https://github.com/xmoezzz/siglus_rs) | xmoe（[@xmoezzz](https://github.com/xmoezzz)） | [MPL-2.0](https://github.com/xmoezzz/siglus_rs/blob/5f358ef1360b0439e92aed2b749e8f25d8721954/LICENSE-MPL-2.0) |
| `sena-rs` | SoftPAL | [xmoezzz/sena-rs](https://github.com/xmoezzz/sena-rs) | xmoe（[@xmoezzz](https://github.com/xmoezzz)） | [MPL-2.0](https://github.com/xmoezzz/sena-rs/blob/5ea58b0a02bd591b0267c8b48b6969147c76ccd3/LICENSE-MPL-2.0) |
| `ethornell-rs` | BGI / Ethornell | [xmoezzz/ethornell-rs](https://github.com/xmoezzz/ethornell-rs) | xmoe（[@xmoezzz](https://github.com/xmoezzz)） | [MPL-2.0](https://github.com/xmoezzz/ethornell-rs/blob/b1d5f3a0038fdcb272d1b307db9c63a4a76fadfa/LICENSE-MPL-2.0) |
| `CrySirror` | 複数エンジン（33） | [xmoezzz/CrySirror](https://github.com/xmoezzz/CrySirror) | xmoe（[@xmoezzz](https://github.com/xmoezzz)） | [MPL-2.0](https://github.com/xmoezzz/CrySirror/blob/f15fe4f1d84a921350b6ede15b718c940c54f922/LICENSE) |
| `ReMinori` | Musica | [luoyily/ReMinori](https://github.com/luoyily/ReMinori) | [@luoyily](https://github.com/luoyily) | [AGPL-3.0-only](https://github.com/luoyily/ReMinori/blob/79b00990324404bfbd496e7fa76c690cf040f744/LICENSE) |
| `art3m1s-core` | Artemis | [Alphaly2K/art3m1s-core](https://github.com/Alphaly2K/art3m1s-core) | Alphaly（[@Alphaly2K](https://github.com/Alphaly2K)） | [MPL-2.0](https://github.com/Alphaly2K/art3m1s-core/blob/13bbc8bf2bc36556f9037a65a4fcc3a8c239d07a/LICENSE)、`crates/pf8` は [MIT](https://github.com/Alphaly2K/art3m1s-core/blob/13bbc8bf2bc36556f9037a65a4fcc3a8c239d07a/crates/pf8/LICENSE) |
| `renpy` | Ren'Py | [renpy/renpy](https://github.com/renpy/renpy) | The Ren'Py Visual Novel Engine Project（[@renpy](https://github.com/renpy)）、ソースの著作権者 Tom Rothamel | [MIT（一部 LGPL-2.1+）](https://github.com/renpy/renpy/blob/39895c1e017f0b36ffea2447d97eccd69d76ee1c/sphinx/source/license.rst) |
| `cmvs-rs` | CMVS / CVNS | [Shizuku-in/cmvs-rs](https://github.com/Shizuku-in/cmvs-rs) | [@Shizuku-in](https://github.com/Shizuku-in) とコントリビューター | [MIT](https://github.com/Shizuku-in/cmvs-rs/blob/7887d98425ad15e22f993111d293fbc7a41ab54c/LICENSE-MIT) OR [Apache-2.0](https://github.com/Shizuku-in/cmvs-rs/blob/7887d98425ad15e22f993111d293fbc7a41ab54c/LICENSE-APACHE)、上流の第三者通知を保持 |
| `kirikiroid2-web` | KiriKiri | [fenghengzhi/kirikiroid2-web](https://github.com/fenghengzhi/kirikiroid2-web)（[2468785842/krkr2](https://github.com/2468785842/krkr2) のフォーク） | [@fenghengzhi](https://github.com/fenghengzhi)、KiriKiri2 の著作権者 W.Dee and contributors | [KiriKiri2 ライセンスと同梱コンポーネントのライセンス](https://github.com/fenghengzhi/kirikiroid2-web/blob/2028cbccaa91498bd36f270d349ae711d0e8fed3/LICENSE) |
| `krkr2` | KiriKiri | [2468785842/krkr2](https://github.com/2468785842/krkr2) | KiriKiri 著作権者 W.Dee and contributors、KrKr2 contributors | [KiriKiri と同梱コンポーネントのライセンス](https://github.com/2468785842/krkr2/blob/dca7264572a63e753c1b07ca7053513d1751ce70/LICENSE) |
| `impacto` | MAGES. | [CommitteeOfZero/impacto](https://github.com/CommitteeOfZero/impacto) | Committee of Zero and contributors（[@CommitteeOfZero](https://github.com/CommitteeOfZero)）、Tyranor-Next-MAGES パッチ含む | `GPL-2.0-only`（上流 [LICENSE](https://github.com/CommitteeOfZero/impacto/blob/a4288b61cea6ecdd2ecd83d5124c9a25659167fc/LICENSE) + `Tyranor-Next-MAGES-GPL-2.0.txt`） |
| `whitealbum2-Android` | Leaf | [dorakyuraduang/whitealbum2-Android](https://github.com/dorakyuraduang/whitealbum2-Android) | [@dorakyuraduang](https://github.com/dorakyuraduang) とコントリビューター | [WA2 Noncommercial + NO CLAUDE 1.1](https://github.com/dorakyuraduang/whitealbum2-Android/blob/5a1cd00b99ae79a6c9533912d56fa2d4b4aab587/LICENSE) |

上流の出典は [`build/cores.toml`](build/cores.toml) に、審査済みコアプロデューサーのコミットは [`build/core-producers.toml`](build/core-producers.toml) に記録されています。第三者ライセンスの詳細は [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) をご覧ください。

## ライセンスとブランド

Manager 全体には [GPL-3.0-only](LICENSE-GPL-3.0) が適用されます。ツールとサンプルは各 Cargo マニフェストに従います。既存の [MIT](LICENSE-MIT) および [Apache-2.0](LICENSE-APACHE) の許諾は引き続き有効です。外部コア・依存ライブラリ・素材には元のライセンスが適用されます（[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) · [ORIGINS.md](ORIGINS.md)）。配布時は対応ソースや再リンクに関するライセンス条件も満たす必要があります。ブランドアセットとガイドラインは [Assets/Branding/BRANDING.md](Assets/Branding/BRANDING.md) をご覧ください。

共有ランタイムライブラリは姉妹プロジェクトの [RoukakuEngine](https://github.com/Project-Shinkirou/RoukakuEngine) から提供されています。

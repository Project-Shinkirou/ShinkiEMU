<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme-banner-dark.png">
  <img src="docs/assets/readme-banner-light.png" alt="ShinkiEMU — クロスプラットフォーム対応のビジュアルノベルライブラリ＆ネイティブコア">
</picture>

# ShinkiEMU

**名作ビジュアルノベルを、いまの PC とスマートフォンでネイティブに。**

[![Release](https://img.shields.io/github/v/release/Project-Shinkirou/ShinkiEMU?include_prereleases&sort=date&label=release&color=0284c7)](https://github.com/Project-Shinkirou/ShinkiEMU/releases)
[![License](https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-0f244d)](LICENSE-MIT)
[![Discussions](https://img.shields.io/github/discussions/Project-Shinkirou/ShinkiEMU?color=d97706)](https://github.com/Project-Shinkirou/ShinkiEMU/discussions)

[English](README.md) · [简体中文](README.zh-CN.md) · 日本語

[ポータル](https://project-shinkirou.github.io/ja/shinkiemu/) · [ダウンロード](https://project-shinkirou.github.io/ja/shinkiemu/#download) · [互換性](https://project-shinkirou.github.io/ja/shinkiemu/compatibility/) · [コア](https://project-shinkirou.github.io/ja/shinkiemu/cores/) · [パッチ](https://project-shinkirou.github.io/ja/shinkiemu/patches/) · [ドキュメント](docs/ja/index.md) · [Discussions](https://github.com/Project-Shinkirou/ShinkiEMU/discussions)

</div>

---

ShinkiEMU は、PC とモバイル向けのビジュアルノベルライブラリ管理＆モジュール式ネイティブ実行ホストです。作品の整理、ネイティブコアのオンデマンド導入、Bangumi / VNDB メタデータ取得、購入済み PC 作品のダウンロード、安全なコミュニティパッチ適用をひとつにまとめています。

> [!IMPORTANT]
> **無料・オープンソース · ベータ版**
> - **ShinkiEMU は完全無料のオープンソースソフトウェアです。**[公式ポータル](https://project-shinkirou.github.io/ja/shinkiemu/#download)または [GitHub Releases](https://github.com/Project-Shinkirou/ShinkiEMU/releases) からのみ入手してください。有料で購入された場合は返金を求め、転売者を通報してください。
> - エンジンを認識できても、作品を最後までプレイできるとは限りません。作品と環境ごとの実測結果は[互換性一覧](https://project-shinkirou.github.io/ja/shinkiemu/compatibility/)をご覧ください。

## 主な特徴

- **モジュール式ネイティブコア** — 各コアは元のエンジンの VM、描画、音声、メニュー、セーブ仕様を忠実に保ちます。デスクトップ版と Android では検証済みコアパッケージをオンデマンド導入でき、iOS と OpenHarmony はアプリに署名同梱されたコアを読み込みます。
- **統一ライブラリとメタデータ** — ローカルの作品フォルダを自動検出し、Bangumi / VNDB から作品情報を取得。日本語・英語・簡体字中国語の 3 言語 UI とライト／ダークテーマに対応しています。
- **ストア連携ダウンロード** — Manager 内で **Steam** や **DLsite** にサインインし、所有済みの PC 版作品を直接ライブラリへダウンロード可能。Steam は差分更新と整合性検証に対応し、認証情報は OS の安全な資格情報ストアのみに保存されます。*（DMM GAMES/FANZA は現在サインインのみ対応）*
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

1. **ダウンロード** — [ポータル](https://project-shinkirou.github.io/ja/shinkiemu/#download)または [GitHub Releases](https://github.com/Project-Shinkirou/ShinkiEMU/releases) からお使いのプラットフォーム向け Manager を入手します。
2. **ゲームを追加** — Manager を起動し、ライブラリ上部からフォルダを追加するか、**ダウンロード**画面から購入済み PC 作品を取得します。Linux では[実行時ライブラリ](docs/ja/troubleshooting.md#linux-デスクトップランタイム)を先に導入してください。
3. **コアを入れて起動** — デスクトップと Android では**コア**画面から対応するコアを導入し、ライブラリで作品を選んで起動します。

詳しくは[クイックスタート](docs/ja/quick-start.md)と[ユーザーガイド](docs/ja/user-guide.md)をご覧ください。

## 対応プラットフォームとコア

ShinkiEMU は **Windows x64**、**Linux x64**、**macOS（Apple Silicon / Intel）**、**Android 9+**、**iOS**（テストビルド）、**OpenHarmony**（実験版）に対応し、**13 のエンジン系統・16 のネイティブコア**を扱えます。最新のビルド対象とポリシーは [`build/cores.toml`](build/cores.toml) を参照してください。

<details>
<summary><strong>現在のコア一覧（Manager 0.3.0 および現行ソース）</strong></summary>

| エンジン系統 | コア | Windows | Linux | macOS | Android | iOS |
|---|---|---|---|---|---|---|
| FVP | [`rfvp`](docs/ja/cores/rfvp.md) | ✓ | ✓ | ✓ | 動的導入 | Framework |
| SiglusEngine | [`siglus_rs`](docs/ja/cores/siglus-rs.md) | ✓ | ✓ | ✓ | 動的導入 | Framework |
| Artemis | [`art3m1s-core`](docs/ja/cores/art3m1s-core.md) | ✓ | ✓ | ✓ | 動的導入 | — |
| Musica | [`shinki.emu.musica`](docs/ja/cores/shinki-emu-musica.md) | ✓ | ✓ | ✓ | 動的導入 | Framework |
| Musica | [`ReMinori`](docs/ja/cores/reminori.md) | ✓ | ✓ | ✓ | — | Framework |
| CMVS | [`shinki.emu.cmvs`](docs/ja/cores/shinki-emu-cmvs.md) | ✓ | ✓ | ✓ | 動的導入 | Framework |
| CMVS / CVNS | [`cmvs-rs`](docs/ja/cores/cmvs-rs.md) | ✓ | ✓ | ✓ | — | — |
| KiriKiri | [`kirikiroid2-web`](docs/ja/cores/kirikiroid2-web.md) | ✓ | ✓ | ✓ | 動的導入 | — |
| KiriKiri | [`krkr2`](docs/ja/cores/krkr2.md) | — | — | — | 動的導入 | Framework |
| MAGES. | [`impacto`](docs/ja/cores/impacto.md) | ✓ | ✓ | ✓ | 動的導入 | — |
| Ren'Py | [`renpy`](docs/ja/cores/renpy.md) | ✓ | ✓ | ✓ | 動的導入 | — |
| SoftPAL | [`sena-rs`](docs/ja/cores/sena-rs.md) | ✓ | ✓ | ✓ | — | Framework |
| BGI / Ethornell | [`ethornell-rs`](docs/ja/cores/ethornell-rs.md) | ✓ | ✓ | ✓ | 動的導入 | Framework |
| ADV32 | [`shinki.emu.adv32`](docs/ja/cores/shinki-emu-adv32.md) | ✓ | ✓ | ✓ | 動的導入（ARM64） | — |
| Lucifen | `shinki.emu.lucifen` | ✓ | ✓ | ✓ | 動的導入 | — |
| 複数エンジン | [`CrySirror`](docs/ja/core-abi.md) | ✓ | ✓ | ✓ | 動的導入 | — |
| Leaf | `whitealbum2-Android` | ✓ | ✓ | ✓ | ✓ | — |

- **✓** は独立ビルド対象、**動的導入**は Android Manager の `android_dynamic` ポリシーで検証・導入される独立 ZIP、**Framework** は iOS Manager に個別署名で同梱される Framework です。OpenHarmony は Musica を含む実験ビルドを提供しています。

</details>

<details>
<summary><strong>コア別の対応形式とセーブ仕様を見る</strong></summary>

| コア | エンジン系統 | 主な対応形式と範囲 |
|---|---|---|
| [`rfvp`](docs/ja/cores/rfvp.md) | FVP | HCB バイトコード |
| [`siglus_rs`](docs/ja/cores/siglus-rs.md) | SiglusEngine | `Scene.pck` シーンパッケージ |
| [`sena-rs`](docs/ja/cores/sena-rs.md) | SoftPAL | `SCRIPT.SRC` バイトコードと `.DAT` テーブル（オリジナル版・Steam 版 Koikake） |
| [`ethornell-rs`](docs/ja/cores/ethornell-rs.md) | BGI / Ethornell | BCS シナリオ、BP システムプログラム、DSC 圧縮アーカイブ |
| [`ReMinori`](docs/ja/cores/reminori.md) | Musica | PAZ アーカイブ（eden* を基準に実装） |
| [`shinki.emu.musica`](docs/ja/cores/shinki-emu-musica.md) | Musica | PAZ アーカイブと SC スクリプト。元形式および汎用セーブ対応 |
| [`art3m1s-core`](docs/ja/cores/art3m1s-core.md) | Artemis | `system.ini`、PFS（PF6/PF8）アーカイブ、`.pfs.NNN` パッチボリューム |
| [`renpy`](docs/ja/cores/renpy.md) | Ren'Py | 公式の Ren'Py 8.5.3 ランタイムを実行 |
| [`shinki.emu.cmvs`](docs/ja/cores/shinki-emu-cmvs.md) | CMVS | CPZ5 アーカイブと PS2A スクリプト |
| [`cmvs-rs`](docs/ja/cores/cmvs-rs.md) | CMVS / CVNS | [上流に登録された作品](https://github.com/Shizuku-in/cmvs-rs/blob/b9fed68ba05f80444338331bb3999f14c8f4f976/crates/cmvs-core/profiles/games.txt)のみ。独自 CMVS コアと共存 |
| [`kirikiroid2-web`](docs/ja/cores/kirikiroid2-web.md) | KiriKiri | XP3 アーカイブと KAG/TJS スクリプト |
| [`krkr2`](docs/ja/cores/krkr2.md) | KiriKiri | 独立したネイティブ C++ コア、XP3 アーカイブと KAG/TJS スクリプト |
| [`impacto`](docs/ja/cores/impacto.md) | MAGES. | MAGES. SC3 スクリプトとゲームごとの設定 |
| [`shinki.emu.adv32`](docs/ja/cores/shinki-emu-adv32.md) | ADV32 | 独自のネイティブ ADV32 エンジン実装 |

外部コアはアップストリームのセーブ場所・形式を維持します。ShinkiEMU 自身がゲームフォルダ内に生成するファイルはすべて `<game>/.shinki/` 以下に格納されます。セーブのバックアップや移行を行う前にゲームを終了してください。

</details>

## エコシステムとアーキテクチャ

ShinkiEMU は **Manager・ツール群** と **各エンジンコア** を分離し、安定した C ABI v3 契約を通じて各コアが独立して開発・リリースできる構成になっています：

```mermaid
flowchart LR
  Manager["ShinkiEMU<br/>Manager · Headless · Patch · Metadata"]
  CoreKit["ShinkiEMU-CoreKit<br/>C ABI v3 · Rust SDK · Core CI"]
  Cores["独立コアリポジトリ<br/>shinki-emu-* とアダプターフォーク"]
  Roukaku["RoukakuEngine<br/>共有ランタイム・メディア基盤"]

  Manager <-->|"動的ロード (C ABI v3)"| Cores
  Manager --> CoreKit
  Cores --> CoreKit
  Manager --> Roukaku
  Cores --> Roukaku
```

- **UI、ストア連携、メタデータ、パッチ、パッケージングの改善** → **このリポジトリ**（`ShinkiEMU`）へ PR を送ってください。
- **新規コアの開発やエンジン固有の不具合修正** → [`ShinkiEMU-CoreKit`](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit) または [`Project-Shinkirou`](https://github.com/Project-Shinkirou) 配下の対象コアリポジトリから着手してください。

## コミュニティと参加方法

コードを書かなくても ShinkiEMU に貢献できる方法が数多くあります：

- **互換性レポートの投稿** — 動作確認した作品を[互換性レポートフォーム](https://github.com/Project-Shinkirou/ShinkiEMU/issues/new?template=compatibility.yml)から共有してください。
- **ディスカッションへの参加** — 質問、Tips 共有、機能アイデアは [GitHub Discussions](https://github.com/Project-Shinkirou/ShinkiEMU/discussions) へどうぞ。
- **翻訳・ドキュメント改善** — 日本語・英語・簡体字中国語のドキュメントや UI 翻訳（`.po`）の改善を歓迎します。
- **Luau パッチの投稿** — 翻訳や互換パッチレシピを[パッチ投稿フォーム](https://github.com/Project-Shinkirou/ShinkiEMU/issues/new?template=patch.yml)から提出できます。
- **開発・コア移植** — [CONTRIBUTING.md](CONTRIBUTING.md)、[コア ABI と SDK](docs/ja/core-abi.md)、および内蔵エージェントガイド [`.agents/skills/`](.agents/skills/) をご覧ください。

> [!NOTE]
> **プロジェクトの支援について：** Project-Shinkirou では**金銭的な寄付を受け付けていません**。GitHub の Star、正確な互換性レポートの提供、Discussions での助け合い、パッチや翻訳・PR の投稿が最大の支援になります。

### 問題の報告

- まず [FAQ](https://project-shinkirou.github.io/ja/shinkiemu/faq/) と[トラブルシューティング](docs/ja/troubleshooting.md)をご確認ください。
- [バグ報告](https://github.com/Project-Shinkirou/ShinkiEMU/issues/new?template=bug.yml) · [互換性レポート](https://github.com/Project-Shinkirou/ShinkiEMU/issues/new?template=compatibility.yml) · [Luau パッチ投稿](https://github.com/Project-Shinkirou/ShinkiEMU/issues/new?template=patch.yml) · [機能・エンジン要望](https://github.com/Project-Shinkirou/ShinkiEMU/issues/new?template=feature_request.yml)
- **セキュリティ脆弱性：** 公開 Issue ではなく [GitHub Security Advisories](https://github.com/Project-Shinkirou/ShinkiEMU/security/advisories/new) から非公開でご報告ください（[SECURITY.md](SECURITY.md)）。

## ドキュメント

| トピック | 日本語 | English | 简体中文 |
|---|---|---|---|
| 概要 | [概要](docs/ja/index.md) | [index](docs/en/index.md) | [概览](docs/zh-cn/index.md) |
| クイックスタート | [クイックスタート](docs/ja/quick-start.md) | [quick-start](docs/en/quick-start.md) | [快速上手](docs/zh-cn/quick-start.md) |
| ユーザーガイド | [ユーザーガイド](docs/ja/user-guide.md) | [user-guide](docs/en/user-guide.md) | [用户指南](docs/zh-cn/user-guide.md) |
| トラブルシューティング | [トラブルシューティング](docs/ja/troubleshooting.md) | [troubleshooting](docs/en/troubleshooting.md) | [故障排查](docs/zh-cn/troubleshooting.md) |
| コントリビュート | [コントリビュート](docs/ja/contributing.md) | [contributing](docs/en/contributing.md) | [贡献指南](docs/zh-cn/contributing.md) |
| メタデータとパッチ | [メタデータとパッチ](docs/ja/metadata.md) | [metadata](docs/en/metadata.md) | [元数据与补丁](docs/zh-cn/metadata.md) |
| ソースからのビルド | [ソースからのビルド](docs/ja/build-and-release.md) | [build-and-release](docs/en/build-and-release.md) | [从源码构建](docs/zh-cn/build-and-release.md) |
| コア ABI と SDK | [コア ABI と SDK](docs/ja/core-abi.md) | [core-abi](docs/en/core-abi.md) | [核心 ABI 与 SDK](docs/zh-cn/core-abi.md) |
| ヘッドレス実行 | [ヘッドレス実行](docs/ja/headless.md) | [headless](docs/en/headless.md) | [无窗口运行](docs/zh-cn/headless.md) |
| リリース手順書 | [リリース手順書](docs/ja/release-runbook.md) | [release-runbook](docs/en/release-runbook.md) | [发布维护手册](docs/zh-cn/release-runbook.md) |

## 謝辞

外部コアは、以下のオープンソースエンジン実装を利用しています。作者とコントリビューターの皆様に感謝します。`shinki.emu.musica`、`shinki.emu.cmvs`、`shinki.emu.adv32`、`shinki.emu.lucifen` は ShinkiEMU の独自実装です。

| コア | エンジン系統 | アップストリーム | 作者・組織 | ライセンス |
|---|---|---|---|---|
| `rfvp` | FVP | [xmoezzz/rfvp](https://github.com/xmoezzz/rfvp) | xmoe（[@xmoezzz](https://github.com/xmoezzz)） | [MPL-2.0](https://github.com/xmoezzz/rfvp/blob/99435f22e94eaec27c0c1b9f22cc2a6b1910d7d1/LICENSE) |
| `siglus_rs` | SiglusEngine | [xmoezzz/siglus_rs](https://github.com/xmoezzz/siglus_rs) | xmoe（[@xmoezzz](https://github.com/xmoezzz)） | [MPL-2.0](https://github.com/xmoezzz/siglus_rs/blob/5f358ef1360b0439e92aed2b749e8f25d8721954/LICENSE-MPL-2.0) |
| `sena-rs` | SoftPAL | [xmoezzz/sena-rs](https://github.com/xmoezzz/sena-rs) | xmoe（[@xmoezzz](https://github.com/xmoezzz)） | [MPL-2.0](https://github.com/xmoezzz/sena-rs/blob/7f633dbb89408297827d6c1857eb8e97dc363dff/LICENSE-MPL-2.0) |
| `ethornell-rs` | BGI / Ethornell | [xmoezzz/ethornell-rs](https://github.com/xmoezzz/ethornell-rs) | xmoe（[@xmoezzz](https://github.com/xmoezzz)） | MPL-2.0（[manifest](https://github.com/xmoezzz/ethornell-rs/blob/b5de417e4cff681bd2afb929e22e903d64602456/Cargo.toml)） |
| `ReMinori` | Musica | [luoyily/ReMinori](https://github.com/luoyily/ReMinori) | [@luoyily](https://github.com/luoyily) | [AGPL-3.0](https://github.com/luoyily/ReMinori/blob/79b00990324404bfbd496e7fa76c690cf040f744/LICENSE) |
| `art3m1s-core` | Artemis | [Alphaly2K/art3m1s-core](https://github.com/Alphaly2K/art3m1s-core) | Alphaly（[@Alphaly2K](https://github.com/Alphaly2K)） | [MPL-2.0](https://github.com/Alphaly2K/art3m1s-core/blob/ad90a62cb192b119b7cf8589aa7f87a94bd747c8/LICENSE)、`crates/pf8` は [MIT](https://github.com/Alphaly2K/art3m1s-core/blob/ad90a62cb192b119b7cf8589aa7f87a94bd747c8/crates/pf8/LICENSE) |
| `renpy` | Ren'Py | [renpy/renpy](https://github.com/renpy/renpy) | The Ren'Py Visual Novel Engine Project（[@renpy](https://github.com/renpy)）、ソースの著作権者 Tom Rothamel | [MIT（一部 LGPL）](https://github.com/renpy/renpy/blob/39895c1e017f0b36ffea2447d97eccd69d76ee1c/sphinx/source/license.rst) |
| `cmvs-rs` | CMVS / CVNS | [Shizuku-in/cmvs-rs](https://github.com/Shizuku-in/cmvs-rs) | [@Shizuku-in](https://github.com/Shizuku-in) とコントリビューター | [MIT](https://github.com/Shizuku-in/cmvs-rs/blob/main/LICENSE-MIT) OR [Apache-2.0](https://github.com/Shizuku-in/cmvs-rs/blob/main/LICENSE-APACHE)、上流の第三者通知を保持 |
| `kirikiroid2-web` | KiriKiri | [fenghengzhi/kirikiroid2-web](https://github.com/fenghengzhi/kirikiroid2-web)（[2468785842/krkr2](https://github.com/2468785842/krkr2) のフォーク） | [@fenghengzhi](https://github.com/fenghengzhi)、KiriKiri2 の著作権者 W.Dee and contributors | [KiriKiri2 ライセンスと同梱コンポーネントのライセンス](https://github.com/fenghengzhi/kirikiroid2-web/blob/2028cbccaa91498bd36f270d349ae711d0e8fed3/LICENSE) |
| `krkr2` | KiriKiri | [2468785842/krkr2](https://github.com/2468785842/krkr2) | KiriKiri 著作権者 W.Dee and contributors、KrKr2 contributors | [KiriKiri と同梱コンポーネントのライセンス](https://github.com/2468785842/krkr2/blob/dca7264572a63e753c1b07ca7053513d1751ce70/LICENSE) |
| `impacto` | MAGES. | [CommitteeOfZero/impacto](https://github.com/CommitteeOfZero/impacto) | Committee of Zero and contributors（[@CommitteeOfZero](https://github.com/CommitteeOfZero)） | [ISC](https://github.com/CommitteeOfZero/impacto/blob/3706ddd89d4ad4aed0e32e127355c4251f22e574/LICENSE) |

上流の出典は [`build/cores.toml`](build/cores.toml) に、審査済みコアプロデューサーのコミットは [`build/core-producers.toml`](build/core-producers.toml) に記録されています。第三者ライセンスの詳細は [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) をご覧ください。

## ライセンスとブランド

プロジェクト独自コードは [MIT](LICENSE-MIT) または [Apache-2.0](LICENSE-APACHE) のデュアルライセンスです。外部コア・依存ライブラリ・素材には元のライセンスが適用されます（[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) · [ORIGINS.md](ORIGINS.md)）。配布時は対応ソースや再リンクに関するライセンス条件も満たす必要があります。ブランドアセットとガイドラインは [Assets/Branding/BRANDING.md](Assets/Branding/BRANDING.md) をご覧ください。

共有ランタイムライブラリは姉妹プロジェクトの [RoukakuEngine](https://github.com/Project-Shinkirou/RoukakuEngine) から提供されています。

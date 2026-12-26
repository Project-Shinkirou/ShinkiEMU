---
title: システムアーキテクチャとソースコードガイド
description: ShinkiEMU のクロスリポジトリ構成、全 21 個の Cargo ワークスペースクレートの階層マップ、および Manager の主要 5 サブシステム開発ガイド。
---

# システムアーキテクチャとソースコードガイド

ShinkiEMU は、クロスプラットフォーム対応のゲームライブラリマネージャー（**Manager**）と各**ネイティブエンジンコア（Core）**を完全に分離しています。Manager はゲームの発見、コアの配布、メタデータ同期、映像フィルター、ストアダウンロード、リアルタイム翻訳、パッチのトランザクション管理を担当します。一方、各エンジンコアは独立したリポジトリでビルド・公開され、安定した **C ABI v4**（`shinki.emu.native.c.v4`）を通じてホストに接続し、元のエンジンのスクリプト VM、メディアスケジューリング、原版セーブデータのセマンティクスをそのまま維持します。

本ガイドは、Manager やエコシステムツールの開発に参加するエンジニア向けに、リポジトリ間の境界、ワークスペース構成、および主要 5 サブシステムのコードナビゲーションを提供します。

---

## 1. クロスリポジトリのエコシステム構成

```mermaid
flowchart TB
  subgraph Base["基盤共有層"]
    Roukaku["RoukakuEngine<br/>byte-source · media-core · platform · headless-protocol"]
    CoreKit["ShinkiEMU-CoreKit<br/>shinki-emu-abi (C ABI v4) · shinki-emu-sdk · shinki-emu-build · core-ci"]
    Roukaku --> CoreKit
  end

  subgraph ManagerRepo["Project-Shinkirou/ShinkiEMU（本リポジトリ）"]
    Manager["shinki-emu-manager<br/>Slint UI · Render/Filter · Probe · Core Host · Distribution · Store · Translation"]
    Tools["ツールおよび検証プログラム<br/>shinki-emu-headless · shinki-emu-patch · shinki-pack · xtask"]
    Manager <--> Tools
  end

  subgraph CoreRepos["独立エンジンコアリポジトリ"]
    FirstParty["自社開発コア<br/>shinki-emu-musica · shinki-emu-cmvs · shinki-emu-adv32 · shinki-emu-lucifen"]
    ThirdParty["サードパーティー適応 Fork<br/>rfvp · siglus_rs · art3m1s-core · sena-rs · kirikiroid2-web<br/>krkr2 · ethornell-rs · ReMinori · impacto · renpy · cmvs-rs · CrySirror 等"]
  end

  Meta["Project-Shinkirou/shinki-metadata<br/>v1 互換性／パッチ／プリセットスナップショット · v2 コア配布カタログ"]

  Roukaku --> Manager
  CoreKit --> Manager
  CoreKit --> FirstParty
  CoreKit --> ThirdParty

  Manager <-->|"C ABI v4 (shinki_emu_query)"| FirstParty
  Manager <-->|"C ABI v4 (shinki_emu_query)"| ThirdParty
  Meta -. "HTTPS ETag + SHA-256 スナップショット同期" .-> Manager
  FirstParty -. "v2 コア ZIP 公開 + コアインデックス PR" .-> Meta
  ThirdParty -. "v2 コア ZIP 公開 + コアインデックス PR" .-> Meta
```

設計上の主要な境界は次のとおりです。

- **Manager の Cargo 依存グラフにコアランタイムを含めない**：[`Cargo.toml`](../../Cargo.toml) は ABI/SDK を [`ShinkiEMU-CoreKit`](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit) の単一コミットに固定し、基盤プラットフォームおよびプロトコルには [`RoukakuEngine`](https://github.com/Project-Shinkirou/RoukakuEngine) の同一コミットを再利用します。
- **各コアは独立したリリースサイクルを持つ**：[`build/core-producers.toml`](../../build/core-producers.toml) に審査済みの外部供給元コミットを記録し、[`build/cores.toml`](../../build/cores.toml) に公式ビルドマトリクスとモバイル統合方針を定義します。デスクトップ版および Android 版では、Manager を再コンパイルすることなく v2 仕様に準拠した任意のコアパッケージを導入できます。
- **単一のメタデータ情報源（Single Source of Truth）**：[`shinki-metadata`](https://github.com/Project-Shinkirou/shinki-metadata) が公式ポータルと Manager の双方に向けて v1 互換性／パッチスナップショットと v2 コアカタログを配信します。

---

## 2. Cargo ワークスペース全 21 クレートとディレクトリ全体像

本リポジトリは Rust `edition = "2024"`、`resolver = "3"`、`rust-version = "1.99"` を採用しています。ワークスペースの既定ライセンスは `GPL-3.0-only` です（一部の汎用ツールやサンプルクレートは `MIT OR Apache-2.0`）。[`Cargo.toml`](../../Cargo.toml) には全 **21 個のワークスペースメンバー**が含まれます。

### Manager 本体と基盤クレート（9 個）

| クレート名 | パス | 役割の概要 |
|---|---|---|
| `shinki-emu-manager` | `Source/Manager/shinki-emu-manager` | デスクトップ実行ファイルおよび Android/iOS/OHOS ネイティブライブラリのエントリーポイント。オーケストレーションコントローラー（`manager_app/`）、ホストウィンドウ（`host*.rs`）、プラットフォーム適応（`platform/`）、CLI サブコマンド、テキスト拡張サービスを収容。 |
| `shinki-emu-manager-core` | `Source/Manager/shinki-emu-manager-core` | Manager の永続化データモデルと SQLite ゲームライブラリ（`library.rs`）、外観／フィルター／入力マッピング／作品別設定、プレイ時間記録、およびローカル Luau テキスト拡張ストレージ。 |
| `shinki-emu-manager-ui-slint` | `Source/Manager/shinki-emu-manager-ui-slint` | Slint Material 1.1.0 ベースのクロスプラットフォーム UI（`ui/`）、ViewModel アダプター（`adapter.rs`）、および `zh-CN` → `en`/`ja` のコンパイル時 `.po` 国際化テーブル。 |
| `shinki-emu-render` | `Source/Manager/shinki-emu-render` | `ManagerStageRenderer` ステージレンダラー、`FrameMailbox` フレーム交換、ホスト共有 WGPU シーンサービス（`GpuSceneServiceV1/V2/V3`）、GPU アセットキャッシュ、および OHOS ソフトウェア表示。 |
| `shinki-emu-filter` | `Source/Manager/shinki-emu-filter` | 純 WGSL による超解像／拡大縮小／バンディング除去フィルターパイプライン、Real-ESRGAN SRVGG 推論、Magpie Format 4 HLSL コンパイルブリッジ、および GPU タイムスタンプ性能計測。 |
| `shinki-emu-core-host` | `Source/Manager/shinki-emu-core-host` | C ABI v4 動的／静的コアローダー、マルチコアルーティング（`shinki.emu.multi_core`）、`NativeSession` セッションラッパー、モジュール owner ライフサイクル、および共有診断転送ブリッジ。 |
| `shinki-emu-core-distribution` | `Source/Manager/shinki-emu-core-distribution` | v2 コアパッケージ（`core.json`）検証、オンラインダウンロードタスク管理、および `cores/.pending/.promotion` のアトミックなインストール／アンインストールトランザクションログ。 |
| `shinki-emu-self-update` | `Source/Manager/shinki-emu-self-update` | Manager 自身の GitHub Releases バージョン確認、検証付きダウンロード、および信頼済み公開 URL 許可リスト。 |
| `shinki-emu-probe` | `Source/Manager/shinki-emu-probe` | 101 エンジン系統の読み取り専用ディレクトリ識別パイプライン、`DetectionTree` 抽象化、および `ProbeCache` v2 キャッシュ。 |

### 外部サービスおよびデータプロバイダー（7 個）

| クレート名 | パス | 役割の概要 |
|---|---|---|
| `shinki-emu-metadata` | `Source/Providers/shinki-emu-metadata` | VNDB / Bangumi / NextMoe の作品メタデータ検索、自動マッチングアルゴリズム、および `shinki-metadata` v1/v2 スナップショットプロトコル、JSON Schema エクスポートと検証。 |
| `shinki-emu-store` | `Source/Providers/shinki-emu-store` | コンパイル時ストアプラグインの統一契約（`StoreProvider`、`SecretStore`、内蔵 Web サインイン `WebLogin`、漏洩防止資格情報、進捗／キャンセルプリミティブ）。 |
| `shinki-emu-steam` | `Source/Providers/shinki-emu-steam` | Steam ストア実装（QR コード／アカウント認証、ブランチおよび Depot 選択、チャンク単位のダウンロード検証。`store-steam` feature で制御）。 |
| `shinki-emu-dlsite` | `Source/Providers/shinki-emu-dlsite` | DLsite ストア実装（内蔵 WebView のセッション Cookie に基づくライブラリ取得とダウンロード計画。`store-dlsite` feature で制御）。 |
| `shinki-emu-dmm` | `Source/Providers/shinki-emu-dmm` | DMM ストア実装（内蔵 WebView セッションとプロトコルダウンロード。`store-dmm` feature で制御）。 |
| `shinki-emu-http` | `Source/Providers/shinki-emu-http` | 統一 `reqwest` + `rustls` クライアントビルダー、プロキシポリシー、および Android プラットフォーム証明書検証ブリッジ。 |
| `shinki-emu-translation` | `Source/Providers/shinki-emu-translation` | OpenAI / Anthropic / Google Gemini のリアルタイム LLM 翻訳クライアント、コンテキストプロンプト構築、非同期スケジューリング、およびセッション単位の FIFO メモリキャッシュ。 |

### 独立プログラム・ツール・サンプル・ビルドオーケストレーション（5 個）

| クレート名 | パス | 役割の概要 |
|---|---|---|
| `shinki-emu-headless` | `Source/Programs/shinki-emu-headless` | 独立ヘッドレスコア検証ツール（`run`）、正規化ピクセルベースライン比較（`compare`）、および Manager 3 言語 UI オフスクリーン撮影（`ui`）。 |
| `shinki-emu-patch` | `Source/Tools/shinki-emu-patch` | サンドボックス化 Luau オフラインファイルパッチ実行エンジン、レシート読み書き、制約付き HTTPS ハッシュ検証ダウンロード、ネイティブコア変換ブリッジ、およびその場で上書き時のバックアップ復元。 |
| `shinki-emu-pack` | `Source/Tools/shinki-emu-pack` | バイナリ名 `shinki-pack`。独立コアパッケージ（Mach-O dylib / ELF `.so`）を iOS ベース IPA または OpenHarmony ベース HAP に組み込み、再署名と検証を実施。 |
| `shinki-emu-tilefix` | `Source/Examples/shinki-emu-tilefix` | 最小構成の実行可能な C ABI v4 学習用サンプルコア（`TILE v1` 市松模様形式）。CoreKit の開発パターンを示すためのもので、本番コア一覧には登録しません。 |
| `xtask` | `xtask` | `cargo xtask` ワークフローオーケストレーター。ターゲットマトリクス、デスクトップおよびモバイルパッケージング、リリース計画と検証、`shinki-metadata` 運用ツール、CI レポート、および Apple クロスビルドイメージ生成。 |

### クレート以外の主要トップレベルディレクトリ

- `Platforms/Android/`：Android Gradle（AGP 9.4.1 / Kotlin / `NativeActivity` / SAF `DocumentsContract` ブリッジ / `WebView` サインイン / AIDL）ホストプロジェクト。
- `Platforms/OHOS/`：OpenHarmony ArkTS + NAPI / `XComponent` ホストプロジェクト（`EntryAbility` が `shinki_ohos_start` 経由で Manager スレッドを起動）。
- **iOS パッケージングに関する補足**：iOS アプリバンドルおよび内蔵 Framework のディレクトリ構造は、`xtask/src/apple.rs` と `shinki-pack` が Xcode ツールチェーンおよび [`Source/Manager/shinki-emu-manager/src/platform/ios.rs`](../../Source/Manager/shinki-emu-manager/src/platform/ios.rs) と連携して直接組み立てます。そのため `Platforms/` 配下に独立した Xcode プロジェクトディレクトリを保守する必要はありません。
- `Assets/`：`Branding/`（統一ベクターアイコンとブランドガイドライン）、`Effects/`（組み込み WGSL、Anime4K v4.0.1 WGSL/HLSL、Real-ESRGAN SRVGG シェーダー、および `dxc.lock.json`）、`Fonts/`（Git LFS 管理の Noto Sans SC/JP フォールバックフォントおよび OFL ライセンス）を収容。
- `build/`：リポジトリメタデータとビルドルールの情報源。[`cores.toml`](../../build/cores.toml)、[`core-producers.toml`](../../build/core-producers.toml)、[`engine-families.toml`](../../build/engine-families.toml)、[`targets.toml`](../../build/targets.toml)、[`dependencies.toml`](../../build/dependencies.toml) のほか、共有ビルドスクリプト補助モジュール（`signed_bundle.rs`、`core_adapters.rs`、`android_dynamic.rs`、`linux-appimage.py`）を含みます。

---

## 3. 主要サブシステム開発ガイド

### 1. Slint UI と国際化（`shinki-emu-manager-ui-slint`）

UI は Slint 1.18.1 とローカルにラップした `material-1.1.0` コンポーネントライブラリで構成されています。メインウィンドウは [`ui/main.slint`](../../Source/Manager/shinki-emu-manager-ui-slint/ui/main.slint) に定義されており、Rust 側から `SlintManagerAdapter`（`src/adapter.rs`）が `ManagerViewModel` を単方向同期しつつ UI コールバックを転送します。

#### レスポンシブレイアウトとナビゲーション構造

メインウィンドウはシステムのセーフエリア（`safe-area-insets`）を差し引いた有効領域サイズに応じて、3 段階のレイアウトへ切り替わります。

| レイアウト段階 | 判定条件（`ui/main.slint`） | ナビゲーション形態 | 想定デバイス |
|---|---|---|---|
| **Compact** | `usable-width < 600px` | 下部 `NavigationBar`（高さ 80px。ゲーム実行中、初回セットアップ、全画面ストア詳細画面では自動非表示） | スマートフォン縦画面 |
| **Medium** | `usable-width < 840px \|\| usable-height < 480px` | 左側コンパクト `CompactRail`（幅 80px） | スマートフォン横画面、小型タブレット |
| **Expanded** | `usable-width >= 840px && usable-height >= 480px` | 左側展開式 `NavigationRail` | デスクトップ、大型タブレット |

- **5 つのトップレベルナビゲーション画面**（`nav-pages`）：`library`（ライブラリ）、`patch`（パッチ）、`cores`（コア）、`filters`（フィルター）、`settings`（設定）。付随画面（作品詳細、ゲーム設定、検索 `library-search`、ストア `store`）を表示している間も、ナビゲーションバーでは「ライブラリ」がハイライトされます。
- **8 つの設定カテゴリ**（`ui/pages/settings.slint`）：`appearance`（外観）、`system`（システム）、`library-roots`（ライブラリフォルダー）、`network`（ネットワーク）、`translation`（リアルタイム翻訳）、`input`（入力）、`updates`（マネージャーの更新）、`about`（情報。配下に `about-credits` などのサブ画面を配置）。

#### 簡体字中国語ソース言語とビルド時 `.po` 検証

Manager は**簡体字中国語（`zh-CN`）を唯一のソース言語**としています。Slint の `@tr("…")` と Rust コードの `tr!("…")` はいずれも簡体字中国語の原文をそのまま `msgid` として使用します。英語と日本語の翻訳カタログは次の場所に置かれています。

- `Source/Manager/shinki-emu-manager-ui-slint/translations/en/LC_MESSAGES/shinki-emu-manager-ui-slint.po`
- `Source/Manager/shinki-emu-manager-ui-slint/translations/ja/LC_MESSAGES/shinki-emu-manager-ui-slint.po`

ビルド時に `build.rs` が両方の `.po` ファイルを解析し、ソート済みの静的文字列テーブル（`MSGIDS` / `TRANSLATIONS`）を生成します。Rust 側の `tr!` マクロはコンパイル時に `const fn index_of` で `MSGIDS` を二分探索するため、**追加した中国語 `msgid` がどちらかの `.po` から漏れていると、`SHINKI_EMU_I18N_MISSING` でコンパイルが即座に失敗します**。ビジネスロジック内で翻訳済み文字列を比較条件に使うことは禁止されています。

#### ヘッドレス UI 回帰テスト

画面レイアウト、配色、翻訳を変更した際は、`headless-ui` を使って Slint の `MinimalSoftwareWindow` で実際の `ManagerWindow` をオフスクリーン描画できます。OS ウィンドウや実際のゲームライブラリを用意せずに、ライト／ダークテーマと 3 言語の表示を検証できます（詳細は[ヘッドレス実行](headless.md)および [CLI リファレンス](cli-reference.md#headless-ui)を参照してください）。

```sh
cargo run --locked -p shinki-emu-manager -- headless-ui \
  --page settings --settings-category translation --language zh-CN --theme dark --output .work/ui-shot
```

---

### 2. エンジンディレクトリ識別パイプライン（`shinki-emu-probe`）

`shinki-emu-probe` は、ネイティブコアを一切ロードせず、ゲームコードも実行せずにゲームディレクトリのエンジン系統を識別します。`detection` モジュール全体で `#![forbid(unsafe_code)]` を有効にし、純粋な読み取り専用動作とメモリ安全性を保証しています。

#### 有界読み取り専用 `DetectionTree` と予算制御

すべての識別ルールは `std::fs` を直接呼ばず、`DetectionTree` trait 上で動作します。

- **ローカルファイルシステム実装**（`LocalTree`）：`symlink_metadata` によりシンボリックリンクと特殊ファイルを拒否し、通常のファイルとディレクトリのみを列挙します。
- **Android SAF 実装**（[`platform/android_tree.rs`](../../Source/Manager/shinki-emu-manager/src/platform/android_tree.rs) の `SafTree` / `SafSource`）：JNI 経由で `MainActivity` の `DocumentsContract` インターフェース（`libraryTreeDocument` / `libraryTreeChildren`）を呼び出し、シーク可能な読み取り専用ファイルディスクリプターを開きます。これにより、`content://` 権限ツリーでも完全に同一のフォーマット解析ロジックと予算上限を再利用できます。
- **固定ハード予算**（[`detection/mod.rs`](../../Source/Manager/shinki-emu-probe/src/detection/mod.rs)）：
  - 1 回のディレクトリ識別で列挙できる項目数は最大 **`4096`**（`MAX_ENTRIES`）
  - 読み取り対象ファイル数は最大 **`1024`**（`MAX_FILES`）
  - 累計物理読み取り量の上限は **`32 MiB`**（`MAX_READ_BYTES`）、単一ファイルの累計読み取り上限は **`16 MiB`**（`MAX_FILE_READ_BYTES`）
  - 各読み取り／解析チェックポイントで `NativeCancellation` を監視します。実 I/O エラー、キャンセル、または上限超過が発生した場合は `DetectionError` を返し、不完全な結果の返却や未一致キャッシュへの書き込みは一切行いません。

#### 101 エンジン系統・キャッシュ・候補コアの優先順位

- **正規のエンジン系統一覧**：[`build/engine-families.toml`](../../build/engine-families.toml)（スキーマ `shinki.emu.engine_families.v1`）に全 **101 種の既知エンジン系統**の ID と VNDB に揃えた表示名を定義しています。コアパッケージ内の実装がこの一覧に存在しない場合、Manager には表示されません。
- **`ProbeCache` v2**（[`cache.rs`](../../Source/Manager/shinki-emu-probe/src/cache.rs)）：永続化形式 `VERSION = 2` はルールバージョン定数 `detection::CACHE_VERSION = 18` と紐付きます。キャッシュはゲームルートから 2 階層以内のファイルサイズおよび更新／作成タイムスタンプから指紋を生成し（`.shinki` と `.shinki-musica` は除外）、ルール更新やディレクトリ構成の変化時に自動失効します。
- **候補コアの並べ替え**（[`manager_app/recognition.rs`](../../Source/Manager/shinki-emu-manager/src/manager_app/recognition.rs) の `choices()`）：識別結果として `family_id` 順に並んだ `Vec<EngineDetection>` を得たあと、Manager はインストール済みコアマニフェストと照合し、次の 3 段階の優先度で並べ替えます。
  1. **完全な構造検証に基づく証拠を候補のみの証拠より優先**（たとえば `XP3` 以外の起動参照まで検証できた項目を、候補マークのみの項目より上位に配置）
  2. **単一系統専用のコアをマルチ系統統合コアより優先**（たとえば専用の `rfvp` と統合コア `CrySirror` が両方導入されている場合、専用コアを優先推奨）
  3. **`plugin_id` の辞書順で安定ソート**

#### 新しいエンジン系統識別器の追加手順

1. **エンジン系統 ID を登録する**：[`build/engine-families.toml`](../../build/engine-families.toml) にアルファベット順で `<family-id> = "<VNDB 表示名>"` を追加します。
2. **読み取り専用の構造検出モジュールを実装する**：`Source/Manager/shinki-emu-probe/src/detection/` に新規モジュールを作成するか、`formats.rs` / `public_formats.rs` に解析関数を追加します。必ず `Scan::bytes` / `Scan::read_at` を用いて予算内でマジックバイト、ヘッダー構造、インデックス境界を検証してください。拡張子、作品名、EXE ファイル名だけで判定してはいけません。
3. **スキャンパイプラインに組み込む**：[`detection/builtin.rs`](../../Source/Manager/shinki-emu-probe/src/detection/builtin.rs) の `recognize()` または `inspect_file()` にスキャン順に沿って新しい検出器を登録し、一致時に `scan.matched("<family-id>", "<format>")` を呼び出します。
4. **キャッシュバージョンを更新する**：[`detection/mod.rs`](../../Source/Manager/shinki-emu-probe/src/detection/mod.rs) の `pub const CACHE_VERSION: u32` を 1 増やし、既存ユーザーの `ProbeCache` が即座に再スキャンされるようにします。
5. **単体テストを追加する**：`shinki-emu-probe` 内でコードから合成した最小の正常／切り詰め／破損バイトフィクスチャを使ってテストを書き（商用ゲームファイルのコミットは厳禁）、正常一致、破損データの無視、予算超過時の挙動を検証します。
6. **ドキュメントを同期する**：`docs/{zh-cn,en,ja}/core-abi.md` に識別根拠と対応範囲を追記します。

---

### 3. 描画・フィルター・GPU バックエンド（`shinki-emu-render` & `shinki-emu-filter`）

```mermaid
flowchart LR
  Core["ネイティブコア"] -->|"CPU フレームリース / GpuSceneService V1/V2/V3"| Mailbox["FrameMailbox"]
  Mailbox --> Stage["ManagerStageRenderer"]
  Stage -->|"任意の V3 アセット単位プレフィルター<br/>(alpha-safe + LRU キャッシュ)"| Scene["WgpuSharedSceneRenderer<br/>(5 スロットテクスチャ循環)"]
  Scene --> Filter["FilterEngine<br/>純 WGSL / Anime4K / SRVGG / Format4 HLSL"]
  Stage -->|"CPU フレームアップロード"| Filter
  Filter -->|"任意の Lanczos3 ウィンドウスケーリング"| Present["Slint Stage Texture / OHOS ソフトウェアフレーム"]
  Filter -. "TIMESTAMP_QUERY" .-> Perf["FilterPerfCapture<br/>(120 フレーム移動統計)"]
```

#### ステージレンダリングと GPU シーンサービス（`GpuSceneServiceV1/V2/V3`）

- **`ManagerStageRenderer`**（[`stage_renderer.rs`](../../Source/Manager/shinki-emu-render/src/stage_renderer.rs)）：`ShinkiUnderlayRenderer` trait を実装し、メイン描画スレッドで WGPU の `Device`/`Queue` を保持します。`FrameMailbox` から CPU フレームまたは GPU シーンコマンドを受け取り、新しいフィルターチェーンの構築と初回フレームのディスパッチが成功してから初めて差し替えを確定します（失敗時は直前に有効だったフィルターチェーンを自動維持）。
- **`GpuSceneServiceV1`**（[`stage_gpu.rs`](../../Source/Manager/shinki-emu-render/src/stage_gpu.rs)）：コアは不透明なターゲット ID に対して順序付きの `SceneCommand`（テクスチャ、スプライト、グリフ等）をホストへ送信します。ホストは内部の `WgpuSharedSceneRenderer` が持つ 5 スロットのテクスチャプールへ描画するため、通常フレーム出力では CPU へのピクセルリードバックが発生しません。セーブ用サムネイルや特殊エフェクトが必要な場合にのみ `capture` を呼び出します。
- **`GpuSceneServiceV2`**：V1 テーブル末尾に `present_raster` を追加します。CPU 上で描画済みの特殊ピクセルエフェクトを、基本の CPU フレームリースへフォールバックすることなく、V1 シーンコマンドと同一のターゲット ID およびホスト出力世代で直接アップロード・表示できます。
- **`GpuSceneServiceV3` とアセット単位プレフィルターキャッシュ**（[`stage_gpu_assets.rs`](../../Source/Manager/shinki-emu-render/src/stage_gpu_assets.rs)）：V2 テーブル末尾に `register_filtered_asset` を追加し、コアが合成前のデコード済み背景や立ち絵をホストへ渡して事前フィルター適用し、LRU キャッシュへ常駐させられるようにします。
  - キャッシュ VRAM 予算：**モバイル（Android/iOS/OHOS）`192 MiB`**、**デスクトップ `512 MiB`**。キャッシュから追い出された場合は自動的に元の未拡大テクスチャへフォールバックします。
  - Anime4K または Real-ESRGAN を含む場合、完全に透明な領域へ境界色を最大 4 ピクセル拡張し、不透明な RGB を処理します。元のアルファを最終サイズにバイリニア補間して合成します。その他のチェーンでは全段がアルファ対応の場合のみ RGBA を直接処理し、それ以外は必要に応じて Lanczos3 を使用します。

#### フィルターパイプライン・Real-ESRGAN・Magpie Format 4

- **全 31 種の組み込み UI プリセット**（[`manager_app/filters.rs`](../../Source/Manager/shinki-emu-manager/src/manager_app/filters.rs) の `BUILTIN_IDS`）：純 WGSL コンピュートシェーダーによる **Anime4K v4.0.1**（Restore / Upscale / UpscaleDenoise × `S`/`M`/`L`/`VL` の 12 種、組み合わせプリセット Mode A/B/C およびオリジナル軽量モデル）、**Real-ESRGAN AnimeVideo v3**（2×/3×/4×）、**xBRZ**（2×/3×/4×）、**AMD FSR 1.0**（EASU + RCAS の 2 ステージ）、**Deband**、**SharpBilinear**、**Lanczos3**、**Scale2x**、ならびに組み込み HLSL スムーズ拡大・シャープ化・従来の Magpie Anime4K 構成を収録しています。
- **Real-ESRGAN `SRVGGNetCompact`**（[`realesr_compact.rs`](../../Source/Manager/shinki-emu-filter/src/effects/realesr_compact.rs)）：`<データディレクトリ>/effects/models/realesr-animevideov3-x<scale>.shinki-srvgg` の重みファイル（マジック `SHINKISRVGG\0`、64 特徴チャンネル × 16 残差ブロック、FP16/FP32 対応、内蔵ペイロード SHA-256 検証付き）を読み込み、256×256 タイル＋18 ピクセルの halo 境界で純 WGSL 推論を行います。2× または 3× が要求され、4× 公式重みのみが存在する場合は、4× 推論の後に `Lanczos3` スケーリングを自動連結します。
- **Magpie Format 4 HLSL コンパイルチェーン**（[`format4.rs`](../../Source/Manager/shinki-emu-filter/src/effects/format4.rs)、[`compiler.rs`](../../Source/Manager/shinki-emu-filter/src/effects/compiler.rs)）：Magpie Format 4 のコメントヘッダーとパラメーターを解析したうえで、`hassle-rs` 経由で外部 DXC（`cs_6_6`、`-spirv -fspv-target-env=vulkan1.1 -fvk-use-dx-layout -HV 2021`）を呼び出して SPIR-V へコンパイルし、`wgpu::naga` で解析・検証・WGSL 変換します。このバックエンドは `wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES` と利用可能な DXC（`SHINKI_EMU_DXC_PATH` で指定可能）を要求します。

#### GPU バックエンド選択・ウォッチドッグ・性能オーバーレイ

- **バックエンド選択と起動クラッシュ保護ウォッチドッグ**（[`graphics_backend.rs`](../../Source/Manager/shinki-emu-manager/src/graphics_backend.rs)）：
  - プラットフォーム別の選択肢：Windows は `auto`（既定はフォールバック付き DX12）/ `dx12` / `vulkan`、Linux は `auto`（既定はフォールバック付き Vulkan）/ `vulkan` / `gl`、Android は `auto` / `vulkan`、OpenHarmony は `auto` / `software`、macOS / iOS は `auto`（Metal）のみ。環境変数 `WGPU_BACKEND` が設定されている場合、永続化済みのバックエンド設定はスキップされます。
  - **クラッシュ保護ウォッチドッグ**：`auto` 以外のバックエンドが選択されている場合、起動時に SQLite の `app_state` へ `graphics.pending_backend` を書き込み、初回フレームの表示が成功して初めてクリアします。グラフィックス初期化中にプロセスがクラッシュすると、次回起動時に残留した `graphics.pending_backend` を検出し、`graphics.backend` を自動で `auto` にリセットして復旧通知を表示します。
- **フィルター性能オーバーレイ**（[`filter_perf.rs`](../../Source/Manager/shinki-emu-filter/src/filter_perf.rs)）：セッション／出力世代／解像度ごとに 120 フレームの移動ウィンドウで各ステージの CPU エンコード時間とフレーム間隔を集計します。デバイスが `wgpu::Features::TIMESTAMP_QUERY` に対応し、有効なタイムスタンプ周期を持つ場合は、4 スロットの非同期リードバックプールを自動有効化して各ステージの実 GPU 実行時間（ミリ秒）を計測します。

---

### 4. ストア・メタデータ・リアルタイム翻訳プロバイダー（`Source/Providers/*`）

#### コンパイル時ストアプラグイン（`shinki-emu-store`）

- すべてのストア実装は `shinki-emu-store` の非同期 trait と `SecretStore` 資格情報ストア契約に準拠します。パスワードや Cookie は `Zeroizing` でラップし、意図的に `Debug` を実装しないことで診断ログへの資格情報漏洩を防いでいます。
- Manager の [`Cargo.toml`](../../Source/Manager/shinki-emu-manager/Cargo.toml) は既定で `store-steam`、`store-dlsite`、`store-dmm` の 3 つの Cargo feature を有効にしており、`--no-default-features --features store-steam` のように必要に応じて絞り込めます。
- ストアを追加する手順：`Source/Providers/` に `shinki-emu-store` の trait を実装するクレートを追加 → `shinki-emu-manager/Cargo.toml` に任意依存関係と feature を登録 → `Source/Manager/shinki-emu-manager/src/manager_app/store.rs` にインスタンスを登録します。Web ベースのサインインフローは `LoginKind::Web(&WebLogin)` を通じてホスト内蔵のシステム WebView（Windows WebView2 / macOS・iOS WKWebView / Linux WebKitGTK / Android WebView）に接続します。

#### メタデータとスナップショット同期（`shinki-emu-metadata`）

- `MetadataSyncClient`（[`sync.rs`](../../Source/Providers/shinki-emu-metadata/src/sync.rs)）は既定で `https://project-shinkirou.github.io/data/shinkiemu/v1/` から `If-None-Match` / `ETag` を用いて `index.json` および宣言済みインデックスファイルを差分取得し、各ファイルのサイズ上限（1 ファイル ≤ 8 MiB）と SHA-256 を検証します。
- 公式[コアカタログ](https://project-shinkirou.github.io/data/shinkiemu/v3/cores.json)は v3 です。ネイティブ ZIP のマニフェストは引き続き `shinki.emu.core_package.v2` です。読み込みには対象プラットフォームと CoreKit ABI v4 の一致も必要です。
- 作品を識別したあとは、VNDB / Bangumi / NextMoe クライアント経由でタイトル、リリース情報、カバー画像を取得し、ローカルキャッシュに保存できます。

#### リアルタイム LLM 翻訳と Luau テキスト拡張（`shinki-emu-translation` & `text_service.rs`）

- `shinki-emu-translation` は **OpenAI**（Chat Completions 等のプロトコルに対応）、**Anthropic**、**Google Gemini** の 3 種の HTTP API を実装します。URL 検証では原則として `https://` を必須とし、平文の `http://` はローカルループバックアドレス（`localhost`、`127.0.0.1`、`[::1]`）のみ許可します。1 回のレスポンス上限は 1 MiB です。
- `TranslationSessionCache`（[`cache.rs`](../../Source/Providers/shinki-emu-translation/src/cache.rs)）は**純メモリ上で動作し、1 回のプレイセッションごとに隔離された FIFO キャッシュ**（既定上限 128 件 / 256,000 文字）です。ディスクへの永続化やセッションをまたいだ引き継ぎは行わず、ゲーム終了時やコンテキスト無効化（ロード／巻き戻し）時に自動破棄されます。
- Manager 側の [`text_service.rs`](../../Source/Manager/shinki-emu-manager/src/text_service.rs) にある `TextReplacementBridge` は、専用の名前付きスレッド `shinki-extensions-luau`（1 スレッド Tokio ランタイム＋64 MiB メモリ上限の Luau VM）上で、ユーザーが有効化したローカル Luau テキスト拡張と `AsyncTranslationService` を順次実行します。コア側には ABI v4 の同期 `HostServices.text` コールバックと非ブロッキング `AsyncTextServiceV1` サービステーブルの双方を公開します。

---

### 5. コア配布とホストロード（`shinki-emu-core-distribution` & `shinki-emu-core-host`）

#### v2 コアパッケージ検証とインストール元の分離

`shinki-emu-core-distribution` は各独立コア ZIP の検証とステージングを担当します（[`core_package_v2.rs`](../../Source/Manager/shinki-emu-core-distribution/src/core_package_v2.rs)）。

- `core.json`（`shinki.emu.core_package.v2`）に含まれる `plugin_id`、ABI フィンガープリント、コンパイル時の `SHINKI_EMU_BUILD_TARGET` と完全一致する `runtime.target`、[`build/engine-families.toml`](../../build/engine-families.toml) に存在する 1 つ以上の既知系統実装、アーカイブ項目数（`< 8192`）、および展開後合計サイズ（`≤ 2 GiB`）を検証し、全ペイロードファイルの SHA-256 を 1 つずつ照合します（自社開発コアでは 40 桁小文字 16 進の `source-commit.txt` もあわせて検証）。
- 検証完了後、コアディレクトリ内にホスト専用の `install-receipt.json`（`shinki.emu.core_install.v1`）を書き込み、インストール元（`Local` / `Official` / `ThirdParty(url)`）を紐付けます。これによりローカル導入パッケージが公式ソースになりすますのを防ぎ、ソースの切り替えやローカル導入分の上書き時にはユーザーの明示的同意（`ReplacementConsent`）を求めます。

#### `.pending/.promotion` アトミックインストールログ

一度プロセスへロードされた動的ライブラリは、実行中にその場で安全に上書きできません（Windows ではファイルハンドル自体がロックされます）。そのため次の仕組みを採用しています。

1. インストール、更新、またはアンインストールの要求を受けると、まず `cores/.pending/` 配下に一時ディレクトリ（`.partial-*`）を作成して展開・検証を行い、適用待ちディレクトリまたは `<stem>.remove` マーカーとして配置します。**稼働中のロード済みコアには一切触れません。**
2. 次回 Manager を起動した際、owner がコアライブラリを読み込む前に `promote` 処理を実行します。`cores/.pending/.promotion` ディレクトリのトランザクションログを用いて旧コアをバックアップスロットへ退避し、新コアを `cores/<stem>/` へアトミックにリネームしたあと、ログディレクトリをアトミックに削除します。
3. 切り替え途中で電源断やクラッシュが発生した場合でも、次回起動時に残留した `.promotion` ログを検出して `recover_promotion` による復旧またはロールバックを自動実行します。ログが未整理の間は新規のインストールや削除要求を拒否します。

#### ゼロプローブスキャンと遅延 Owner スレッドアクティベーション

- **スキャン段階でのネイティブ呼び出しゼロ**：Manager の起動、ライブラリスキャン、コア一覧の閲覧において、`manager_app/recognition.rs` は検証済みの `core.json` と読み取り専用 `shinki-emu-probe` の結果だけを参照します。**動的ライブラリのロードや `shinki_emu_query` の呼び出しは一切行いません。**
- **遅延アクティベーション**：ユーザーが明示的に 4 種類の操作（`ConfigureGame`、`Defaults`、`Diagnose`、`Launch`）のいずれかを実行したときに初めて、Manager は専用のネイティブ owner スレッド（スタック予算 `FAMILY_OWNER_STACK_BYTES = 8 MiB`）へアクティベーションコマンドをディスパッチします。
- **ホストロードとマルチコア選択**（`shinki-emu-core-host`）：`LoadedFamilyPlugin` が `dlopen`（またはモバイル署名バンドル内でのバインディング）、バージョンおよび関数テーブルの検証、任意の `shinki.emu.multi_core` v1 ネゴシエーション（論理 `plugin_id` またはゲームパスに応じた `CoreApi` テーブル選択）、ならびにスレッドローカル再入防止診断ブリッジの接続を担い、通常の ABI 呼び出しをすべて owner スレッド上で直列実行します。

---

## 次のステップ

- エンジンコアを新規作成または移植したい場合は、[コア開発・エンジン移植ガイド](core-development.md)および[コア ABI と SDK](core-abi.md)へ進んでください。
- 翻訳パッチやリソースパッチを作成したい場合は、[Luau パッチ作成とサンドボックス API ガイド](patch-authoring.md)を参照してください。
- ビルド引数、CLI オプション、環境変数を確認したい場合は、[CLI・環境変数リファレンス](cli-reference.md)および[ソースからのビルド](build-and-release.md)を参照してください。

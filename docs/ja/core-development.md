---
title: コア開発・エンジン移植ガイド
description: ShinkiEMU CoreKit を用いて独立 C ABI v3 コアをゼロから実装する方法、および既存のオープンソース・ビジュアルノベルエンジンを ShinkiEMU エコシステムへ統合・公開するための完全エンジニアリングガイド。
---

# コア開発・エンジン移植ガイド

ShinkiEMU のエンジンコアはすべて独立したリポジトリで開発・テスト・パッケージングされ、公開されている [ShinkiEMU CoreKit](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit) が提供する **C ABI v3**（`shinki.emu.native.c.v3`）経由で Manager に接続します。Manager のコードを変更しなくても、デスクトップ版と Android 版ではローカル ZIP の読み込みやオンラインカタログを通じてそのまま動作させられます。

着手する前に、目的が次のどちらのパスに該当するか確認してください。

- **パス A（自社／新規コアのゼロからの開発）**：既存のクロスプラットフォームなオープンソース実装が存在しないエンジン向けに、独立コアをゼロから実装する場合（Rust + `shinki-emu-sdk` を推奨）。対応するワークフロースキルは [shinkiemu-new-core](../../.agents/skills/shinkiemu-new-core/SKILL.md) です。
- **パス B（既存オープンソースエンジンの移植・統合）**：コミュニティにすでに存在する Rust / C / C++ / Python 等のオープンソースエンジンを C ABI v3 へ適合させる場合。対応するワークフロースキルは [shinkiemu-integrate-existing-core](../../.agents/skills/shinkiemu-integrate-existing-core/SKILL.md) および [shinkiemu-upstream](../../.agents/skills/shinkiemu-upstream/SKILL.md) です。

ABI の詳細なセマンティクスとメモリ所有権規約については、[コア ABI と SDK](core-abi.md)もあわせて参照してください。

## 仕組みを共有し、動作の判断はコアに残す

ヘルパーを追加する前に、プロジェクトが固定した [CoreKit SDK](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit/tree/main/Source/SDK/shinki-emu-sdk) と [RoukakuEngine](https://github.com/Project-Shinkirou/RoukakuEngine/tree/main/Engine/Source/Runtime) を確認してください。リンク先は上流のソースです。利用可能な機能はビルドに使うリビジョンで確認します。

- **ホストと SDK**。デバイスやウィンドウへのアクセス、入力の受け取り、PCM 出力、フレームの提出には、ネゴシエーション済みのホストサービスを使います。時間の単位変換、入力の正規化、フォントの組版とラスタライズ、描画、テクスチャ、リソースの読み込み、メディア処理には SDK と RoukakuEngine の既存機能を優先します。高頻度のループはコア内で処理し、PCM バッファ、フレーム、コマンド列をまとめて ABI に渡します。これらの用途に ABI の追加は不要です。
- **エンジンの動作**。時計は経過時間を測ります。音声再生中に決定ボタンを押したときに全文を表示するか、待ち時間を飛ばすか、スクリプトを進めるかはコアが決めます。文字の逐次表示、選択肢、物語の進行、待機、スケジューリングの規則は各エンジンに残します。RoukakuVN は独立させ、こうした判断に関わらない基盤だけを共有します。
- **エンジン系列**。スクリプトの構造と挙動から VM を識別します。LNK や AFS といったコンテナだけでは世代を判定できません。KID では一つのコアに SC3 と BIP の独立した VM を置けます。内部処理を共有する前に、オペランドのビット幅、オーバーフロー、書き戻し、外部から観測できるタイミングを確認します。プログラムカウンタ、コールスタック、レジスタ、乱数列、セーブの仕様は各 VM が管理します。例えば比較演算を共有しても、分岐先の解決やフラグの書き込みは個別に扱えます。

独立したエンジンが同じ安定した契約を実際に必要とする場合に限り、SDK のオプション機能を提案してください。利用箇所、失敗時とキャンセル時の挙動、各プラットフォームの対応状況、WebAssembly の代替経路を記録します。デフォルトで無効な Cargo feature に分け、既定の依存関係を増やさずにネイティブ環境と WebAssembly の両方で動く経路を用意します。Rust 以外のコアが使うホスト契約を維持します。

---

## パス A：ShinkiEMU CoreKit を用いた独立コアのゼロからの開発

リポジトリには最小構成の実行可能な学習用コア [`Source/Examples/shinki-emu-tilefix`](../../Source/Examples/shinki-emu-tilefix/) が同梱されています（独自の 12 バイト `TILE v1` 市松模様ファイルを解析し、スペースキーでの色反転と一時停止拡張に対応）。以下、標準的な Rust コアの骨格をファイル単位で解説します。

### 1. `Cargo.toml` の構成

[`Source/Examples/shinki-emu-tilefix/Cargo.toml`](../../Source/Examples/shinki-emu-tilefix/Cargo.toml) を参考にしてください。

```toml
[package]
name = "shinki-emu-tilefix"
version = "0.1.0"
edition = "2024"
license = "MIT OR Apache-2.0"

[lib]
crate-type = ["rlib", "cdylib"]

[features]
dynamic-plugin-export = []

[dependencies]
shinki-emu-abi = { git = "https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit", rev = "<pin-rev>" }
shinki-emu-sdk = { git = "https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit", rev = "<pin-rev>", default-features = false, features = ["runtime"] }

[build-dependencies]
shinki-emu-build = { git = "https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit", rev = "<pin-rev>" }
```

ポイント：

- `rlib`（単体テストや静的統合用）と `cdylib`（`.dll`/`.so`/`.dylib` の動的コア生成用）の両方を宣言します。
- `shinki-emu-abi`、`shinki-emu-sdk`、`shinki-emu-build` は **CoreKit の同一コミット**に固定し、対象 Manager の CoreKit バージョンと ABI v3 互換性を保ちます。
- グローバル C シンボル `shinki_emu_query` のエクスポート有無を `dynamic-plugin-export` feature で切り替え、将来複数のコアを静的リンクした際にシンボル衝突が起きないようにします。

### 2. `build.rs` でビルドマニフェストを出力する

[`Source/Examples/shinki-emu-tilefix/build.rs`](../../Source/Examples/shinki-emu-tilefix/build.rs) を参考にしてください。

```rust
use shinki_emu_build::{BuildAsset, CoreBuildManifest, write_core_build_manifest};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    for input in ["HOST", "TARGET", "PROFILE"] {
        println!("cargo:rerun-if-env-changed={input}");
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()?;
    let id = "shinki.example.tilefix";
    let mut manifest = CoreBuildManifest::new(id, "rust-cdylib")?;
    for file in ["LICENSE-MIT", "LICENSE-APACHE"] {
        println!("cargo:rerun-if-changed=../../../{file}");
        manifest.licenses.push(BuildAsset {
            source: root.join(file),
            dest: format!("licenses/{id}/{file}"),
        });
    }
    write_core_build_manifest(&manifest)?;
    Ok(())
}
```

`write_core_build_manifest` はビルド時に対象アーキテクチャ、ライブラリ種別、同梱リソース、ライセンスファイルを記録し、CoreKit の `core-ci` パッケージングツールがそのまま v2 コア ZIP を組み立てられるようにします。

### 3. `src/lib.rs` で C ABI v3 エントリーポイントと FFI 境界を実装する

[`Source/Examples/shinki-emu-tilefix/src/lib.rs`](../../Source/Examples/shinki-emu-tilefix/src/lib.rs) を参考に、コアのエントリーポイントでは次の契約を厳守します。

1. **`shinki_emu_query` のエクスポート**：`output` が非 null であることを確認したうえで先に `null` を書き込み、`version == abi::ABI_VERSION`（現行は **`3`**）を検証します。バージョン不一致なら `abi::UNSUPPORTED` を返し、一致すれば静的 `abi::CoreApi` テーブルへのポインターを書き込みます。**`query` 内でファイル I/O、スレッド起動、グローバル logger の登録を行ってはいけません。**

```rust
#[cfg(feature = "dynamic-plugin-export")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn shinki_emu_query(
    version: u32,
    output: *mut *const abi::CoreApi,
) -> abi::Status {
    if output.is_null() {
        return abi::INVALID_ARGUMENT;
    }
    unsafe { output.write(std::ptr::null()) };
    if version != abi::ABI_VERSION {
        return abi::UNSUPPORTED;
    }
    unsafe { output.write(&API) };
    abi::OK
}
```

2. **`catch_unwind` による FFI 境界保護**：すべてのコールバックを共通ラッパー関数 `boundary(error, || ...)` で囲んで `catch_unwind(AssertUnwindSafe(run))` を実行し、panic を `abi::PANICKED` ステータスコードと構造化 `abi::Error` に変換します。Rust のスタック巻き戻しが C ABI を越えてはなりません。
3. **`describe` で不変の静的メタデータを返す**：`family_id`、`plugin_id`、`version`、`formats`、`capabilities`（最低限 `abi::CAP_CPU_SURFACE` を含む）、`display_name`、`family_name`、設定フィールド定義テーブル、および `RenderExtentSupport` を埋めます。
4. **`probe` の借用ストレージ戦略**：ゲームの構造が見つからない場合は `abi::NO_MATCH` を返します（正常な結果であり、診断エラーは書き込まない）。動的に生成する `game_id` は `thread_local! { static GAME_ID: RefCell<String> }` に保持でき、ホストは次の通常呼び出しの前にコピーを完了することを保証します。
5. **`open` のリーク防止**：引数検証より先に `(*output).session = null_mut()` を実行します。`request.header.accepts::<abi::OpenRequest>()`、`request.host.header.accepts::<abi::HostServices>()`、`session_epoch != 0`、および設定項目を検証してからワーカースレッドを起動します。起動直後にキャンセル済みと判明した場合は直ちにスレッドを停止して `abi::CANCELLED` を返します。
6. **`cancel` と `close`**：`cancel` はホストから並行呼び出しされるため、ロックフリーまたは短時間ロックでフラグを立ててブロック中のワーカースレッドを起床させる必要があります。`close` は成否にかかわらずセッションハンドルを消費・解放し、戻る前にワーカースレッドの完全終了を待機します。

### 4. `src/session.rs` でワーカースレッド・CPU フレームリース・協調キャンセルを実装する

[`Source/Examples/shinki-emu-tilefix/src/session.rs`](../../Source/Examples/shinki-emu-tilefix/src/session.rs) を参考にしてください。

- **独立エンジンスレッドモデル**：C ABI v3 にはホスト駆動の `advance` コールバックがありません。コアは `open` 時に自前のワーカースレッドを起動して VM、クロック、描画、音声を管理します。ホストスレッドからの `input()` / `control()` は所有型コマンドを有界チャネル（例：`sync_channel(32)`）へ投入するだけで、VM を進めるのはワーカースレッドのみです。`state()` / `frame()` も公開済みスナップショットを読むだけに留めます。
- **不変 CPU フレームリース**：ワーカースレッドは 1 フレーム描画し終えるごとに不変の `Arc<Vec<u8>>` にまとめ、`generation` をインクリメントします。ホストが `frame(previous)` を呼び出した際の規約は次のとおりです。
  - 常に完全な `FrameIdentity { session_epoch, output_epoch, generation }` を設定します（`FRAME_PENDING` であっても実際の `session_epoch` と非ゼロの `output_epoch` が必須です。欠けているとホスト側の `FrameSurface::validate_cpu` が `STALE_CONTEXT` または `INVALID_ARGUMENT` で拒否します）。
  - `identity == previous` のときはリースを発行せず `FRAME_UNCHANGED` を返します。
  - 新しいフレームがある場合は `shinki_emu_sdk::native::lease_cpu(&published.pixels, &self.leases, |p| p.as_slice())` でゼロコピーの不変リースを発行します。未返却のリースが上限（3 個）に達していると `lease_cpu` は `None` を返すため、貸出中のバッファーを上書きせず `CAPACITY` または `FRAME_PENDING` を返します。
- **協調的 `CancellationService`**：`shinki_emu_sdk::native::ServiceContext` を介してローカルの `cancelled` フラグとホストの `host_cancel.is_cancelled` コールバックを同時に監視します。`Session::cancel()` はフラグを立てたうえでコマンドチャネルへ `Command::Wake` を送り、`recv_timeout` を即座に中断します。

### 5. 必要に応じてオプション ABI 拡張を実装する

| 拡張 / 機能 | ネゴシエーション方法 | 用途と実装上の要点 |
|---|---|---|
| **`SessionPauseV1`** | `extension("shinki.emu.session_pause", 1)` | Manager メニュー表示時やモバイルでのバックグラウンド遷移に伴う一時停止・再開に応答します。`tilefix` に完全な実装例があります（`paused <= 1` を検証すること）。 |
| **`GpuSceneServiceV1/V2/V3`** | `OpenRequest.header.size` が `OpenRequestGpuV1` を含むか確認 | ホストの WGPU デバイスを借りて `SceneCommand` を送信します（`shinki_emu_sdk::gpu_scene::SceneOutput` を利用）。旧ホストや headless 環境では自動的に CPU フレームリースへフォールバックします。 |
| **`AsyncTextServiceV1`** | `capabilities` に `CAP_TEXT_HOOK \| CAP_ASYNC_TEXT` を宣言＋`OpenRequestTextV1` | 非ブロッキングのリアルタイム翻訳および Luau テキスト拡張を統合します。翻訳応答待ちの間もアニメーションや音声を止めません。 |
| **`PatchTransformV1`** | `extension("shinki.emu.patch_transform", 1)` | サンドボックス化 Luau パッチの `ctx.transform(op, buf, args)` にエンジン固有のネイティブ変換を提供します。受け渡すのはバイト列と JSON のみで、ファイルパスには触れません。 |
| **`ConfigPathsV1`** | `extension("shinki.emu.config_paths", 1)` | コアの文字列パス設定項目に拡張子フィルターを宣言し、ユーザーが選択したファイルを owner スレッド上で読み取り専用検証します。 |
| **`AndroidContextV1`** | `extension("shinki.emu.android_context", 1)` | Android 動的コア専用。`initialize` より前に `JavaVM*` とプロセス生存期間中有効な Application の JNI グローバル参照を受け取ります（`Activity` やスレッド固有の `JNIEnv*` は渡されません）。 |
| **`OpenRequestDirectoriesV1`** | `OpenRequest.header.size` が拡張ヘッダーを含むか確認 | OpenHarmony 専用。Ability の `cacheDir`（一時デコード用）と `filesDir`（永続データ用）を受け取ります。コアは `open` 実行中にパス文字列を自前でコピーする必要があります。 |

### 6. ビルド・ヘッドレスリプレイ検証・ローカルパッケージ導入

#### ステップ 1：動的コアをビルドする

```sh
cargo build --locked --release -p shinki-emu-tilefix --features dynamic-plugin-export
```

ビルド成果物は `target/release/shinki_emu_tilefix.dll`（Windows）、`libshinki_emu_tilefix.so`（Linux）、または `libshinki_emu_tilefix.dylib`（macOS）に出力されます。

#### ステップ 2：`shinki-emu-headless` と `replay.json` で実フレーム描画と入力リプレイを検証する

まず 12 バイトの有効な `tilefix.dat` フィクスチャ（マジック `TILE` ＋バージョン `1` ＋リトルエンディアン幅・高さ `64×64` ＋ RGB カラー）を生成し、[`Source/Examples/shinki-emu-tilefix/replay.json`](../../Source/Examples/shinki-emu-tilefix/replay.json) を使ってヘッドレス検証を実行します。

```json
[
  {"schema":"roukaku.user_input_sequence.v1","session":"tilefix","sequence":1,"tick":1,"event":{"type":"checkpoint","id":"initial"}},
  {"schema":"roukaku.user_input_sequence.v1","session":"tilefix","sequence":2,"tick":10,"event":{"type":"keyboard","physical_key":"Space","logical_key":" ","state":"pressed","repeat":false}},
  {"schema":"roukaku.user_input_sequence.v1","session":"tilefix","sequence":3,"tick":11,"event":{"type":"keyboard","physical_key":"Space","logical_key":" ","state":"released","repeat":false}},
  {"schema":"roukaku.user_input_sequence.v1","session":"tilefix","sequence":4,"tick":30,"event":{"type":"checkpoint","id":"after-space"}}
]
```

```sh
cargo run --locked -p shinki-emu-headless -- run \
  --core target/release/shinki_emu_tilefix.dll \
  --game-dir .work/tilefix-fixture \
  --script Source/Examples/shinki-emu-tilefix/replay.json \
  --frames 60 \
  --output .work/tilefix-run
```

実行に成功すると、`.work/tilefix-run/` 配下に `initial.png`、`after-space.png`（スペースキー押下後に市松模様の色が反転した画像）、およびピクセルハッシュを記録した `run.json` が出力されます。

#### ステップ 3：v2 コア ZIP にパッケージングして Manager へローカル導入する

デスクトップ版と Android 版における標準 v2 コア ZIP の構成は次のとおりです（詳細は [CoreKit 自己記述型コアパッケージ仕様](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit/blob/main/tools/core-ci/README.md#self-describing-core-packages)を参照してください）。

```text
core.json                        # schema = "shinki.emu.core_package.v2"
source-commit.txt                # 40 桁小文字 16 進コミットハッシュ（公式自社コアのみ必須）
shinki_emu_<core>.dll            # または libshinki_emu_<core>.so / .dylib
Resources/                       # 任意：コア同梱リソース
licenses/<plugin_id>/...         # 完全なライセンスおよびサードパーティー表記
```

最小構成の `core.json`（`shinki.emu.core_package.v2`）の例：

```json
{
  "schema": "shinki.emu.core_package.v2",
  "plugin_id": "community.example.mycore",
  "library": "shinki_emu_mycore.dll",
  "version": "0.1.0",
  "abi": "shinki.emu.native.c.v3",
  "runtime": {
    "display_name": "My Example Core",
    "target": "x86_64-pc-windows-msvc",
    "android_context": "optional",
    "implementations": [
      { "plugin_id": "community.example.mycore", "family_id": "fvp" }
    ]
  },
  "files": [
    { "path": "shinki_emu_mycore.dll", "sha256": "<64-hex>" },
    { "path": "licenses/community.example.mycore/LICENSE", "sha256": "<64-hex>" }
  ]
}
```

> [!IMPORTANT]
> 1. `runtime.implementations` 内の `family_id` は Manager の [`build/engine-families.toml`](../../build/engine-families.toml) に登録済みである必要があります。未登録の場合、Manager は `SHINKI_EMU_CORE_PACKAGE_UNKNOWN_FAMILY` でインストールを拒否します。まったく新しいエンジン系統のコアを開発する場合は、先に Manager 側へエンジン系統の登録と読み取り専用識別ルールを提出してください（[システムアーキテクチャガイド → 新しいエンジン系統識別器の追加手順](architecture.md#新しいエンジン系統識別器の追加手順)を参照）。
> 2. [`Source/Examples/shinki-emu-tilefix/core.toml`](../../Source/Examples/shinki-emu-tilefix/core.toml) は一時的なローカル実験専用です。`shinki.example.tilefix` を本番用の `build/cores.toml` や Manager に登録しないでください。

Manager を起動し、**コア → ファイルからインストール…** から作成した ZIP を選択して Manager を再起動すれば、実際のゲームディレクトリを対象に設定・診断・起動検証を行えます。

---

## パス B：既存オープンソースエンジンの移植・統合

対象エンジンに成熟したオープンソース実装（`rfvp`、`siglus_rs`、`art3m1s-core`、`impacto`、`renpy`、`cmvs-rs`、`CrySirror` 等）がすでにある場合は、「最小限の侵襲・明確な責務分離・上流の尊重」を基本方針として統合します。

### 1. 独立アダプターリポジトリ vs 組織 Fork

- **独立アダプターリポジトリを優先する**：上流が安定した公開ライブラリ API（Rust クレートや C/C++ ライブラリ）を提供している場合は、独立した新規リポジトリを作成して上流の特定コミットに依存し、アダプター側には CoreKit のグルーコード、スレッドブリッジ、パッケージングワークフローだけを配置します。
- **Fork が不可避な場合のブランチ規約**：上流が実行ファイルのみを提供している、あるいは組み込みのために描画／音声／I/O の入口を変更する必要がある場合は、次の運用を徹底します。
  - 上流へ還元可能な汎用修正はクリーンな `main` / `master` 履歴上に保ち、**CoreKit グルーや ShinkiEMU 用 CI 設定を混在させない**。
  - ホスト適応コードとパッケージング設定は専用の適応ブランチ（通常は `shinki` または具体的なトピックブランチ）に隔離し、不可避な分岐の理由を `MODIFICATIONS.md` に正確に記載する。
  - 定期的に上流コミットへ追従し、上流へ PR 還元できる汎用修正を洗い出す。

### 2. リポジトリ間の課題・変更帰属マトリクス

リポジトリ規約 [`.agents/skills/shinkiemu-upstream/SKILL.md`](../../.agents/skills/shinkiemu-upstream/SKILL.md) に従い、性質の異なる変更を 1 つの PR に混ぜず、適切なリポジトリへ振り分けます。

| 変更の種別 | 帰属リポジトリ | 説明 |
|---|---|---|
| 汎用的なスクリプト解釈、リソース展開、描画不具合、原版セーブの修正 | **上流オリジナルプロジェクト** | まず単独の上流バイナリで再現確認を行い、上流の不具合であれば上流への還元を優先します。上流での議論を経ずに破壊的リファクタリングを行わないでください。 |
| CoreKit グルー、ホスト音声／フレーム／一時停止の適応、クロスプラットフォーム依存関係、v2 パッケージング | **独立コア供給元リポジトリ** | 各リポジトリ URL は [`build/core-producers.toml`](../../build/core-producers.toml) を参照してください。 |
| C ABI v3 プロトコル、拡張構造体、`shinki_emu.h`、共有 SDK／ビルダー | [`ShinkiEMU-CoreKit`](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit) | ABI 変更時は `cbindgen 0.29.2` で `shinki_emu.h` を同期再生成します。 |
| 84 系統の読み取り専用識別、コア優先順位、Manager UI／フィルター／ストア／パッチホスト | **`ShinkiEMU`（本リポジトリ）** | エンジンコアのランタイムコードは一切含みません。 |
| 作品別設定プリセット、互換性レポート、Luau パッチレシピ、コア公開インデックス | [`shinki-metadata`](https://github.com/Project-Shinkirou/shinki-metadata) | リリース指紋ごとに厳密に紐付けます。作品固有の特例判定を汎用エンジンスキャンロジックへハードコードしてはいけません。 |

### 3. セーブデータのセマンティクス・ライセンス順守・クレジット表記

- **原版セーブデータのセマンティクスを維持する**：可能な限り上流オリジナルエンジンまたは Windows 原版とセーブ形式・ディレクトリ構成の互換性を保ちます。原版ゲームのリソースファイルを書き換えたり破損させたりしてはなりません。作品固有のパラメーターは原版ファイルからの検出、またはリリース紐付け済みメタデータおよび Luau パッチから取得し、作品名や EXE 名によるハードコード許可リストは禁止します。
- **ライセンスおよびソースコード対応義務**：
  - 上流ライセンス、`THIRD_PARTY_NOTICES.md`、`MODIFICATIONS.md`、および同梱フォント・サードパーティー製ネイティブライブラリのライセンスをすべてパッケージへ同梱します。
  - **GPL / AGPL / LGPL / MPL 順守**：GPL-3.0 の自社コアは公開ソースコミットに紐付く 40 桁の `source-commit.txt` を同梱します。外部 Fork は `core.json` の `identity` で上流リポジトリ、参照種別・参照名、上流コミット、および適応リポジトリコミットを明示します。AGPL-3.0 コア（`ReMinori` 等）や GPL-2.0 コア（`impacto` 等）は独立パッケージとして厳密に配布境界を分離し、Manager や他コアへのライセンス汚染を防ぎます。
- **コントリビューターのクレジット保持**：原則として貢献者本人から上流へ PR を提出することを優先します。メンテナーが移植可能なコミットを代理転送する場合は `git cherry-pick -x` を優先し、元の Git Author と Committer の区別を保ったうえで、Co-author 表記および上流の AI 利用方針を確認します。署名や DCO 認証を偽造してはなりません。

### 4. 単一ライブラリによるマルチエンジン対応（`shinki.emu.multi_core` v1）

1 つのエンジンプロジェクトが複数のビジュアルノベル系統をまとめてサポートする場合（例：`CrySirror` が単一の動的ライブラリで 33 個の論理エンジンを提供）、数十個の別ライブラリに分割する必要はありません。以下の手順で統合します。

1. `CoreApi::extension` で拡張名 `"shinki.emu.multi_core"`、バージョン `1` に応答し、次の C テーブルを返します（レイアウト定義は [`Source/Manager/shinki-emu-core-host/src/family_loader.rs`](../../Source/Manager/shinki-emu-core-host/src/family_loader.rs) を参照）。

```c
typedef struct MultiCoreV1 {
    uint32_t size;
    ShinkiStatus (*select_game)(ShinkiBytes game_path, const ShinkiCoreApi **out_api, ShinkiError *out_error);
    ShinkiStatus (*select_plugin)(ShinkiBytes plugin_id, const ShinkiCoreApi **out_api, ShinkiError *out_error);
} MultiCoreV1;
```

2. `select_plugin` は渡された論理 `plugin_id`（例：`crysirror-qlie`）に対応するサブエンジンの常駐 `CoreApi` テーブルポインターを返します。`select_game` は論理 ID を指定しない直接パス呼び出し時のフォールバックに使用されます。
3. `core.json` の `runtime.implementations` にすべての論理実装（各項目に `plugin_id` と `family_id`）を `plugin_id` 順で列挙します。外側のパッケージ `plugin_id` はインストール単位を示すだけで、Manager で選択可能になるのは `implementations` に明記された論理 ID のみです。

---

## 3. 公式マニフェスト登録とリリース受け入れチェックリスト

コミュニティ製コアはローカル ZIP やサードパーティーコアソースでそのまま配布でき、**Manager リポジトリを変更する必要はありません**。Project-Shinkirou の公式ビルドマトリクスやモバイル向け署名組み込みフローに組み込む場合に限り、メンテナーが以下の 2 つのマニフェストを更新します。

### 1. `build/cores.toml`（`shinki.emu.build_cores.v2`）

[`build/cores.toml`](../../build/cores.toml) は、公式コアの対応ターゲット範囲とモバイルパッケージング方針を定義する単一マニフェストです。主なフィールドは次のとおりです。

```toml
[[cores]]
id = "rfvp"                              # 外側コアパッケージ ID（大文字・小文字を区別）
family_id = "fvp"                        # build/engine-families.toml のエンジン系統 ID
display_name = "RFVP"
family_name = "FVP"
license = "MPL-2.0"                      # SPDX ライセンス式
resources = []
licenses = []                            # ShinkiEMU リポジトリルートからのライセンス相対パス
adapter_licenses = ["LICENSE", "crates/shinki-emu-rfvp/MODIFICATIONS.md"] # コアリポジトリルートからのライセンス相対パス
supported_targets = [                    # 独立コア ZIP が対応する Rust ターゲット一覧
  "x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu",
  "aarch64-apple-darwin", "x86_64-apple-darwin",
  "aarch64-linux-android", "x86_64-linux-android"
]
ios_framework = true                     # 署名済み iOS Framework としての組み込み可否（任意で ios_resource_subdir）
# ohos_hap = { library = "libshinki_emu_core_musica.so", abis = ["arm64-v8a"] } # 任意：OHOS HAP 内蔵ライブラリ宣言
android_dynamic = { minimum_release = 4, requires_context = true } # Android 動的読み込みの下限リリース番号と AndroidContextV1 要否

# マルチエンジンコアは logical_cores に全論理サブコアを宣言（例：CrySirror）
# logical_cores = [{ id = "crysirror-qlie", family_id = "qlie", family_name = "QLIE" }, ...]

[cores.attribution]                      # サードパーティー適応 Fork では必須、自社コアでは省略
adapter_branch = "fix/sakura-font"       # 帰属表示に用いる適応ブランチ名
release_sequence = 4                     # 公式リリース連番
upstream_identity = { repo = "https://github.com/xmoezzz/rfvp", ref_kind = "tag", ref_name = "0.7.0", commit = "99435f22e94eaec27c0c1b9f22cc2a6b1910d7d1" }

[[cores.blocked]]                        # supported_targets に含めないマトリクスターゲットは実際のブロッカー理由を明記
target = "aarch64-unknown-linux-ohos"
reason = "..."
```

### 2. `build/core-producers.toml`

[`build/core-producers.toml`](../../build/core-producers.toml) は、各公式外部コアリポジトリの URL と審査済み公開コミット（さらに `kirikiroid2-web` / `krkr2` に必要な Android ホストブリッジコミット `host_commit`）を記録します。帰属表示とモバイル署名入力の検証にのみ使用され、**Manager の Cargo 依存グラフへコアを追加することはありません**。

### 3. コアリリース受け入れチェックリスト

ビルド通過やディレクトリ識別の成功は、リリース基準の達成を意味しません。コアを公開する前、あるいは公式コアインデックス PR を提出する前に、対応を宣言した各ターゲットプラットフォームで以下の全項目を確認してください。

- [ ] **ゼロプローブと遅延アクティベーション**：Manager を起動し、コア一覧を開いてゲームライブラリをスキャンした段階で、対象コアの動的ライブラリが**ロードされていないこと**（デバッガーのモジュール一覧または診断ログで確認）。
- [ ] **実作品での起動と連続フレーム描画**：実際に配布する v2 コア ZIP（`cargo test` だけではなく Manager へ導入した経路）で正規に入手した実ゲームを 1 本以上起動し、映像描画および日本語／中国語フォントの可読性を確認し、`shinki-emu-headless` または実機スクリーンショットで証跡を残すこと。
- [ ] **ネイティブ音声と同期**：実オーディオデバイス上で BGM、キャラクターボイス、効果音が途切れ・ノイズ・フリーズなく再生され、メディアクロックが安定して進行すること（`nullaudiodevice` はヘッドレスの自動ロジック回帰テスト専用であり、実音声検証の代替にはならない）。
- [ ] **一時停止・再開とライフサイクル**：Manager のオーバーレイメニュー表示、ウィンドウのフォーカス喪失／最小化、モバイル端末でのバックグラウンド遷移と復帰において、映像と音声が正しく一時停止し、シームレスに再開されること。
- [ ] **原版セーブとロードの永続性**：実際にセーブを行い、ゲームを終了し、再起動後にロードして進行状況・立ち絵・BGM・既読フラグが正確に復元され、かつ原版ゲームのリソースファイルが一切書き換えられていないこと。
- [ ] **同一プロセス内での終了と再起動**：Manager プロセスを終了せずにゲームを閉じて同じ作品を再度起動（および別の作品へ切り替えて起動）し、再ロード衝突、スレッドリーク、グローバル状態の残留、クラッシュが発生しないこと。
- [ ] **プロトコル順守と成果物検証**：`core.json` が Manager のインストール検証を通過すること、`licenses/` と `MODIFICATIONS.md` が揃っていること、自社コアに正確な 40 桁の `source-commit.txt` が含まれること、外部 Fork のコミットが該当公開リポジトリから参照可能であること、および未対応ターゲットの理由が `[[cores.blocked]]` に正確に記載されていること。

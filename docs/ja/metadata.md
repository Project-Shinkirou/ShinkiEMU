---
title: メタデータとパッチ投稿
description: ゲーム互換性レポートや Luau パッチレシピの投稿手順、メンテナー審査・Intake ワークフロー、および v1/v2/v3 スナップショット仕様を解説します。
---

# メタデータとパッチ投稿

[`Project-Shinkirou/shinki-metadata`](https://github.com/Project-Shinkirou/shinki-metadata) は、公式ポータルと ShinkiEMU Manager が共有する単一のメタデータソースであり、以下で公開されています。

- 互換性・パッチ・プリセットのスナップショット（v1）：`https://project-shinkirou.github.io/data/shinkiemu/v1/`
- 公式コア配布カタログ（v3）：`https://project-shinkirou.github.io/data/shinkiemu/v3/`

コミュニティの方は、`shinki-metadata` リポジトリの Issue フォームから互換性レポートや Luau パッチを安全に投稿できます。

## 1. ゲーム互換性レポートの提出

Manager の作品詳細画面にある **互換性** タブから **互換性を報告** をクリックすると入力値付きでフォームを開けます。直接 [`shinki-metadata` ゲーム互換性レポートフォーム](https://github.com/Project-Shinkirou/shinki-metadata/issues/new?template=compatibility.yml)を開くこともできます。初心者向けの `vID` / `rID` の調べ方は[コミュニティ参加ガイド](community-guide.md#方法-2ゲームの互換性レポートを提出する一番人気コード不要)をご覧ください。

1. **VNDB ID を確認する**：VNDB の作品ページ URL から `vID`（例：`v17`）、該当リリースのページ URL から `rID`（例：`r1234`）を取得します。日本語原版に有志の翻訳パッチを当てている場合は、土台となる日本語原版の `rID` を記入し、備考欄でパッチ内容を明記してください。
2. **正確なバージョンと環境を記入する**：Manager の **設定 → 情報** と **コア** 画面から正確な Manager バージョン（64 文字以内）、大文字・小文字を区別するコア ID（マルチエンジンコア `CrySirror` では `crysirror-qlie` など具体的な論理サブコア ID を記入）、コアバージョン（88 文字以内）を確認し、テストしたプラットフォーム、アーキテクチャ（`x86_64` / `aarch64`）、バリアント（PC は `desktop`、モバイルは `device` / `simulator`）を選択します。
3. **動作ステータスを選択する**（実機での確認結果に基づき、控えめに判断し誇張しないこと）：

| ステータス | 意味 |
|---|---|
| `perfect` | 映像・音声・動画・スクリプト・セーブ／ロードが最初から最後まで問題なく動作（短時間のヘッドレス検証では選択不可） |
| `completable` | 少なくとも 1 ルートのエンディングまで実機で到達でき、プレイに支障のない軽微な不具合のみ |
| `flawed` | 本編に入って進行できるが、体験に大きく影響する不具合がある（文字化け、欠字、描画崩れ、無音、クラッシュなど） |
| `boot_only` | ロゴ、ダイアログ、タイトルメニューまでしか起動できない、または開始後にゲームを進められない |
| `unplayable` | 起動しない、直後に強制終了する、または画面が真っ暗のままエラー終了する |

4. **簡潔な備考を書く（1024 文字以内）**：`Notes / reproduction` はスキーマ上の文字数上限（`MAX_NOTES_CHARS = 1024`）があります。版の判別根拠、実際に確認した進行範囲、確認できた不具合、特別な設定、未検証項目（音声やセーブ未確認など）を分かりやすく記載してください。

> [!CAUTION]
> レポートには商用ゲームの素材、スクリプト本文、復号鍵、セーブデータを絶対に添付しないでください。ビルド成功やエンジン認識だけでは互換性レポートの根拠になりません。

各レポートは完全な 6 つ組 `(vn_id, release_id, emulator, platform, architecture, variant)` をキーとして独立管理され、`shinki-metadata` リポジトリの `compatibility/entries/<vid>/<rid>/<plugin_id>/<platform>-<architecture>-<variant>.json` に格納されます。

## 2. Luau パッチの作成と投稿

サンドボックス API（`ctx.*`）の全仕様やローカルデバッグ手順は、[Luau パッチ作成とサンドボックス API ガイド](patch-authoring.md)およびリポジトリスキル [shinkiemu-patch](../../.agents/skills/shinkiemu-patch/SKILL.md) を参照してください。動作確認が済んだら、[`shinki-metadata` Luau パッチ投稿フォーム](https://github.com/Project-Shinkirou/shinki-metadata/issues/new?template=patch.yml)から審査へ提出します。

### 必須項目

- **基本情報**：安定した ASCII の `id`、セマンティックバージョン、`title` と `summary`（`zh-CN` と `en` は必須、`ja` は任意）、正確なコア ID、出典 URL、ライセンス、および該当する場合は配布許諾の根拠 URL。
- **リリース指紋の紐付け（`releases`）**：各エントリに具体的な VNDB `release_id`、`vn_id`、リリースタイトル、`edition`、ゲームバージョン、および元ファイルの指紋一覧（`path`、`size`、`sha256`）を紐付けます。Manager は書き込みトランザクションを開始する前に指紋を 1 つずつ照合します。
- **ダウンロードの明示宣言（`downloads`）**：スクリプトが `ctx.download(url, sha256, size)` を呼ぶ場合、許可するすべての HTTPS URL、64 桁小文字の SHA-256、およびバイトサイズ（1 B ～ 1 GiB）を `downloads` に明記する必要があります。空リストの場合はダウンロード不可です。リダイレクト先も HTTPS を維持する必要があり、`<game>/.shinki/patch/` にキャッシュされ、再利用前にも再検証されます。
- **サンドボックス境界**：スクリプトは統一のホストサンドボックス内で実行され、プロセス起動、任意のネットワーク通信、パス逸脱、シンボリックリンク、および「その場で上書き」での EXE 新規作成・改変が禁止されています。自動チェックはフィールドと Luau 構文のみを検証し、スクリプト実行や外部 URL へのアクセスは行いません。

> [!NOTE]
> ライセンス名を記入しただけでは配布許諾の証明にはなりません。第三者の翻訳テキストや素材を扱う場合は、明確な許諾根拠を提示してください。

## 3. メンテナー審査とスナップショット構造

### Intake レビューフロー

1. `write` / `maintain` / `admin` 権限を持つメンテナーが `Project-Shinkirou/shinki-metadata` で Issue を審査し、`compat:accepted` または `patch:accepted` ラベルを付与します。
2. 自動化ワークフローが信頼済みの `ShinkiEMU` `main` ブランチのツールを取得し、Issue 本文を純粋なデータとして処理したうえで、原文 SHA-256 と `updated_at` を記録し、通常の PR としてキー付きソースレコードと `intake/<issue>.json` を生成します（スクリプトは実行しません）。
3. 承認後に Issue 本文が編集された場合、ワークフローは自動で承認ラベルを外して候補 PR をクローズし、再審査を要求します。
4. メンテナーがキーとパス、スキーマ、参照先、配布許諾、および承認時の本文との一致を確認してからマージします。ローカルの `intake` コマンドは候補ファイルと `approval.json` を生成するだけで、承認や公開は行いません。

### コア配布カタログの自動化

独立コアのリリース後、`shinki-metadata` の提供元とランタイムの記録をレビューし、公開後に対象別の項目を確認します。

### スナップショット形式とバージョン互換

- 公式[コアカタログ](https://project-shinkirou.github.io/data/shinkiemu/v3/cores.json)は v3 です。ネイティブ ZIP のマニフェストは引き続き `shinki.emu.core_package.v2` です。読み込みには対象プラットフォームと CoreKit ABI v4 の一致も必要です。
- 公式 v3 インデックスには `core-titles.json` も含まれます。公開済みコアや候補の表示名を変更するには、shinki-metadata の `engines/core-titles.json` をパッケージ ID で編集します。Manager とポータルは表示にのみ使用します。旧スナップショットでは省略でき、インストール時は引き続きパッケージ内のランタイム名を検証します。
- **互換性インデックス**：`compatibility-v5.json` のコアバージョン欄は最大 88 バイト、Manager バージョン欄は 64 バイトです。旧 `compatibility.json`（v4）にはコアバージョンが 64 バイト以内のレコードのみ収録され、ソースエントリ自体は変更されません。
- **パッチカタログ**：`patches-v2.json`（`shinki.emu.patches.v2`）が `patches/entries/<id>.json` と審査済み `.luau` スクリプトを集約します。旧 Manager は引き続き `legacy/` から生成される v1 の `patches.json` と `patches/catalog.json` を読み込みます。
- **決定論的スナップショットと上限**：`index.json` に全インデックスファイルの SHA-256、サイズ、および `shinki-metadata` のソースコミットハッシュを記録します（1 ファイル 8 MiB 以下、合計 64 MiB 以下、最大 4096 ファイル）。

### 主な検証・ビルドコマンド

`ShinkiEMU` ルートディレクトリで実行します（`--root` を省略した場合、`SHINKI_EMU_METADATA_DIR` → `../shinki-metadata` → `.work/shinki-metadata` の順でメタデータリポジトリを探索します）。

```sh
cargo xtask metadata schema --out ../shinki-metadata/schema
cargo xtask metadata validate --root ../shinki-metadata
cargo xtask metadata build --root ../shinki-metadata --out .work/metadata-snapshot
cargo xtask metadata build-runtime --root ../shinki-metadata --out .work/metadata-runtime-v2
cargo xtask metadata resolve-core --root ../shinki-metadata --plugin-id rfvp --platform windows-x86_64 --abi shinki.emu.native.c.v4
cargo xtask metadata intake --kind compatibility --event event.json --out .work/compat-candidate
cargo xtask metadata intake --kind patch --event event.json --out .work/patch-candidate
```

スキーマは Rust DTO から `shinki-metadata/schema/` へ自動出力されるため、手動で別スキーマを管理しないでください。`build`、`build-runtime`、`intake` には未作成の出力ディレクトリを指定する必要があります。外部コアのバージョン規則は[リリース・メンテナー手順書](release-runbook.md#パッケージングとリリース)を参照してください。

## リリース別の設定ファイルをインストールする

メタデータを同期し、VNDB の作品とリリースを正しく関連付けて、対応するコアを選択します。「ファイルパッチ」でゲームを選びます。v3 のインデックスに該当する `resources/<vid>/<rid>/<論理コア>/config.toml` があれば、「設定ファイルをインストール」で保存先と SHA-256 を確認できます。ネイティブ版は同期済みのキャッシュからオフラインで読み込み、サイズ、ハッシュ、TOML 形式を検証してからゲームフォルダーに `config.toml` を新規作成します。既存ファイルは上書きしません。旧スナップショット、Web 版、完全一致しない場合には表示されません。設定ファイルのライセンスは CC0-1.0 です。

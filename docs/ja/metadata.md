---
title: メタデータとパッチ投稿
description: 互換性レポートおよび Luau パッチの投稿手順と、メンテナー審査・スナップショット生成仕様。
---

# メタデータとパッチ投稿

[`Project-Shinkirou/shinki-metadata`](https://github.com/Project-Shinkirou/shinki-metadata) は公式ポータルと ShinkiEMU Manager が共有する単一メタデータソース（`https://project-shinkirou.github.io/data/shinkiemu/v1/`）です。互換性レポートと Luau パッチは `shinki-metadata` リポジトリの GitHub フォームから提出できます。

## 1. 互換性レポートの提出

[`shinki-metadata` 互換性レポートフォーム](https://github.com/Project-Shinkirou/shinki-metadata/issues/new?template=compatibility.yml)に実測結果を記入します：

1. **VNDB ID の確認**：作品 URL から `vID`（例 `v17`）、対象リリース URL から `rID`（例 `r1234`）を取得します。
2. **正確な環境情報**：Manager バージョン（**設定 → バージョン情報**）、大文字・小文字を区別する正確なコア ID とバージョン（**コア**画面）、OS・CPU アーキテクチャ（`x86_64` / `aarch64`）・区分（`desktop` / `device` / `simulator`）を指定します。
3. **動作ステータス**：

| ステータス | 意味 |
|---|---|
| `perfect` | 映像・音声・演出・セーブ／ロードすべて問題なく動作 |
| `completable` | 軽微な不具合はあるが最後までプレイ可能 |
| `flawed` | 一部プレイできるが大きな不具合がある |
| `boot_only` | タイトルやメニューまでのみ起動 |
| `unplayable` | 起動しない、または即座にクラッシュ |

> [!CAUTION]
> 商用素材、本文、鍵、セーブデータは絶対に添付しないでください。ビルド成功やエンジン認識だけでは互換性レポートになりません。

各レポートは 6 つ組 `(vn_id, release_id, emulator, platform, architecture, variant)` をキーに `shinki-metadata` の `compatibility/entries/<vid>/<rid>/<plugin_id>/<platform>-<architecture>-<variant>.json` へ格納されます。

## 2. Luau パッチの作成と投稿

[`shinki-metadata` Luau パッチ投稿フォーム](https://github.com/Project-Shinkirou/shinki-metadata/issues/new?template=patch.yml)を使用します（詳細は [shinkiemu-patch](../../.agents/skills/shinkiemu-patch/SKILL.md) 参照）。

- **基本メタデータ**：安定した ASCII `id`、SemVer、`title`/`summary`（`zh-CN` と `en` 必須、`ja` 任意）、コア ID、出典 URL、ライセンス、必要に応じた許諾 URL。
- **リリース指紋（`releases`）**：VNDB の `release_id`・`vn_id`・版情報と元ファイル指紋（`path`, `size`, `sha256`）を宣言します。適用前に Manager が一致確認を行います。
- **ダウンロード宣言（`downloads`）**：`ctx.download(url, sha256, size)` を使う場合、すべての HTTPS URL・64 桁小文字 SHA-256・サイズ（1 B ～ 1 GiB）を明示します。空リスト時は通信不可です。
- **サンドボックス制限**：プロセス起動、任意通信、パス逸脱、シンボリックリンク、EXE の追加・変更は禁止されています。投稿チェックでは構文検証のみ行いスクリプト実行や外部アクセスは行いません。

## 3. メンテナー審査とスナップショット仕様

- **Intake レビュー**：権限を持つメンテナーが `Project-Shinkirou/shinki-metadata` で `compat:accepted` / `patch:accepted` を付与すると、自動化ワークフローが信頼済みの `ShinkiEMU` `main` ツールを使って本文 SHA-256 と `updated_at` を記録したレビュー PR（`intake/<issue>.json` とデータ本体）を生成します。承認後に本文が編集された場合は自動でラベル解除・PR クローズされます。
- **投稿のマージ**：メンテナーがキーと保存先、スキーマ、参照、配布許諾、承認時の本文との一致を確認してから PR をマージします。ローカルの `intake` は候補ファイルと `approval.json` を生成するだけです。
- **コア配布カタログ**：コアリリース時に自動で `shinki-metadata` へ `engines/cores/<plugin_id>/<platform>/<version>.json` の PR が作成され、検証通過後にマージ・ポータルへ公開されます。
- **後方互換スナップショット**：個別のコアリポジトリからのリリースがある場合は `cores-v3.json` を生成し、新しい Manager はそれを優先します。旧 Manager 向けの `cores-v2.json` と `cores.json` には従来のモノレポのリリースだけを収録します。[公開順序](https://github.com/Project-Shinkirou/shinki-metadata/blob/main/README.md)も参照してください。`compatibility-v5.json` のコアバージョンは 88 バイトまで、Manager バージョンは 64 バイトまでです。旧 `compatibility.json` はコアの版が 64 バイト以下の記録のみ収録し、元の記録は変更しません。`patches-v2.json` と旧 `patches.json`／`patches/catalog.json` を並行して生成します。`index.json` に SHA-256、サイズ、`shinki-metadata` のソースコミットを記録します（ファイルごとに 8 MiB、合計 64 MiB、最大 4096 件）。

`ShinkiEMU` ルートで実行します（`--root` 省略時は `SHINKI_EMU_METADATA_DIR` → `../shinki-metadata` → `.work/shinki-metadata` の順で解決されます）：

```sh
cargo xtask metadata schema --out ../shinki-metadata/schema
cargo xtask metadata validate --root ../shinki-metadata
cargo xtask metadata build --root ../shinki-metadata --out .work/metadata-snapshot
cargo xtask metadata resolve-core --root ../shinki-metadata --plugin-id rfvp --platform windows-x86_64 --abi shinki.emu.native.c.v3
cargo xtask metadata intake --kind compatibility --event event.json --out .work/compat-candidate
cargo xtask metadata intake --kind patch --event event.json --out .work/patch-candidate
```

スキーマは Rust DTO から `shinki-metadata/schema/` に出力します。`validate`・`build`・`resolve-core` は `--root`（または環境変数 `SHINKI_EMU_METADATA_DIR`）を受け取り、`build` と `intake` には未作成の出力先を指定します。[外部コアのバージョン規則](release-runbook.md#パッケージングとリリース)も参照してください。

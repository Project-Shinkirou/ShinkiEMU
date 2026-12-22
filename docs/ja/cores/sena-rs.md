---
title: Sena
description: Sena（SoftPAL エンジン）コアのフォーマット、対応プラットフォーム、ネイティブ動作、セーブパス。
---

# Sena

`plugin_id: sena-rs` · エンジンファミリー: SoftPAL（`softpal`）

## 概要

| 項目 | 内容 |
| --- | --- |
| コア識別子 | `plugin_id: sena-rs` · 表示名 `Sena` · エンジンファミリー `softpal` |
| ソース・バージョン | 上流 [xmoezzz/sena-rs](https://github.com/xmoezzz/sena-rs/tree/5ea58b0a02bd591b0267c8b48b6969147c76ccd3) (`main` @ `5ea58b0a`) · [Project-Shinkirou/sena-rs](https://github.com/Project-Shinkirou/sena-rs/tree/97302d80689e60102f16628f3ef98a7f0b78fc97) (`shinki` @ `97302d80`, `release_sequence = 5`)。固定リビジョンは [`build/core-producers.toml`](../../../build/core-producers.toml) および [`build/cores.toml`](../../../build/cores.toml) を参照 |
| ライセンス | `MPL-2.0`（`LICENSE-MPL-2.0` および同梱フォント表記 [`MS-PGothic.txt`](../../licenses/sena-rs/MS-PGothic.txt) を保持） |
| デスクトップ | Windows x64、Linux x64、macOS（Apple Silicon / Intel） |
| Android | 未対応（`sena-rs` アダプターのビルドスクリプトが Android ターゲット未対応） |
| iOS | iOS Manager に署名済み Framework として同梱（単独コアパッケージ非対応） |
| OpenHarmony | 未対応（ネイティブの OpenHarmony ホストおよびコア適応は未実装） |

## フォーマット

SoftPAL は、`SCRIPT.SRC` のバイトコードを、`POINT.DAT` の分岐・呼び出し先、`FILE.DAT` のリソース名、`TEXT.DAT` のテキスト、`MEM.DAT` の初期データとあわせて解釈します。`Sv20` ヘッダーは 12 バイトで、明示的なエントリー PC を含みます。命令とデータは little-endian の word を使います。extcall の引数はネイティブのポップ順で取り出す必要があり、ドキュメント上の表示順で読み取ってはいけません。

## ネイティブ動作と制約

SoftPAL の VM、待機の意味論、ネイティブの描画・音声、セーブは fork が担当します。ネイティブのロードに成功したあとも、続けてセーブできる状態でなければなりません。アダプターは `text_language=jp/cn/tc` を提供し、多言語フィールドの選択では元の日本語の単一フィールドの動作を保ちます。フォントはネイティブのゲームパスまたは明示的なネイティブ設定から取得し、描画サイズは ABI v3 を通じて要求します。

起動時は作品名や実行ファイル名ではなく、実際の起動リソースと有効な `Sv20` エントリーポイントを確認します。これだけですべての SoftPAL 作品の互換性が確認できるわけではありません。未知の extcall や間接メモリアクセスは実行時の動作を確認する必要があります。

## セーブパス

番号付きセーブは `<game>/save/saveNNN.dat` に保存されます。リバースエンジニアリング資料では、メタデータの `SaveFolder` が番号付きセーブのディレクトリであり、`VmTask_WriteSystemDat` が `SaveFolder\\system.dat` を書くことを確認しています。そのため出荷レイアウトでは `<game>/save/system.dat` になります（`reverse/GAME_VM_RE.md:489-492`、`reverse/IDB_CHANGELOG.md:782-801`）。fork 固有の `system.ini`、`system_mem.bin`、`read_lines.bin`、`history/` は元エンジンが作らない状態なので、`<game>/save/sena_rs/` に残ります。

ビルドとリリースの状況は[コア一覧](https://project-shinkirou.github.io/ja/shinkiemu/cores/)、個々のリリースでの結果は[互換性レポート](https://project-shinkirou.github.io/ja/shinkiemu/compatibility/)を参照してください。[コア ABI](../core-abi.md)と[ユーザーガイド](../user-guide.md)もあわせて参照してください。

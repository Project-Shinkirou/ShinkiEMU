---
title: Shinki Lucifen
description: ShinkiEMU 自社開発 Lucifen コアのフォーマット識別、対応プラットフォーム、ネイティブ動作。
---

# Shinki Lucifen

`plugin_id: shinki.emu.lucifen` · エンジンファミリー: Lucifen（`lucifen`）

ShinkiEMU チームが独立したリポジトリで保守している自社開発コアです。ソースコードは [Project-Shinkirou/shinki-emu-lucifen](https://github.com/Project-Shinkirou/shinki-emu-lucifen) を参照してください。

## 概要

| 項目 | 内容 |
| --- | --- |
| コア識別子 | `plugin_id: shinki.emu.lucifen` · 表示名 `Shinki Lucifen` · エンジンファミリー `lucifen` |
| ソース・マニフェスト | 独立した自社リポジトリ [Project-Shinkirou/shinki-emu-lucifen](https://github.com/Project-Shinkirou/shinki-emu-lucifen)。ビルドとパッケージ宣言は [`build/cores.toml`](../../../build/cores.toml) を参照 |
| ライセンス | `GPL-3.0-only`（MPL-2.0 の Rust 依存クレートのソースは [`docs/licenses/shinki-emu-lucifen/SOURCE.md`](../../licenses/shinki-emu-lucifen/SOURCE.md)、LPK/ELG/SOB のフォーマット参照表記は [`THIRD_PARTY_NOTICES.md`](../../../THIRD_PARTY_NOTICES.md) を参照） |
| デスクトップ | Windows x64、Linux x64、macOS（Apple Silicon / Intel） |
| Android | `aarch64` / `x86_64`（単独の動的コア、`android_dynamic`: `minimum_release = "0.1.0"`、`requires_context = true`） |
| iOS | 未対応（署名済み iOS Framework なし） |
| OpenHarmony | OpenHarmony Manager に署名済み HAP ライブラリ `libshinki_emu_core_lucifen.so`（`arm64-v8a`）として同梱（単独コアパッケージの導入は非対応） |

## フォーマットと識別

Manager はゲームディレクトリをスキャンする際、ルート直下の `SCRIPT.LPK`（ファイル名の大文字・小文字は区別しない）を確認し、`LPK1` ヘッダー、標準の `SCRIPT` マスクフラグ、索引長の境界を検証します（識別フォーマット ID は `lucifen.lpk1-sob`）。

暗号化索引の完全な復号、`gameinit.sob` エントリーポイントスクリプト、およびその他の起動リソースの整合性は、選択したコアが起動時にさらに検証します。ディレクトリ識別の一致は構造に適合する LPK アーカイブが存在することを示すのみであり、個々の作品の全シナリオ分岐、メニュー、暗号化バリアントの互換性を保証するものではありません。市販のゲームファイルや翻訳リソースはユーザー自身で用意する必要があり、コアやパッチレシピには同梱されません。

## ネイティブ動作とヘッドレス実行

コアは C ABI 経由で動作して画面を出力します。ネイティブ描画は変更可能な CPU キャンバスに対して行い、`shinki_emu_sdk::native::lease_cpu` で不変のフレームスナップショットを公開してホストに引き渡します。ホストへ GPU シーンコマンドは送信しません（ホストの GPU シーンサービスは不使用）。

Windows で `shinki-emu-headless` を用いたオフラインテストやフレーム出力の受け入れ確認を行う際、`--audio-device nullaudiodevice` で SDK クロック駆動の無音オーディオ出力に切り替えられます。物理オーディオデバイスがなくてもセッションを安定して進められます。

## ライセンスと帰属表記

コアは `GPL-3.0-only` で公開されており、パッケージにはライセンス全文、同梱の Noto Sans JP / SC フォントのライセンス（SIL OFL）、および Rust 依存クレートのライセンス一覧 `licenses/rust-licenses.html` を添付します。使用している MPL-2.0 の Rust クレートの元アーカイブリンクは [`docs/licenses/shinki-emu-lucifen/SOURCE.md`](../../licenses/shinki-emu-lucifen/SOURCE.md) に、LPK/ELG/SOB フォーマットの参照元（GARbro および Lucifen-Tools の MIT 表記）は [`THIRD_PARTY_NOTICES.md`](../../../THIRD_PARTY_NOTICES.md) に記載しています。

ビルドとリリースの状況は[コア一覧](https://project-shinkirou.github.io/ja/shinkiemu/cores/)、個々のリリースでの結果は[互換性レポート](https://project-shinkirou.github.io/ja/shinkiemu/compatibility/)を参照してください。[コア ABI](../core-abi.md)と[ユーザーガイド](../user-guide.md)もあわせて参照してください。

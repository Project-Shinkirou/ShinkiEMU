---
title: Artemis / Art3m1s
description: Artemis / Art3m1s のフォーマット、対応プラットフォーム、ネイティブ動作、制約。
---

# Artemis / Art3m1s

`plugin_id: art3m1s-core` · エンジンファミリー: Artemis（`artemis`）

## 概要

| 項目 | 内容 |
| --- | --- |
| コア識別子 | `plugin_id: art3m1s-core` · 表示名 `Art3m1s` · エンジンファミリー `artemis` |
| ソース・バージョン | 上流 [Alphaly2K/art3m1s-core](https://github.com/Alphaly2K/art3m1s-core/tree/eead53799b3add392d8acd7a6f15a26e59147330) (`master` @ `eead5379`) · [Project-Shinkirou/art3m1s-core](https://github.com/Project-Shinkirou/art3m1s-core/tree/662ba51a248079b46b9175d4debf8cacd1781c30) (`shinki` @ `662ba51a`, `release_sequence = 17`)。固定リビジョンは [`build/core-producers.toml`](../../../build/core-producers.toml) および [`build/cores.toml`](../../../build/cores.toml) を参照 · このフォークは上流のタグのないスナップショットを使用します。 `snapshot-eead53799b3a-shinki-17` |
| ライセンス | `MPL-2.0`（`LICENSE`、`crates/shinki-emu-art3m1s-core/THIRD_PARTY_NOTICES.md`、`crates/shinki-emu-art3m1s-core/MODIFICATIONS.md`、`crates/pf8/LICENSE` を保持） |
| デスクトップ | Windows x64、Linux x64、macOS（Apple Silicon / Intel） |
| Android | `aarch64` / `x86_64`（単独の動的コア、`android_dynamic`: `minimum_release = 2`、`requires_context = true`） |
| iOS | 未対応（共有 FFmpeg の静的クロージャおよびネイティブビルドは未検証） |
| OpenHarmony | 未対応（ネイティブの OpenHarmony ホストおよびコア適応は未実装） |

## フォーマット

Artemis は `system.ini`、PFS（PF6/PF8）、ネイティブのシナリオ・tag・Lua リソースを読み込みます。標準の数字付きパッチボリューム `.pfs.000` から `.pfs.999` はベースパッケージを上書きし、有効なボリュームの中では番号の大きいものが優先されます。バックアップ用のサフィックスはパッチとして自動ではマウントされません。ネイティブのばらファイルとパッケージの優先順位はそのまま保たれます。

## ネイティブ動作と制約

コアはすべてのプラットフォームで Luau を使用し、Artemis 互換層で従来の Lua API を提供します。ネイティブのグラフィックスパスと FFmpeg も保持しています。Android の単独コアは、有効化時に `shinki.emu.android_context` を通じてアプリケーションコンテキストを紐付けます。アダプターがスケジューリングとデバイス音声を担当し、長さ上限のある読み取り専用の CPU バッファでフレームを渡します。ネイティブのモーダルダイアログはホストサービス経由で表示し、ゲームを終了してもセッションが閉じるだけで Manager のプロセスは終了しません。

`extra_archive` は相対パスの PFS を明示的に選び、通常の数字付きパッチの連鎖のあとにマウントします。バックアップのスキャンやベースパッケージの書き換えは行いません。descriptor は描画サイズの調整を提供しません。存在しないスクリプトの `include` 対象は読み飛ばし、音声リソースが見つからない場合はその再生を無音でスキップします。未対応のネイティブ UI・メディアコマンドは引き続きエラーになります。ウィンドウ内のシステムカーソルは Manager が管理し、スクリプトの `mouse` タグの `hide` はアイドル時の自動非表示だけを有効にします。`autohide` がミリ秒の待ち時間で、正の値がない場合は 1 秒を使います。タイトル画面を操作できても、ゲーム全体を通して遊べるとは限りません。

## セーブパス

アダプターの書き込み先ルートは `<ゲーム>/savedata/` です。`system.ini` の `SAVEPATH` はその下の相対ディレクトリを指定します。項目がない場合、または正規化後に空になる場合は `save` です。`save0001.dat` などのスロット、`saveg.dat`、`system.dat` は既定で `<ゲーム>/savedata/save/` に、`SAVEPATH=savedata` のときは `<ゲーム>/savedata/savedata/` に保存されます。絶対パスや CSIDL 形式の値は論理プレフィックスに正規化され、システムパスとしては直接書き込みません。既存の保存先は変わりません。

ビルドとリリースの状況は[コア一覧](https://project-shinkirou.github.io/ja/shinkiemu/cores/)、個々のリリースでの結果は[互換性レポート](https://project-shinkirou.github.io/ja/shinkiemu/compatibility/)を参照してください。[コア ABI](../core-abi.md)と[ユーザーガイド](../user-guide.md)もあわせて参照してください。

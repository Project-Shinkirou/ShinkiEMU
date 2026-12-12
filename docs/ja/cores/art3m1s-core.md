---
title: Artemis / Art3m1s
description: Artemis / Art3m1s のフォーマット、ネイティブ動作、制約。
---

# Artemis / Art3m1s

`plugin_id: art3m1s-core` · エンジンファミリー: Artemis

リリースの識別には上流の公開タグ [v0.4.0-fix.1](https://github.com/Alphaly2K/art3m1s-core/releases/tag/v0.4.0-fix.1) を使います。`Cargo.lock` は [ShinkiEMU のアダプターリビジョン](https://github.com/Project-Shinkirou/art3m1s-core/tree/a761f0926ee3c7280d696c8c36763500cd319194) を固定し、タグ以降のポインターのドラッグ処理などの修正も保持します。

## フォーマット

Artemis は `system.ini`、PFS（PF6/PF8）、ネイティブのシナリオ・tag・Lua リソースを読み込みます。標準の数字付きパッチボリューム `.pfs.000` から `.pfs.999` はベースパッケージを上書きし、有効なボリュームの中では番号の大きいものが優先されます。バックアップ用のサフィックスは、パッチとして自動ではマウントされません。ネイティブのばらファイルとパッケージの優先順位はそのまま保たれます。

## ネイティブ動作と制約

コアはすべてのプラットフォームで Luau を使用し、Artemis 互換層で従来の Lua API を提供します。ネイティブのグラフィックスパスと FFmpeg は保持しています。Android の単独コアは、ゲーム起動時にアプリケーションコンテキストを受け取ります。アダプターがスケジューリングとデバイス音声を担当し、長さ上限のある不変の CPU スロットでフレームを渡します。ネイティブのモーダルダイアログは型付きのホストサービスを通り、終了してもセッションが終わるだけで Manager のプロセスは終了しません。

`extra_archive` は相対パスの PFS を明示的に選び、通常の数字付きパッチの連鎖のあとにマウントします。バックアップのスキャンやベースパッケージの書き換えは行いません。descriptor は描画サイズの調整を提供しません。存在しないスクリプトの `include` 対象は読み飛ばし、音声リソースが見つからない場合はその再生を無音に置き換えます。未対応のネイティブ UI・メディアコマンドは引き続きエラーになります。ウィンドウ内のシステムカーソルは Manager が管理し、スクリプトの `mouse` タグはアイドル時の自動非表示だけを有効にします。`autohide` がミリ秒の待ち時間で、正の値がない場合は 1 秒を使います。タイトル画面を操作できても、ゲーム全体を通して遊べるとは限りません。

## セーブパス

書き込み先のルートは `<ゲーム>/savedata/` です。`system.ini` の `SAVEPATH` はその下の相対ディレクトリを指定します。項目がない場合、または正規化後に空になる場合は `save` です。スロット、`saveg.dat`、`system.dat` は通常 `<ゲーム>/savedata/save/` に、`SAVEPATH=savedata` のときは `<ゲーム>/savedata/savedata/` に保存されます。絶対パスや CSIDL 形式は論理プレフィックスに正規化され、絶対パスには書き込みません。既存の保存先は変わりません。

ビルドとリリースの状況は[コア一覧](https://project-shinkirou.github.io/ja/shinkiemu/cores/)、個々のリリースでの結果は[互換性レポート](https://project-shinkirou.github.io/ja/shinkiemu/compatibility/)を参照してください。[コア ABI](../core-abi.md)と[ユーザーガイド](../user-guide.md)もあわせて参照してください。

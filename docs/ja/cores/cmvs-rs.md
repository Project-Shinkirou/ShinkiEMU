---
title: cmvs-rs
description: 外部 CMVS/CVNS コアの上流対応範囲、対応プラットフォーム、設定、ホストの制約。
---

# cmvs-rs

フォークのタグ `snapshot-7887d98425ad-shinki-5` はタグのない上流スナップショットを使用します。v0.2.2 は上流の基準版です。設定とセーブデータは ShinkiEMU の CMVS と別に管理されます。

`plugin_id: cmvs-rs` · エンジンファミリー: CMVS / CVNS（`cmvs`）

組織の適応リポジトリ [Project-Shinkirou/cmvs-rs](https://github.com/Project-Shinkirou/cmvs-rs/tree/shinki) を通じて [Shizuku-in/cmvs-rs](https://github.com/Shizuku-in/cmvs-rs) を組み込んだ外部コアです。ShinkiEMU 自社開発の [`shinki.emu.cmvs`](shinki-emu-cmvs.md) と共存します。一方を選択しても、もう一方の実装や設定は置き換わりません。VM、レンダラー、互換範囲、セーブ方針はそれぞれ独立しています。

## 概要

| 項目 | 内容 |
| --- | --- |
| コア識別子 | `plugin_id: cmvs-rs` · 表示名 `cmvs-rs` · エンジンファミリー `cmvs` |
| ソース・バージョン | 上流 [Shizuku-in/cmvs-rs](https://github.com/Shizuku-in/cmvs-rs/tree/7887d98425ad15e22f993111d293fbc7a41ab54c)（`main` @ `7887d984`） · 適応リポジトリ [Project-Shinkirou/cmvs-rs](https://github.com/Project-Shinkirou/cmvs-rs/tree/b6b8e76a154f2e4d1681eef6d98732e6d7f9b599)（`shinki` @ `b6b8e76a`、`release_sequence = 5`）。固定コミットは [`build/core-producers.toml`](../../../build/core-producers.toml) および [`build/cores.toml`](../../../build/cores.toml) を参照 |
| ライセンス | `MIT OR Apache-2.0`（`LICENSE-MIT`、`LICENSE-APACHE`、`THIRD_PARTY_NOTICES.txt`、`MODIFICATIONS.md` を保持） |
| デスクトップ | Windows x64、Linux x64、macOS（Apple Silicon / Intel） |
| Android | 未対応（`cmvs-desktop` と `cmvs-audio` のネイティブバックエンドに Android Activity およびオーディオのライフサイクル対応がない） |
| iOS | 未対応（`cmvs-native` に iOS フォントホスト、ネイティブ音声、セッションライフサイクル対応がない） |
| OpenHarmony | 未対応（`cmvs-audio` に OHAudio バックエンドがなく、アダプターも OpenHarmony ライフサイクル未対応） |

独立アダプターパッケージは上流エンジンの依存関係を直接固定しています。Windows のヘッドレステストで『アマツツミ』を開き、黒画面でないフレーム描画を確認しました。全ルートと他のプラットフォームは未検証です。

## 対応範囲

上流に登録された CMVS/CVNS 作品のみを対象とします。対象リリース、形式の分岐、実行上の制約は[上流の登録一覧](https://github.com/Shizuku-in/cmvs-rs/blob/7887d98425ad15e22f993111d293fbc7a41ab54c/crates/cmvs-profile-research/profiles/games.txt)と[上流の状態報告](https://github.com/Shizuku-in/cmvs-rs/blob/7887d98425ad15e22f993111d293fbc7a41ab54c/docs/games/README.md)を参照してください。PS2A フォーマットプローブの一致はエンジンデータの検出を示すのみであり、該当リリースへの対応やプレイ可能性を保証しません。未登録のデータや実行ファイルは open 時に上流が拒否します。アダプターはその検査を保持し、作品ホワイトリストを追加しません。

上流の `UnknownGame` と `UnknownBinary` は open 時に `NO_MATCH` に変換します。ファイルの読み書き、素材の欠落、デコード失敗は引き続き `CORE_ERROR` を返します。

ワーカースレッドは上流のランタイム、CPU 合成、ネイティブ音声を使います。公開済みのフレームはコア終了後もホストが解放するまで有効です。

## 設定とセーブ

- `encoding`：既定値は `auto` です。`encoding.txt`、`conversion.json`、スクリプトの順に調べ、判定できない場合は Shift-JIS を使います。`shift-jis`、`gbk`、`utf-8` も指定できます。
- `profile`：研究用の上流エンジン profile の任意の上書き指定です。空欄にすると上流の規則で自動判定します。
- `font` と `font-face`：フォントファイルとフェイス番号を指定します。空欄ではシステムフォントから選択し、GBK なら簡体字中国語、その他は日本語を優先します。利用可能なフォントがない場合は警告を記録して続行します。
- `user-data-dir`：ゲームディレクトリ外に置く任意の上流ユーザーデータディレクトリです。既定値は空欄で、値はそのまま上流へ渡します。管理セーブルートや `.shinki` へのリダイレクトは追加しません。未指定時は上流の書き込みバリアが残ります。アダプターは既存セーブの移行や上書きを行いません。
- `block-unreviewed` / `block-presumed`：上流のコマンドゲートです。既定値はどちらも `false` です。コマンドの許可は互換性の確認を意味しません。

## ホスト ABI の制約

C ABI v3 にはカスタムカーソルビットマップ、ディスプレイの列挙・選択、縦横比・フィルター方針を伝えるフィールドがありません。外観だけのカーソル要求は Host の既定カーソルを維持して診断を 1 回出力します。それ以外の表現できない要求は不足する機能を示して `UNSUPPORTED` を返します。ダイアログはホストウィンドウサービス経由でキャンセルに対応し、headless ホストはユーザー選択を捏造しません。コア自体はネイティブゲームウィンドウを作成しません。

適応パッケージは上流のセーブ形式とライセンス表記を維持します。[`build/core-producers.toml`](../../../build/core-producers.toml) がアダプターのコミットを、[アダプターのロックファイル](https://github.com/Project-Shinkirou/cmvs-rs/blob/shinki/Cargo.lock)がエンジンソースを固定しています。

ビルドとリリースの状況は[コア一覧](https://project-shinkirou.github.io/ja/shinkiemu/cores/)、個々のリリースでの結果は[互換性レポート](https://project-shinkirou.github.io/ja/shinkiemu/compatibility/)を参照してください。[コア ABI](../core-abi.md)と[ユーザーガイド](../user-guide.md)もあわせて参照してください。

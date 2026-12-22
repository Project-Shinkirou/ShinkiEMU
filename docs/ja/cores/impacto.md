---
title: impacto
description: impacto（MAGES. エンジン）コアのフォーマット、対応プラットフォーム、プロファイル設定、ネイティブ動作、制約。
---

# impacto

`plugin_id: impacto` · エンジンファミリー: MAGES.（`mages`）

## 概要

| 項目 | 内容 |
| --- | --- |
| コア識別子 | `plugin_id: impacto` · 表示名 `impacto` · エンジンファミリー `mages` |
| ソース・バージョン | 上流 [CommitteeOfZero/impacto](https://github.com/CommitteeOfZero/impacto/tree/4e2f8b4d948c1fd86a59d4bca591601a2a1f3cac) (`master` @ `4e2f8b4d`) · [Project-Shinkirou/impacto](https://github.com/Project-Shinkirou/impacto/tree/ba73423fede46693533b715f4d07280776a67a69) (`shinki` @ `ba73423f`, `release_sequence = 15`)。固定リビジョンは [`build/core-producers.toml`](../../../build/core-producers.toml) および [`build/cores.toml`](../../../build/cores.toml) を参照 |
| ライセンス | `GPL-2.0-only`（`LICENSE`、`THIRDPARTY.md`、`licenses/Tyranor-Next-MAGES-GPL-2.0.txt`、`licenses/Tyranor-Next-MAGES-ATTRIBUTION.md`、`licenses/NotoSansCJK-OFL.txt` および `vendor/libbink2/LICENSE` を保持） |
| デスクトップ | Windows x64、Linux x64、macOS（Apple Silicon / Intel） |
| Android | `aarch64` / `x86_64`（単独の動的コア、`android_dynamic`: `minimum_release = 4`、`requires_context = false`） |
| iOS | 未対応（静的 CMake アダプターに検証済みの iOS ネイティブ依存関係とパッケージング経路がない） |
| OpenHarmony | 未対応（ネイティブの OpenHarmony ホストおよびコア適応は未実装） |

## フォーマットと実行

impacto は MAGES の SC3 VM、ネイティブのリソースリーダー、ゲーム固有の設定を保持しています。C++ の接続部分は引き続き `src/shinki` にあり、Cargo/CMake のビルド入口は `shinki` にあります。OpenGL の合成、OpenAL の音声、FFmpeg の動画、ゲーム UI、セーブは、これまでどおりネイティブエンジンが実行します。

Manager が MAGES. 作品のディレクトリを識別する際は、標準の MPK v2 アーカイブに加え、PC / Steam リリースのディレクトリ構成もペアで識別します：`usrdir/script.mpk` と `usrdir/system.mpk`（MPK）、および `data/script.cpk` と `data/mes00.cpk`（CRI CPK）。識別の一致はディレクトリが MAGES. エンジンファミリーに属することを示すのみであり、実際に起動できるかどうかは対応するゲームプロファイルとリソースの整合性に依存します。

### Android コアパッケージ

Manager の公式カタログから Impacto を取得するか、端末に合うローカル ZIP（`arm64-v8a` または `x86_64`）を取り込みます。Android ではリリース連番 4 以降を使用できます。プロファイル、シェーダー、リソース、実行時ライブラリ、ライセンスはコアの ZIP に含まれます。`resources_root` が空なら、導入済みライブラリと同じ場所にある `Resources/` を使います。パスを指定した場合はその指定が優先されます。

セッションのワーカースレッドは SDL のオフスクリーンイベントキューと EGL pbuffer を使います。Android の Activity、入力、ライフサイクルは Manager が管理し、SDL Activity や Android context 拡張は不要です（`requires_context = false`）。内部の Lua やネイティブ依存ライブラリのシンボルはプロセス内の他のモジュールに公開しません。

## ゲームプロファイルの選択

ゲームのエンジン設定で、Impacto のコアパッケージに含まれるプロファイルを選びます。主な例は次のとおりです。

- Steam 版『CHAOS;CHILD』：`cc-steam`
- Steam / PC 版『STEINS;GATE』：`sg-pc`
- Steam / PC 版『STEINS;GATE 0』：`sg0-pc`
- PC 版『メモリーズオフ6 ～T-wave～』：`mo6tw-pc`

起動時に有効なプロファイルが選択されていないとエラーになります。プロファイルが想定する元のデータ構成を含むフォルダーを取り込んでください。Steam 版のパッチが使用可能なバックアップアーカイブを残している場合は、`use_backup_archives` を有効にできます。

## ストレージ

`save_root` には、ゲームデータやコアの `Resources/` とは別の書き込み可能なディレクトリを指定してください。デスクトップと Android のどちらでも `<save_root>/userconfig.toml` を使います。すでに専用の保存先を使っている場合は、同じ場所を指定してください。設定は自動で移行されません。

現在の『CHAOS;CHILD』プロファイルは `SaveDataType` が `None` のため、ネイティブのスロットセーブはありません。設定の書き込みや再起動は、ネイティブのセーブ・ロードの確認にはなりません。

## ネイティブ動作と制約

アダプターは C ABI v3 と CPU フレームの所有権を提供し、Manager 側で MAGES のスクリプトを書き直すことはしません。fork には、DDS の並行読み込み状態と動画音声の解放に関する所有権の修正が保持されています。Steam 版のフォントは、ユーザーが実際に持っているゲームの DDS から読み込み、代替リソースとして配布することはしません。

オープンソースの依存関係のパスでは、Bink DLL を同梱することも読み込むこともありません。ゲームのシステムデータのエラーと、まだ実行していないルートは、それぞれ別に記録する必要があります。query が成功しても、システム画面、動画、セーブが動作することの証明にはなりません。コア全体は `GPL-2.0-only` で公開されており、パッケージには Tyranor-Next-MAGES の GPL-2.0 帰属表記、`vendor/libbink2/LICENSE`、および各コンポーネントのライセンスを保持します。バイナリを配布する際は、ネイティブ依存関係と対応ソースをすべて確認する必要があります。

ビルドとリリースの状況は[コア一覧](https://project-shinkirou.github.io/ja/shinkiemu/cores/)、個々のリリースでの結果は[互換性レポート](https://project-shinkirou.github.io/ja/shinkiemu/compatibility/)を参照してください。[コア ABI](../core-abi.md)と[ユーザーガイド](../user-guide.md)もあわせて参照してください。

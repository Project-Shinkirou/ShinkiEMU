---
title: リリース・メンテナー手順書
description: Cargo によるパッケージング、署名、公開条件とリリース履歴。
---

# リリース・メンテナー手順書

ローカルビルドとテストは[ソースからのビルド](build-and-release.md)をご覧ください。ここでは Cargo を使ったパッケージング、署名、公開条件、過去の配布内容を説明します。

[ゲームディレクトリ内の保存先](build-and-release.md#ゲームディレクトリ内の保存先)は、ローカルビルドにも配布パッケージにも適用されます。

## パッケージングとリリース

Manager リポジトリの `package` は、ロック済みの Manager ビルドを新しい出力ディレクトリに配置します。先に `cargo-about` を導入してください。ネイティブコアはそれぞれのリポジトリでビルドし、対応するターゲットについて単独 ZIP またはリンク済みの組み込み入力を作ります。単独 ZIP の ABI v3、`core.json`、ファイルハッシュ、ライセンス、対応ソースと再リンクの要件は変わりません。

```sh
cargo xtask package --target x86_64-pc-windows-msvc --manager --version 0.1.0-qa.1 --out .work/manager-package
cargo xtask package --target aarch64-linux-android --manager --version 0.1.0-qa.1 --out .work/android-test
cargo xtask package --target x86_64-unknown-linux-gnu --manager --version 0.1.0-qa.1 --out .work/linux-manager
```

テストビルドには `0.1.0-qa.1` など、ほかのビルドと重複しない SemVer を使用します。Gradle の初回同期後は `SHINKI_EMU_GRADLE_OFFLINE=1` でオフラインのパッケージングができます。

通常の Android Manager パッケージは ARM64 と x86_64 を 1 個のユニバーサル APK にまとめます。デバッグ鍵用に `GRADLE_USER_HOME` を設定します。リリース署名用の入力がなければデバッグ署名のテスト APK になります。ネイティブコアは ABI ごとの独立 ZIP で配布し、APK には組み込みません。

デバッグ版とリリース版のどちらでも、公式カタログから取得するか、互換性のあるローカルのコア ZIP を取り込めます。ローカルの ZIP はカタログ掲載を必要としません。Manager を再起動してインストールを反映します。

APK は `kirikiroid2-web` と `krkr2` の各 fork が生成した Java、AIDL、JAR、ライセンスだけをホスト入力として取り込みます。`SHINKI_EMU_CORE_INPUTS` に配置した `android-host/<core>/host.json` と各ファイルを `SHINKI_EMU_CORE_INPUT_LOCK`、[`build/core-producers.toml`](../../build/core-producers.toml) の `host_commit`、Activity アダプターのクラスに照合してから Gradle を実行します。Activity のライフサイクルは同梱のアダプターに通知します。コア固有の JNI はアダプター内に置き、ネイティブコアは有効化時に既存の `AndroidContextV1` からプロセスのコンテキストを受け取ります。

正式 APK の署名には `SHINKI_EMU_ANDROID_KEYSTORE`（パス）または `SHINKI_EMU_ANDROID_KEYSTORE_BASE64` と、`SHINKI_EMU_ANDROID_KEYSTORE_PASSWORD`、`SHINKI_EMU_ANDROID_KEY_ALIAS`、`SHINKI_EMU_ANDROID_KEY_PASSWORD` を指定します。`SHINKI_EMU_ANDROID_VERSION_CODE` は前回公開した値より大きくしてください。`package` は正式な署名証明書、パッケージ ID `org.shinkirou.shinkiemu`、指定された `versionName` と `versionCode`、`minSdk` 28 を照合します。

macOS では `.app` を作ります。iOS はテスト配布です。シミュレーター用 `.app` は ad hoc 署名、実機用 `.ipa` は Apple Development の証明書と対応する開発用プロファイルを使用します。OHOS は SDK のテスト PKI で署名した ARM64 の配布テスト用 HAP を DevEco で作ります。x86_64 HAP はローカル QA 専用です。iOS と OHOS には、対象用にあらかじめリンクした ABI v3 ライブラリを組み込みます。`<target>/<plugin_id>/origin.json` を同じ審査済みロックで照合して、Manager のコミットとは別に各コアのコミットとハッシュを記録します。入力の構成と署名の設定は[モバイル用の入力](build-and-release.md#モバイル用の入力)を参照してください。通常の CI は署名シークレットやインストール可能な実機 IPA を扱いません。

`SHINKI_EMU_MANAGER_FEATURES` でパッケージング時に追加する Cargo feature をカンマ区切りで指定できます。

### リリースの識別子

Manager と自社コアは、各リポジトリで独立した製品 SemVer を使います。外部コアの識別子は元のプロジェクトの `upstream_identity` と、適応版を管理する組織リポジトリ、`adapter_branch`、ビルドしたコミット、審査済みの `release_sequence` から決まります。上流には実際のタグまたはブランチと完全なコミットを記録します。Manager の Cargo 依存関係は識別子の計算に使いません。

外部コアの版の形式は `<tag|branch>-<ref slug>-<digest>` です。ref の先頭 16 バイトの ASCII 英数字を小文字にし、他はハイフンに置き換えます。上流のリポジトリ・ref 種別・ref 名・コミット、アダプターのリポジトリ・ブランチ・コミット、十進数の連番を UTF-8 で並べ、各項目に LF を付けて SHA-256 を求めます。タグは Manager が `manager-v<semver>`、自社コアが `core-<slug>-v<semver>`、外部コアが `core-<slug>-<version>` です。タグの slug はコア ID を小文字にし、ピリオドとアンダースコアをハイフンに置き換えます。再リリースには未公開の承認済み連番を使います。カタログで最新版を選ぶ基準は公開順ではなく連番です。

### Manager の公開

```sh
cargo xtask release --component manager --dry-run
cargo xtask release --component manager --target x86_64-pc-windows-msvc
```

`--dry-run` はビルドせずに Manager のバージョン、タグ、ターゲットを表示します。`--target` は `.work/release/<tag>/<target>/` に配布物と `release.json` を用意します。`--publish` は `GH_TOKEN` または `GITHUB_TOKEN` を使って審査済みの Manager の配布物だけを公開します。コアは公開せず、カタログも変更しません。既定の範囲は `all` です。Windows/Android のみの場合は、ワークフローで `release_scope=windows-android` を選び、ローカルでの計画、準備、公開のすべてに `--scope windows-android` を付けます。

各リリース記録には公開対象の製品コミットが必要です。別のコミットで準備した場合や記録にコミットがない場合は、パッケージを作り直してください。

[リリースワークフロー](../../.github/workflows/release.yml)は手動実行で Manager のデスクトップ用パッケージだけを準備します。Android、iOS、OHOS は必要な SDK と署名材料を備えた非公開のビルド環境で、審査済みの入力から別途組み立てます。プレイ検証はビルドを妨げません。

公開リポジトリの Actions 成果物は、そのリポジトリを閲覧できる利用者が取得できます。選んだすべてのバイナリのアップロードが許可されている場合に限り `upload_packages=true` を指定してください。それ以外はローカルまたは非公開リポジトリで準備します。

`source_commit` に対象製品の正確な 40 桁のコミットを指定できます。指定時はワークフローを起動した SHA と製品の SHA を区別してください。

全プラットフォーム向け Manager の公開では、成功した実行 ID を `RUN_ID` に設定し、デスクトップ用の成果物を取得します。成果物をまとめる前に、各ターゲットの `release.json` の `source_commit` が公開に使うチェックアウトと一致することを確認します。ワークフローを起動した SHA は一致しなくても構いません。

```sh
gh run download "$RUN_ID" --pattern 'release-files-manager@*' --dir .work/release
```

選んだ公開範囲の全ターゲットに公開可能なパッケージが必要です。デバッグ署名の Android APK は正式版の代わりに使えません。

ダウンロードした各成果物の `<tag>/<target>/` を `.work/release/<tag>/` にまとめます。モバイル用の環境を整え、同じ Manager のコミット、製品バージョン、公開範囲で残りのターゲットを準備します。`VERSION` にはワークフローで使った製品バージョンを設定し、次のコマンドは対象のビルド環境ごとに実行します。

```sh
cargo xtask release --component manager --target aarch64-linux-android --version "$VERSION"
cargo xtask release --component manager --target aarch64-apple-ios --version "$VERSION"
cargo xtask release --component manager --target aarch64-apple-ios-sim --version "$VERSION"
cargo xtask release --component manager --target x86_64-apple-ios --version "$VERSION"
cargo xtask release --component manager --target aarch64-unknown-linux-ohos --version "$VERSION"
```

モバイル側で準備したディレクトリも同じ `.work/release/<tag>/` にまとめます。実際のパッケージのバージョン、コミット、サイズ、ハッシュ、署名を確認し、Windows では展開した `shinki-emu-manager.exe --version` も確認します。配布するバイナリごとにライセンス、正確な対応ソース、必要な再リンク資料を確認してください。[再配布の審査手順](../../xtask/README.md#redistribution-review)に沿って、ルートに `SOURCE.md` を置いた `redistribution.zip` と、実際の配布物のハッシュにひも付く `redistribution.json` を `.work/release/<tag>/` に用意します。非公開 SDK、ゲームデータ、署名材料は含めません。

```sh
cargo xtask release --component manager --version "$VERSION" --scope all --publish
```

### コアの公開とカタログ更新

1. **Manager を先に公開**し、正しいタグとコミットを匿名で確認できることを確かめます。
2. **審査済みのコアだけを各コアのリポジトリから公開**します。確認済みターゲットの ZIP、受領書、対応ソースと再リンク資料をそろえ、[CoreKit の公開仕様](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit/tree/main/tools/core-ci#publishing-an-independent-core)に沿って審査記録を作成します。`redistribution.json` には公開済み Manager のタグとコミット、コアのリポジトリとコミット、配布物のハッシュを記録します。[Ren’Py の配布要件](../licenses/renpy/README.md)など、コア固有の条件も確認します。
3. **公開された配布物を検証してからカタログに追加**します。匿名で取得し、サイズと SHA-256 が審査済みの配布物と一致することを確認します。対応する組織リポジトリの公開 URL、サイズ、SHA-256 を新規記録として追加し、旧タグ、旧資産、既存のカタログ項目は変更しません。

コアのリポジトリのクリーンな作業ツリーから、公開する対象ごとに `--artifact` を指定します。まず検証だけを行い、審査が済んだら同じコマンドに `--publish` を加えます。

```sh
python -B /path/to/CoreKit/tools/core-ci/publish_core.py \
  --source . --review /path/to/redistribution.json \
  --artifact /path/to/windows --artifact /path/to/linux
```

fork の場合は、配布物の作成時に使った Git 管理下の帰属情報ファイルを `--attribution` でも指定します。自製コアの識別情報は `.shinki/core.toml` に記録します。

スナップショットとカタログのコマンドは [Metadata](metadata.md)、ネイティブパッケージの形式は[コア ABI](core-abi.md)を参照してください。

## リリース履歴

リリースノート：[beta.4](releases/manager-0.1.0-beta.4.md)、[beta.5](releases/manager-0.1.0-beta.5.md)、[beta.6](releases/manager-0.1.0-beta.6.md)、[beta.8](releases/manager-0.1.0-beta.8.md)。

**過去のリリース：Manager 0.1.0-beta.8。** タグ [`manager-v0.1.0-beta.8`](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/manager-v0.1.0-beta.8) はソースコミット [`051a05bceff139e60ef6f973781ffa1f093fb2fc`](https://github.com/Project-Shinkirou/ShinkiEMU/commit/051a05bceff139e60ef6f973781ffa1f093fb2fc) を指します。2026年11月3日 07:04:31 UTC に公開され、公開資産は19個です。内訳は9プラットフォームのパッケージ、9個の対応ソースアーカイブ、OHOS 引き渡し記録です。[同一コミットの CI](https://github.com/Project-Shinkirou/ShinkiEMU/actions/runs/41543961859) は全マトリクスで成功し、[OHOS 引き渡し gate](https://github.com/Project-Shinkirou/ShinkiEMU/actions/runs/41576487998) も成功しました。

| プラットフォーム | beta.8 の実際の配布物 |
| --- | --- |
| Windows x86_64、Linux x86_64、macOS aarch64/x86_64 | Manager のデスクトップパッケージ。単独コアは別途インストールします。 |
| Android | aarch64 と x86_64 の2 ABI を含む正式配布用の単一 universal APK。RFVP、Siglus、Artemis、Musica、KiriKiri2、CMVS（本版で追加）、Impacto、Ren'Py の8コアを組み込みます。 |
| iOS | aarch64 device-test、aarch64 simulator-test、x86_64 simulator-test の3テストパッケージ。それぞれ RFVP、Siglus、Musica、Sena、Ethornell、ReMinori の6コアを組み込みます。 |
| OHOS aarch64 | Musica の1コアを組み込む実験的な debug-test 署名 HAP。OpenHarmony SDK テスト PKI を使用します。実機/エミュレーター起動と市販デバイスへのインストールは未検証です。 |

Android の正式配布用証明書 SHA256 は引き続き `c415bd462d26574758ed455055ff528a3bd6036e39d5ac6887308f8cf69e97fc` です。リリース資産一覧と当該ソースコミットの [`build/cores.toml`](https://github.com/Project-Shinkirou/ShinkiEMU/blob/051a05bceff139e60ef6f973781ffa1f093fb2fc/build/cores.toml) に配布対象と組み込みコアを記録しています。Android の2 ABI は同じ APK に含まれます。新しい Musica パッチには Musica コア `0.1.0-beta.5` 以降が必要です。**Manager beta.7 およびそれ以前の公開タグと資産は変更しません。**

**過去のリリース：Manager [0.1.0-beta.7](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/manager-v0.1.0-beta.7)。** `fd9c78a4cabf1d80430744e4bb5d140c2a837bb9` から9ターゲットを公開しました。Android は7コア、iOS の実機/シミュレーター用3テストパッケージは6コアを組み込み、OHOS は SDK debug-test-PKI で署名しています。公式 Windows バイナリは内部版を `0.1.0-beta.6` と報告します。後続のソース機能やコア pin の更新によって、これらの過去の配布物は変わりません。

[KiriKiri2 連番2のリリース](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/core-kirikiroid2-web-branch-web-1e3603089b4951c8e2831d978ea6fe5a8097bceeb0a56fdeb65aa3953e67eecf) は、製品 `fe4e6f2d82c8b61f3f14e13d48af6d57722b9952`、adapter `d72046c28e6ada623acdb1d72f7075edd488797d` から Windows、Linux、両 macOS アーキテクチャを公開しています。同じ adapter は beta.7 Android に静的組み込み済みですが、iOS や OHOS への KiriKiri 追加を意味しません。デスクトップ版には対応ソースと元ライセンスを同梱し、FMOD の条項を別に維持します。
[Impacto 連番3のリリース](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/core-impacto-tag-0-10-8-930-96de7434c8b1a57df7ff24dcee829282194873fe596677056fa168485cb1555e) は、製品コミット `5b197c1c656186d3a535bb3486311623516166e5`、upstream `0.10.8.930`、adapter `34b89c29123d025d96f73ac9a746fb388e572065` から Windows、Linux、両 macOS アーキテクチャのパッケージを公開しています。4対象の対応ソース・ネイティブ入力・ライセンス・パッケージ監査と、認証なしでの全8バイナリ/ソース添付ファイルの実ダウンロード・ハッシュ照合が完了しました。この単独版は Manager6 内蔵の `910a820ba3ea8d4dd8d6e19c560df1d5a3bc5157`/連番2を置き換えず、公開済み連番1の資産も変更しません。カタログは公開完了の順番ではなく連番3を選びます。
[Ren’Py 連番1のリリース](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/core-renpy-tag-8-5-3-26051504-5f537560e1a1b852070dec65946d6c027e9f4f7482bddd8349ed47960c383133) は、製品コミット `05326439dcfafb81df79f3dabe0997fb696ad3f3`、upstream `8.5.3.26051504`、adapter `a52d9d9c006223c2b5a276c05e1b97ffeecbe66f` から4デスクトップ対象を公開しています。全対応ソースパッケージで、107バイトのシンボリックリンク先を含む固定再ビルド用レシピ389/389項目の実物確認が完了しました。公開された全8バイナリ/ソース添付ファイルを認証なしで実際に取得し、受け入れ済み記録とハッシュを照合しました。元のネイティブライセンス本文も固定 fork と原入力に対してバイト単位で確認済みです。

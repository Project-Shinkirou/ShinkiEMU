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

Android Manager のユニバーサル APK には ARM64 と x86_64 が含まれます。テスト用 APK と公開用 APK はどちらも本番証明書で署名します。署名情報がない場合は、cargo-ndk で Manager のネイティブライブラリをビルドできます。APK には KiriKiri の Java ホストが入り、ネイティブコアは ABI ごとの独立 ZIP で配布します。

コアは公式カタログから取得するか、互換性のあるローカル ZIP を取り込んでください。Manager を再起動してインストールを反映します。

APK は `kirikiroid2-web` と `krkr2` の各 fork が生成した Java、AIDL、JAR、ライセンスだけをホスト入力として取り込みます。`SHINKI_EMU_CORE_INPUTS` に配置した `android-host/<core>/host.json` と各ファイルを `SHINKI_EMU_CORE_INPUT_LOCK`、[`build/core-producers.toml`](../../build/core-producers.toml) の `host_commit`、Activity アダプターのクラスに照合してから Gradle を実行します。Activity のライフサイクルは同梱のアダプターに通知します。コア固有の JNI はアダプター内に置き、ネイティブコアは有効化時に既存の `AndroidContextV1` からプロセスのコンテキストを受け取ります。

APK の署名には `SHINKI_EMU_ANDROID_KEYSTORE`（パス）または `SHINKI_EMU_ANDROID_KEYSTORE_BASE64` と、`SHINKI_EMU_ANDROID_KEYSTORE_PASSWORD`、`SHINKI_EMU_ANDROID_KEY_ALIAS`、`SHINKI_EMU_ANDROID_KEY_PASSWORD` を指定します。`SHINKI_EMU_ANDROID_VERSION_CODE` は前回公開した APK の値より大きくしてください。`package` は[本番証明書](../../Platforms/Android/production-certificate.sha256)、パッケージ ID `org.shinkirou.shinkiemu`、指定された `versionName` と `versionCode`、`minSdk` 28 を照合します。

macOS では `.app` を作ります。iOS のシミュレーター用 `.app` と実機用 `*-device-sideload.ipa` は ad hoc 署名です。実機用 IPA にプロビジョニングプロファイルは含まれません。利用者が自身の署名 ID とプロファイルでアプリと内蔵フレームワークを再署名し、サイドロードします。OHOS は SDK のテスト PKI で署名した ARM64 の配布テスト用 HAP を DevEco で作ります。x86_64 HAP はローカル QA 専用です。iOS と OHOS の入力とハッシュの照合方法は[モバイル用の入力](build-and-release.md#モバイル用の入力)を参照してください。

`SHINKI_EMU_MANAGER_FEATURES` でパッケージング時に追加する Cargo feature をカンマ区切りで指定できます。

### リリースの識別子

Manager と自社コアは、各リポジトリで独立した製品 SemVer を使います。外部コアの識別子は元のプロジェクトの `upstream_identity` と、適応版を管理する組織リポジトリ、`adapter_branch`、ビルドしたコミット、審査済みの `release_sequence` から決まります。上流には実際のタグまたはブランチと完全なコミットを記録します。Manager の Cargo 依存関係は識別子の計算に使いません。

タグは[組織の命名規則](https://github.com/Project-Shinkirou/.github/blob/main/CHARTER.md#release-tags)に従います。Manager と自製コアは SemVer のみ、外部コアは `<上流バージョン>-shinki-<連番>` です。パッケージとカタログには来歴のダイジェストと審査済み連番を保持します。

### Manager の公開

非公開の入力リポジトリに[同じタグの入力とロック](../../xtask/README.md#private-mobile-build-inputs)を用意します。Android、iOS 実機、OHOS はそれぞれ GitHub の Linux、macOS、Windows ランナーでビルドします。

`manager-mobile-release` はタグに限定します。非公開入力リポジトリの読み取り専用デプロイキーと Android の本番署名情報を secret に設定します。OHOS は [HarmonyOS CI の例](https://github.com/harmonyos-dev/harmonyos-github-action-example)に倣い、Windows ランナーで固定版コマンドライン SDK のハッシュを確認してからテスト署名を生成します。

GitHub のタグのソースリンクはそのまま提供します。Release が添付するのは、必要なライセンス表示を含む実行用パッケージだけです。

`main` に含まれる審査済みコミットからタグを送ります。

```sh
cargo xtask release --component manager --version "$VERSION" --dry-run
git tag -a "$VERSION" -m "ShinkiEMU Manager $VERSION"
git push origin "refs/tags/$VERSION"
```

七つのビルドが揃うと、CI は Windows ZIP、Linux x86_64 AppImage、macOS Universal DMG、Android の二 ABI 対応 APK、iOS 実機 IPA、OHOS ARM64 テスト署名 HAP を公開します。DMG には ad hoc 署名済みアプリと Applications リンクが入り、公証は行いません。iOS シミュレーターはテスト用に残し、公開しません。公開済みタグは移動しないでください。

### コアの公開とカタログ更新

1. Manager を先に公開します。
2. [CoreKit の公開仕様](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit/tree/main/tools/core-ci#publishing-an-independent-core)に従い、各コアのリポジトリでバージョンタグを送ります。CI は確認済みのネイティブ ZIP のみを添付します。
3. 各リポジトリで公開された ZIP のダウンロード URL、サイズ、SHA-256 を検証し、カタログに登録します。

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

このリリースで使用した Android 証明書の SHA-256 は `c415bd462d26574758ed455055ff528a3bd6036e39d5ac6887308f8cf69e97fc` です。リリース資産一覧と当該ソースコミットの [`build/cores.toml`](https://github.com/Project-Shinkirou/ShinkiEMU/blob/051a05bceff139e60ef6f973781ffa1f093fb2fc/build/cores.toml) に配布対象と組み込みコアを記録しています。Android の2 ABI は同じ APK に含まれます。新しい Musica パッチには Musica コア `0.1.0-beta.5` 以降が必要です。**Manager beta.7 およびそれ以前の公開タグと資産は変更しません。**

**過去のリリース：Manager [0.1.0-beta.7](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/manager-v0.1.0-beta.7)。** `fd9c78a4cabf1d80430744e4bb5d140c2a837bb9` から9ターゲットを公開しました。Android は7コア、iOS の実機/シミュレーター用3テストパッケージは6コアを組み込み、OHOS は SDK debug-test-PKI で署名しています。公式 Windows バイナリは内部版を `0.1.0-beta.6` と報告します。後続のソース機能やコア pin の更新によって、これらの過去の配布物は変わりません。

[KiriKiri2 連番2のリリース](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/core-kirikiroid2-web-branch-web-1e3603089b4951c8e2831d978ea6fe5a8097bceeb0a56fdeb65aa3953e67eecf) は、製品 `fe4e6f2d82c8b61f3f14e13d48af6d57722b9952`、adapter `d72046c28e6ada623acdb1d72f7075edd488797d` から Windows、Linux、両 macOS アーキテクチャを公開しています。同じ adapter は beta.7 Android に静的組み込み済みですが、iOS や OHOS への KiriKiri 追加を意味しません。デスクトップ版には対応ソースと元ライセンスを同梱し、FMOD の条項を別に維持します。
[Impacto 連番3のリリース](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/core-impacto-tag-0-10-8-930-96de7434c8b1a57df7ff24dcee829282194873fe596677056fa168485cb1555e) は、製品コミット `5b197c1c656186d3a535bb3486311623516166e5`、upstream `0.10.8.930`、adapter `34b89c29123d025d96f73ac9a746fb388e572065` から Windows、Linux、両 macOS アーキテクチャのパッケージを公開しています。4対象の対応ソース・ネイティブ入力・ライセンス・パッケージ監査と、認証なしでの全8バイナリ/ソース添付ファイルの実ダウンロード・ハッシュ照合が完了しました。この単独版は Manager6 内蔵の `910a820ba3ea8d4dd8d6e19c560df1d5a3bc5157`/連番2を置き換えず、公開済み連番1の資産も変更しません。カタログは公開完了の順番ではなく連番3を選びます。
[Ren’Py 連番1のリリース](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/core-renpy-tag-8-5-3-26051504-5f537560e1a1b852070dec65946d6c027e9f4f7482bddd8349ed47960c383133) は、製品コミット `05326439dcfafb81df79f3dabe0997fb696ad3f3`、upstream `8.5.3.26051504`、adapter `a52d9d9c006223c2b5a276c05e1b97ffeecbe66f` から4デスクトップ対象を公開しています。全対応ソースパッケージで、107バイトのシンボリックリンク先を含む固定再ビルド用レシピ389/389項目の実物確認が完了しました。公開された全8バイナリ/ソース添付ファイルを認証なしで実際に取得し、受け入れ済み記録とハッシュを照合しました。元のネイティブライセンス本文も固定 fork と原入力に対してバイト単位で確認済みです。

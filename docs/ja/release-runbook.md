---
title: リリース・メンテナー手順書
description: Cargo によるパッケージング、署名、モバイル 2 段階リリース、公開条件とリリース履歴。
---

# リリース・メンテナー手順書

ローカルビルドとテストは[ソースからのビルド](build-and-release.md)をご覧ください。ここでは Cargo を使ったパッケージング、署名、2 段階モバイル組み込み、公開条件、過去の配布履歴を説明します。

[ゲームディレクトリ内の保存先](build-and-release.md#ゲームディレクトリ内の保存先)は、ローカルビルドにも配布パッケージにも適用されます。

## パッケージングとリリース

Manager リポジトリの `package` は宿主アプリのみをビルド・パッケージ化し、ネイティブコア自体はビルドしません。各コアは所有リポジトリの CI でビルドされ、ターゲットごとに独立した v2 コアパッケージ（`core.json`、ABI v4 ネイティブライブラリ、ファイル別 SHA-256）を生成します。ライセンス・対応ソース・再リンク義務は実配布バイナリに対して引き続き適用されます。パッケージング前に `cargo-about` を導入してください。

```sh
cargo xtask package --target x86_64-pc-windows-msvc --manager --version 0.1.0-qa.1 --out .work/manager-package
cargo xtask package --target aarch64-linux-android --manager --version 0.1.0-qa.1 --out .work/android-test
cargo xtask package --target x86_64-unknown-linux-gnu --manager --version 0.1.0-qa.1 --out .work/linux-manager
```

テストビルドには `0.1.0-qa.1` のように重複しない SemVer を使用します。Gradle 初回同期完了後は `SHINKI_EMU_GRADLE_OFFLINE=1` でオフラインパッケージングが可能です。

### デスクトップと Android

Android Manager のユニバーサル APK には `arm64-v8a` と `x86_64` の両 ABI が含まれます。テスト用 APK・公開用 APK ともに本番証明書で署名します。署名資材がない環境では cargo-ndk で Manager のネイティブライブラリをビルドしてください。APK には KiriKiri 用 Java ホストのみが同梱され、ネイティブコアは ABI ごとの独立 ZIP として配布します。

2 つの KiriKiri フォークがそれぞれ Java・AIDL・JAR・ライセンスファイルを生成します。Manager はパッケージング前に `SHINKI_EMU_CORE_INPUTS` から入力を読み込み、`SHINKI_EMU_CORE_INPUT_LOCK` と [`build/core-producers.toml`](../../build/core-producers.toml) の `host_commit`・Activity アダプター・全ファイルハッシュを照合してから Gradle を実行します。コア固有 JNI はアダプター内に閉じ、ネイティブコアは有効化時に `AndroidContextV1` でプロセスレベルのコンテキストを受け取ります。

APK 生成時、`cargo xtask package` は[本番証明書](../../Platforms/Android/production-certificate.sha256)、パッケージ ID `org.shinkirou.shinkiemu`、指定の `versionName` / `versionCode`、`minSdk` 28 を検証します。`SHINKI_EMU_ANDROID_VERSION_CODE` には直前公開 APK より厳密に大きい値を設定し、キーストアとパスワードは[署名用環境変数](../../xtask/README.md#android-signing)で渡します。

デスクトップと Android では公式カタログからコアをダウンロードするか、互換性のあるローカルコア ZIP を導入し、再起動して反映します。

### モバイル 2 段階リリース（iOS・OpenHarmony）

Manager `0.4.0` 以降、iOS と OpenHarmony は **2 段階リリース・組み込みフロー**へ移行しました。

1. **Manager は 0 コアのベースパッケージを公開**：`cargo xtask package`、`cargo xtask release` およびリリースワークフローは iOS / OHOS で `--bundled-cores none` を使用し、ネイティブコアを含まない `.ipa` / `.hap` ベースパッケージを公開します。macOS は `.app`（公開時に Universal DMG へ統合）、iOS シミュレーターは ad hoc 署名 `.app`、iOS 実機はプロファイル無しの ad hoc 署名 `*-device-sideload.ipa`、OHOS ARM64 は OpenHarmony SDK テスト PKI 署名の 0 コアベース HAP を生成します（x86_64 HAP はローカル QA 専用）。
2. **必要なコアをオンデマンドで組み込み**：ローカルの `shinki-pack`（`cargo build --locked --release -p shinki-emu-pack`）または手動ワークフロー [`.github/workflows/assemble-mobile.yml`](../../.github/workflows/assemble-mobile.yml) を用いて、各コアリポジトリから独立公開された同ターゲット向け v2 コア ZIP をベース `.ipa` / `.hap` へ組み込み、署名および `shinki-pack verify` による整合性検証を行います。iOS 実機へサイドロードする際は、利用者が自身の署名 ID とプロビジョニングプロファイルでアプリおよび内蔵 Framework 全体を再署名してください。手順詳細は[モバイル導入・コア組み込みガイド](mobile-guide.md)を参照してください。

[`build/cores.toml`](../../build/cores.toml) で現在 `ohos_hap` を宣言しているコアは `shinki.emu.musica`、`shinki.emu.cmvs`、`shinki.emu.adv32`、`shinki.emu.lucifen` の 4 つ（後 3 者は `arm64-v8a` 限定）であり、いずれも `shinki-pack` または `assemble-mobile.yml` でベース HAP へ組み込めます。

分リポジトリ運用では常に Manager を先に公開し、公開 URL への到達を確認したうえで各コアリポジトリから検証済みターゲットパッケージを公開しカタログへ登録します。既存の公開タグ・資産・連番は上書きしないでください。

パッケージング時の追加 Cargo feature は `SHINKI_EMU_MANAGER_FEATURES` にカンマ区切りで指定します。

### リリースの識別子とタグ規則

[組織のリリースタグ規則](https://github.com/Project-Shinkirou/.github/blob/main/CHARTER.md#release-tags)に従い、Manager と独自実装コアは製品 SemVer をそのまま使い、外部コアは `<上流バージョン>-shinki-<連番>` とします。外部コアパッケージおよびカタログには上流来歴・コミット要約・審査済み連番を保持します。

### main からの Manager nightly 自動公開

`main` への push ごとに `Manager nightly` が起動します。この workflow はコミットを `{version}-nightly.{UTC のコミット時刻}` と名付け、必要なら注釈付き tag を作成し、その tag で `Manager release` を開始します。nightly tag を手で push する必要はありません。公開される GitHub Release は prerelease です。nightly の Android ビルドは最新の審査済み非公開入力 tag を再利用し、コミット時刻からより大きい `versionCode` を割り当てます。正式な Manager 公開は、従来どおり明示したバージョン tag と同名の非公開入力 tag を使います。

### タグによる Manager 公開

非公開の入力リポジトリに[同名のタグとロック済み入力](../../xtask/README.md#private-mobile-build-inputs)を準備します（0 コア iOS / OHOS 構成では Android KiriKiri ホスト入力 ZIP と `mobile-inputs.json` のみ必要）。Android・iOS 実機・OHOS はそれぞれ GitHub ホストの Linux・macOS・Windows ランナーでビルドします。

`manager-mobile-release` 環境はタグ実行のみに制限し、非公開入力リポジトリの読み取り専用デプロイキーと Android 本番署名資材を secret として保管します。OHOS は [HarmonyOS CI の例](https://github.com/harmonyos-dev/harmonyos-github-action-example) に倣い、GitHub ホスト Windows ランナー上で固定ハッシュの HarmonyOS コマンドライン SDK を取得してテスト署名を生成します。

Release にはライセンス表示を含む実行パッケージのみを添付し、ソースは GitHub 自動生成のタグアーカイブリンクを提供します。SDK・ゲームデータ・署名資材は公開資産に含めません。

`main` にマージされた審査済みコミットで実行します。

```sh
cargo xtask release --component manager --version "$VERSION" --dry-run
git tag -a "$VERSION" -m "ShinkiEMU Manager $VERSION"
git push origin "refs/tags/$VERSION"
```

7 ターゲットのビルドが完了すると、CI は 6 つの `ShinkiEMU-Manager-*` 資産（Windows ZIP、Linux x86_64 AppImage、macOS Universal DMG、Android 2 ABI 本番署名 APK、iOS 実機 0 コアベース IPA、OHOS ARM64 0 コアベーステスト署名 HAP）を自動公開します。DMG には ad hoc 署名アプリと Applications リンクが含まれ、Apple 公証は行いません。iOS シミュレーターは `cargo xtask package` 検証用であり公開資産には含めません。コア組み込み済みモバイルパッケージをリリースへ添付したい場合は、コア公開後に `assemble-mobile.yml`（必要に応じ `publish_to_release` を有効化）を手動実行します。失敗時は設定修正のうえ再実行し、公開済みタグは移動しないでください。

### タグによる独立コア公開

先に Manager を公開したうえで、[CoreKit 公開仕様](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit/tree/main/tools/core-ci#publishing-an-independent-core)に従い各コアリポジトリへバージョンタグをプッシュします。CI が Manager 公開済みと全独立ターゲット成功を確認したのちバイナリ ZIP のみを添付します。公開 URL・サイズ・SHA-256 を確認してからコアカタログを更新してください。

スナップショットとカタログ操作は[メタデータとパッチ投稿](metadata.md)、パッケージ形式は[コア ABI と SDK](core-abi.md)を参照してください。

## リリース履歴

全リリースノート：[0.4.3](releases/manager-0.4.3.md)、[0.4.1](releases/manager-0.4.1.md)、[0.4.0](releases/manager-0.4.0.md)、[0.3.0](releases/manager-0.3.0.md)、[0.1.2](releases/manager-0.1.2.md)、[0.1.0-beta.8](releases/manager-0.1.0-beta.8.md)、[0.1.0-beta.6](releases/manager-0.1.0-beta.6.md)、[0.1.0-beta.5](releases/manager-0.1.0-beta.5.md)、[0.1.0-beta.4](releases/manager-0.1.0-beta.4.md)。

### 最近の主なリリース要約（0.1.2 – 0.4.3）

- **Manager [0.4.3](releases/manager-0.4.3.md)**：Linux x86_64 を AppImage 配布へ移行。デスクトップでのアプリ内更新ダウンロード時に GitHub リリース記録のサイズと SHA-256 を検証（macOS は DMG 自動マウント）。コア詳細で機能を個別表示し CPU フレーム出力を明示、システム設定のグループ見出しを整備。同タイミングで ADV32 `0.1.7` と CMVS `0.1.0-beta.11` を各コアリポジトリから独立公開。
- **Manager [0.4.1](releases/manager-0.4.1.md)**：マルチコアパッケージ（CrySirror の 33 論理コア等）のサブコア単位でのグローバル既定設定・リセットと `shinki.emu.config_paths` 検証および中/日/英 3 言語フィールド翻訳に対応。Steam / PC 版 MAGES. 作品の検出（`USRDIR/script.mpk` + `USRDIR/system.mpk` および `data/script.cpk` + `data/mes00.cpk`、`impacto 1.0.0-shinki-11` 対応）を追加。0.4.0 の全グラフィック・フィルター・2 段階組み込み機能を含む。
- **Manager [0.4.0](releases/manager-0.4.0.md)**：OpenHarmony に `wgpu 30.0.1` + `FemtoVGWGPURenderer` ハードウェアアクセラレーションと異常時ソフトウェア自動フォールバックを導入。プラットフォーム標準優先の GPU バックエンド選択と起動クラッシュ自動復旧ウォッチドッグを追加。Android / OHOS 同一スレッドゼロリードバック `GpuStage` および `GpuSceneServiceV3` アセット単位 GPU フィルターを実装。純粋 WGSL フィルター群（`realesr-animevideov3`、`Anime4K v4.0.1` 全系統、`xBRZ`、AMD FSR 1.0、`Deband`、`SharpBilinear`）を大幅拡充し、`shinki-pack` と 2 段階モバイルリリース（0 コアベース `.ipa`/`.hap`）を導入。ローカルスキャン時の SQLite ネストトランザクション障害を修正。
- **Manager [0.3.0](releases/manager-0.3.0.md)**：ライブラリ・コア・パッチ画面の多キーワード検索と 5 軸絞り込みを刷新。45 種の古典ビジュアルノベルエンジン検出ルールを追加。既定で画面をウィンドウサイズへ自動フィット。Windows 終了時の `nvoglv64.dll` アクセス違反を修正しデスクトップ Release の stdout ログ出力を復旧。
- **Manager [0.1.2](releases/manager-0.1.2.md)**：ゲーム内フィルターメニューにパフォーマンスオーバーレイを追加。モバイル下部シートとデスクトップ側面パネルへ「動きを減らす」対応の開閉アニメーションを導入。Android のシームレス回転を優先化。コア詳細を独立パネル化しシステムフォント優先＋同梱 CJK フォントフォールバック構成へ刷新。

### 過去の Beta・初期コア配布記録

**過去のリリース：Manager 0.1.0-beta.8。** タグ [`manager-v0.1.0-beta.8`](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/manager-v0.1.0-beta.8) はソースコミット [`051a05bceff139e60ef6f973781ffa1f093fb2fc`](https://github.com/Project-Shinkirou/ShinkiEMU/commit/051a05bceff139e60ef6f973781ffa1f093fb2fc) を指します。2026年11月3日 07:04:31 UTC に公開され、公開資産は19個です。内訳は9プラットフォームのパッケージ、9個の対応ソースアーカイブ、OHOS 引き渡し記録です。[同一コミットの CI](https://github.com/Project-Shinkirou/ShinkiEMU/actions/runs/41543961859) は全マトリクスで成功し、[OHOS 引き渡し gate](https://github.com/Project-Shinkirou/ShinkiEMU/actions/runs/41576487998) も成功しました。

| プラットフォーム | beta.8 の実際の配布物 |
| --- | --- |
| Windows x86_64、Linux x86_64、macOS aarch64/x86_64 | Manager のデスクトップパッケージ。単独コアは別途インストールします。 |
| Android | aarch64 と x86_64 の2 ABI を含む正式配布用の単一 universal APK。RFVP、Siglus、Artemis、Musica、KiriKiri2、CMVS（本版で追加）、Impacto、Ren'Py の8コアを組み込みます。 |
| iOS | aarch64 device-test、aarch64 simulator-test、x86_64 simulator-test の3テストパッケージ。それぞれ RFVP、Siglus、Musica、Sena、Ethornell、ReMinori の6コアを組み込みます。 |
| OHOS aarch64 | Musica の1コアを組み込むdebug-test 署名 HAP。OpenHarmony SDK テスト PKI を使用します。実機/エミュレーター起動と市販デバイスへのインストールは未検証です。 |

このリリースで使用した Android 証明書の SHA-256 は `c415bd462d26574758ed455055ff528a3bd6036e39d5ac6887308f8cf69e97fc` です。リリース資産一覧と当該ソースコミットの [`build/cores.toml`](https://github.com/Project-Shinkirou/ShinkiEMU/blob/051a05bceff139e60ef6f973781ffa1f093fb2fc/build/cores.toml) に配布対象と組み込みコアを記録しています。Android の2 ABI は同じ APK に含まれます。新しい Musica パッチには Musica コア `0.1.0-beta.5` 以降が必要です。**Manager beta.7 およびそれ以前の公開タグと資産は変更しません。**

**過去のリリース：Manager [0.1.0-beta.7](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/manager-v0.1.0-beta.7)。** `fd9c78a4cabf1d80430744e4bb5d140c2a837bb9` から9ターゲットを公開しました。Android は7コア、iOS の実機/シミュレーター用3テストパッケージは6コアを組み込み、OHOS は SDK debug-test-PKI で署名しています。公式 Windows バイナリは内部版を `0.1.0-beta.6` と報告します。後続のソース機能やコア pin の更新によって、これらの過去の配布物は変わりません。

[KiriKiri2 連番2のリリース](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/core-kirikiroid2-web-branch-web-1e3603089b4951c8e2831d978ea6fe5a8097bceeb0a56fdeb65aa3953e67eecf) は、製品 `fe4e6f2d82c8b61f3f14e13d48af6d57722b9952`、adapter `d72046c28e6ada623acdb1d72f7075edd488797d` から Windows、Linux、両 macOS アーキテクチャを公開しています。同じ adapter は beta.7 Android に静的組み込み済みですが、iOS や OHOS への KiriKiri 追加を意味しません。デスクトップ版には対応ソースと元ライセンスを同梱し、FMOD の条項を別に維持します。

[Impacto 連番3のリリース](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/core-impacto-tag-0-10-8-930-96de7434c8b1a57df7ff24dcee829282194873fe596677056fa168485cb1555e) は、製品コミット `5b197c1c656186d3a535bb3486311623516166e5`、upstream `0.10.8.930`、adapter `34b89c29123d025d96f73ac9a746fb388e572065` から Windows、Linux、両 macOS アーキテクチャのパッケージを公開しています。4対象の対応ソース・ネイティブ入力・ライセンス・パッケージ監査と、認証なしでの全8バイナリ/ソース添付ファイルの実ダウンロード・ハッシュ照合が完了しました。この単独版は Manager6 内蔵の `910a820ba3ea8d4dd8d6e19c560df1d5a3bc5157`/連番2を置き換えず、公開済み連番1の資産も変更しません。カタログは公開完了の順番ではなく連番3を選びます。

[Ren’Py 連番1のリリース](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/core-renpy-tag-8-5-3-26051504-5f537560e1a1b852070dec65946d6c027e9f4f7482bddd8349ed47960c383133) は、製品コミット `05326439dcfafb81df79f3dabe0997fb696ad3f3`、upstream `8.5.3.26051504`、adapter `a52d9d9c006223c2b5a276c05e1b97ffeecbe66f` から4デスクトップ対象を公開しています。全対応ソースパッケージで、107バイトのシンボリックリンク先を含む固定再ビルド用レシピ389/389項目の実物確認が完了しました。公開された全8バイナリ/ソース添付ファイルを認証なしで実際に取得し、受け入れ済み記録とハッシュを照合しました。元のネイティブライセンス本文も固定 fork と原入力に対してバイト単位で確認済みです。

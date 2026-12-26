---
title: ソースからのビルド
description: Cargo によるローカルビルド、固定ネイティブ依存関係、二段階モバイル組み込み、ビルドターゲット行列。
---

# ソースからのビルド

ShinkiEMU リポジトリでは Cargo を用いて Manager および付属ツール（`shinki-emu-headless`、`shinki-emu-pack`）をビルドします。各ネイティブコアはそれぞれのリポジトリにて [CoreKit 生産仕様](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit/tree/main/tools/core-ci)に従ってビルド、テスト、パッケージングされます。`cargo xtask` はターゲット行列の確認、メタデータ検証、および Manager CI の実行に使用します。パッケージング・公開手順と過去の配布履歴は[リリース・メンテナー手順書](release-runbook.md)、描画検証・リプレイ・UI スクリーンショットは[ヘッドレス実行](headless.md)、コマンド引数と環境変数の一覧は[CLI・環境変数リファレンス](cli-reference.md)を参照してください。

## ゲームディレクトリ内の保存先

ShinkiEMU 自身がゲームディレクトリ内へ書き込むファイルはすべて `<game>/.shinki/` 配下に集約されます。Musica のセーブは `musica/saves/`、ダウンロード済みパッチは `patch/`、トランザクション一時領域は `staging/`、元ファイルとマニフェストは `backup/<id>/`、その場上書きの結果は `patch-result.json` に保存します。書き込み時はパスを検証し、ディレクトリへのリンクはたどりません。サードパーティー製コアは各自の上流保存規約に従います。

## 入力と依存関係

Manager の [`Cargo.toml`](../../Cargo.toml) と [`Cargo.lock`](../../Cargo.lock) は、公開されている [ShinkiEMU CoreKit](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit) の ABI、SDK、共通ライブラリを同一コミットに固定します。Manager の Cargo 依存関係にコアのランタイムは含まれません。[`build/cores.toml`](../../build/cores.toml) にターゲット対応状況と読み込みポリシーを、[`build/core-producers.toml`](../../build/core-producers.toml) に組織 fork の URL と審査済みコミットを記録しています。[Manager の依存関係](../../build/dependencies.toml)および[ターゲット定義](../../build/targets.toml)も参照してください。

`git clone https://github.com/Project-Shinkirou/ShinkiEMU` でクローンします。Git と rustup を導入すると、[`rust-toolchain.toml`](../../rust-toolchain.toml) により Rust `stable` が選ばれます。必要に応じて対象の Rust ターゲットと対応するネイティブコンパイラー、CMake、Ninja、SDK を導入してください。

Git LFS をインストールし、リポジトリのルートで `git lfs pull --include='Assets/Fonts/*.ttf'` を実行して、Manager 内蔵の中国語・日本語フォールバックフォントを取得します。

CoreKit のビルドツールは固定バージョンの vcpkg を `.work/vcpkg` に用意し、マニフェストと triplet ごとに `.work/vcpkg-installs/<triplet>-<key>/installed/` へ導入します。ダウンロードとバイナリーキャッシュはそれぞれ `.work/vcpkg-downloads/` と `.work/vcpkg-binary-cache/` に配置されます。固定バージョンの vcpkg を共有したい場合は `SHINKI_EMU_VCPKG_ROOT` を設定してください。システムパッケージと SDK は別途インストールが必要です。コア固有の依存関係は各コアリポジトリのビルド手順に従って準備します。

パッケージング、`ci` の実行、またはリリースの準備を行う前に、固定バージョンのライセンス収集ツールを導入します。

```sh
cargo install cargo-about --version 0.9.3 --locked --features cli --bin cargo-about
```

### モバイルの二段階パッケージングと入力

Manager `0.4.0` 以降、iOS と OpenHarmony は**二段階パッケージング方式**を採用しています。

1. **第 1 段階（0 コアのベースパッケージ）**：Manager リポジトリの `cargo xtask package` は iOS および OpenHarmony ターゲットで既定値 `--bundled-cores none` を使い、ネイティブコアを含まないベース `.ipa`（またはシミュレーター用 `.app`）と `.hap` を直接生成します。iOS / OHOS で旧パラメーター `--bundled-cores configured` を渡すと、`xtask` はエラー終了して `shinki-pack assemble` の使用を案内します。
2. **第 2 段階（オンデマンドのコア組み込み）**：リポジトリ内蔵ツール `shinki-pack`（`cargo build --locked --release -p shinki-emu-pack`）または手動ワークフロー [`.github/workflows/assemble-mobile.yml`](../../.github/workflows/assemble-mobile.yml) を使用し、各コアリポジトリが独立公開した同ターゲットの v2 コアパッケージを 0 コアのベースパッケージへ自由に組み込んで再署名・検証します。エンドツーエンドの手順は[モバイル向けプレイ＆コア組み込みガイド](mobile-guide.md)および[CLI・環境変数リファレンス](cli-reference.md)を参照してください。

Android ユニバーサル APK は引き続き、非公開ビルド環境で審査済みの KiriKiri Java ホスト入力をステージングする必要があります。`SHINKI_EMU_CORE_INPUTS` に入力ルートディレクトリを、`SHINKI_EMU_CORE_INPUT_LOCK` に別途審査したロックファイル（`schema` は `shinki.emu.core-input-lock.v1`、`receipts` は各受領書の相対パスから SHA-256 への対応表）を指定します。受領書単体では信頼根拠にならず、ロックファイルは入力成果物とは独立して管理します。

| プラットフォーム | パッケージング段階と入力 | Manager / `shinki-pack` の検証内容 |
| --- | --- | --- |
| Android | `xtask package` が `android-host/<core>/host.json` を消費 | `kirikiroid2-web` と `krkr2` の Java、AIDL、JAR、ライセンスファイル。Gradle 実行前にリポジトリ、`host_commit`、Activity アダプター、ファイル単位のハッシュを照合 |
| iOS、OpenHarmony | `xtask package --bundled-cores none` でベースパッケージを生成し、`shinki-pack assemble` が同ターゲットの v2 コア ZIP を消費 | ターゲットアーキテクチャ、ABI v4、`core.json` マニフェストとファイル単位の SHA-256、さらに署名情報とバンドル内ネイティブライブラリの整合性を照合 |

### Windows x64

Visual Studio C++ ツール、CMake、Ninja、NASM をインストールします。Cargo とパッケージングコマンドは x64 Visual Studio 開発者環境（`vcvars64.bat`、PowerShell の場合は `Launch-VsDevShell.ps1 -Arch amd64`）で実行します。パッケージング時には `%VCToolsRedistDir%\x64` から `VCRUNTIME140.dll` などの再頒布可能な MSVC ランタイムを取得します。

`Assets/Effects/dxc.lock.json` に記録されているのはファイルシステムパスではなく、ZIP 内の元のエントリー名です。現在の DXC 圧縮アーカイブのエントリー名はバックスラッシュを使用していますが、一部の ZIP ツールではスラッシュとして表示されます。

同一プロセス内で Impacto と KiriKiri を動かす場合、Windows はファイル名単位で読み込み済み DLL を再利用するため、双方の `fmt.dll` に ABI 互換性が求められます。Impacto は [#37](https://github.com/Project-Shinkirou/ShinkiEMU/issues/37) への対応として fmt 11.2.0 を使用します。

### Linux デスクトップ

Ubuntu 24.04 でのデスクトップビルドには次の開発パッケージが必要です。

```sh
sudo apt-get install -y --no-install-recommends build-essential cmake ninja-build pkg-config nasm yasm patchelf autoconf automake libtool libltdl-dev autoconf-archive python3-jinja2 python3-venv libxtst-dev libxxf86vm-dev libxinerama-dev bison flex gperf libssl-dev libasound2-dev libudev-dev libx11-dev libx11-xcb-dev libxcb1-dev libxrandr-dev libxi-dev libxcursor-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libfontconfig1-dev libegl1-mesa-dev libgl1-mesa-dev libvulkan-dev libgtk-3-dev libwebkit2gtk-4.1-dev mesa-vulkan-drivers xvfb xauth unzip jq
```

RFVP のビルドは自リポジトリ側で `pkg-config` により GStreamer と GLib を検出するため、コア ZIP にはこれらを同梱しません。実行環境の Ubuntu では `libgstreamer1.0-0 libgstreamer-plugins-base1.0-0 libglib2.0-0t64 gstreamer1.0-plugins-base gstreamer1.0-plugins-good gstreamer1.0-libav` をインストールしてください（t64 移行前のディストリビューションでは `libglib2.0-0` を使用します）。

Linux x86_64 のリリース形式は AppImage です。ダウンロード後に `chmod +x` で実行権限を付与し、グラフィックスドライバーを備えた X11 または Wayland 環境で実行します。FUSE を利用できない場合は `APPIMAGE_EXTRACT_AND_RUN=1` を指定して起動します。ローカルの `cargo xtask package` ステージングディレクトリからは `./shinki-emu-manager` を直接実行できます。Manager はディストリビューションの glibc、libstdc++、fontconfig、udev、ALSA を使用し、起動時には GTK 3 と WebKitGTK 4.1 も必要です（Ubuntu で `libwebkit2gtk-4.1-0` を入れると GTK 3 も導入されます）。Impacto には `libdrm2` も必要です。KiriKiri2 はシステムの OpenGL、X11、OpenMP、Pango、GTK を使用します（Ubuntu 24.04 では `libgl1 libglx0 libopengl0 libx11-6 libgomp1 libpangocairo-1.0-0 libpangoft2-1.0-0 libgtk-3-0t64`）。

### Android

ユニバーサル Manager APK のビルドには cargo-ndk 4.1.2 と 2 つの Rust ターゲットが必要です。`ANDROID_HOME` を SDK ディレクトリに、`ANDROID_NDK_HOME` をその配下の `ndk/30.0.16248370` に設定します。APK のパッケージングには JDK 27（`JAVA_HOME` を設定し `bin` を `PATH` へ追加）、SDK platform 37.2、build-tools 37.0.0 が必要です。Gradle Wrapper はリポジトリに同梱されています。

[Gradle 9.8.2 互換性表](https://docs.gradle.org/9.8.2/userguide/compatibility.html#java_runtime)により Wrapper が JDK 27 で動作することが確認されています。[Android Gradle Plugin 9.4](https://developer.android.com/build/releases/agp-9-4-0-release-notes) の最低要件は JDK 17 です。本プロジェクトは AGP 9.4.1 を採用しており、Java と Kotlin のバイトコードは引き続き JVM 17 を対象に生成します。

```sh
cargo install cargo-ndk --locked --version 4.1.2
rustup target add aarch64-linux-android x86_64-linux-android
sdkmanager --sdk_root="$ANDROID_HOME" --channel=0 "platforms;android-37.2" "build-tools;37.0.0" "ndk;30.0.16248370"
```

`xtask package` は NDK の CMake ツールチェーンを Cargo へ引き渡し、ABI と API 28 はいずれも cargo-ndk のターゲット設定を踏襲します。`shaderc` のように Cargo ビルドスクリプトから CMake を呼び出す依存関係も同じ構成を使用します。

APK をパッケージングする前に、[モバイルの二段階パッケージングと入力](#モバイルの二段階パッケージングと入力)に沿って KiriKiri の 2 つのホスト入力を準備してください。APK にネイティブコアは含まれません。[Impacto](https://github.com/Project-Shinkirou/impacto) や [Ren’Py](https://github.com/Project-Shinkirou/renpy) などのコアは各自のリポジトリで `aarch64-linux-android` 用と `x86_64-linux-android` 用の独立 ZIP を個別に生成します。インストール時は実行プロセスの ABI と一致する ZIP を使用してください。

Manager のテスト APK・公開 APK のいずれも[本番署名](../../xtask/README.md#android-signing)を使用します。署名資材がない環境では cargo-ndk で Manager のネイティブライブラリをコンパイルできます。

### Apple

macOS 上で Xcode をインストールし、`xcode-select` で選択してライセンスに同意します。最小デプロイバージョンは macOS 13 および iOS 16 です。macOS は `x86_64-apple-darwin` または `aarch64-apple-darwin`、iOS 実機は `aarch64-apple-ios`、シミュレーターは `aarch64-apple-ios-sim` または `x86_64-apple-ios` の Rust ターゲットを導入します。

Linux から macOS デスクトップ版 Manager をクロスビルドする場合は、Buildx 付き Docker、cross 0.2.5、apple-codesign 0.29.0（`rcodesign`）が必要です。[Xcode](https://developer.apple.com/download/all/) を入れた macOS 上で `xcrun --sdk macosx --show-sdk-path` により SDK を確認して非公開で転送し、`SDKSettings.json`、`System/`、`usr/` を含む展開先ディレクトリを `SHINKI_APPLE_SDK_DIR` に設定します。ターゲットごとに非公開イメージを作成し、SDK や SDK を含むイメージを公開しないでください。iOS パッケージの作成には macOS 上の Xcode が必須です。

固定版 [Buildx v0.38.1 Linux x86_64 バイナリー](https://github.com/docker/buildx/releases/download/v0.38.1/buildx-v0.38.1.linux-amd64) の SHA-256 は `e25d5cd675092bb5d1d03632fdc46cdf3fede7b514dc5f023a105e00d3ce5ad4` です。ハッシュ確認後、専用 Docker 設定の `$DOCKER_CONFIG/cli-plugins/docker-buildx` へ配置して実行権限を付与すれば sudo 不要で利用できます。`docker buildx version` で確認し、イメージ作成前に `/` へ 8 GiB 以上の空き容量を確保してください。

```sh
cargo xtask apple-image --target aarch64-apple-darwin
cross build --locked --release --target aarch64-apple-darwin -p shinki-emu-manager
```

#### iOS ベースパッケージとコア組み込み

実機は `aarch64-apple-ios`、シミュレーターは `aarch64-apple-ios-sim` または `x86_64-apple-ios` を指定します。`cargo xtask package` は既定で `--bundled-cores none` を使用し、署名済みの 0 コアベースパッケージを生成します。Manager はアプリバンドル内の署名済みマニフェストに記載された ABI v4 Framework のみを読み込み、実行時に iOS コアをダウンロードしません。

まず前述の手順で `cargo-about` を導入します。実機用・シミュレーター用のベースパッケージはいずれも ad hoc 署名され、パッケージング時に Apple の署名資格情報は読み込まず、プロビジョニングプロファイルも内蔵しません。

```sh
target=aarch64-apple-ios
version=0.1.0-qa.1
cargo xtask package \
  --target "$target" --manager --version "$version" --out ".work/ios-base-$target"
```

シミュレーターは `ShinkiEMU-simulator-test.app`、実機は `Payload/ShinkiEMU.app` を含む `*-device-sideload.ipa` を出力します。コアを組み込むには、`shinki-pack` をビルドして対象アーキテクチャの v2 コア ZIP（対象一覧は [`build/cores.toml`](../../build/cores.toml) の `ios_framework = true` 項目を参照）をベース IPA へ組み込むか、`.github/workflows/assemble-mobile.yml` でクラウド組み込みを行います（詳細は[モバイル向けプレイ＆コア組み込みガイド](mobile-guide.md)を参照）。

```sh
cargo build --locked --release -p shinki-emu-pack
./target/release/shinki-pack assemble \
  --base ".work/ios-base-$target/ShinkiEMU-${version}-ios-aarch64-device-sideload.ipa" \
  --core rfvp-aarch64-apple-ios.zip \
  --codesign-identity - \
  --out ".work/ShinkiEMU-${version}-ios-assembled.ipa"
./target/release/shinki-pack verify ".work/ShinkiEMU-${version}-ios-assembled.ipa"
```

サイドロード前に、ご自身の署名 ID と対応するプロビジョニングプロファイルでアプリ本体およびすべての内蔵 Framework を再署名してください。`ios.json` 内のハッシュは配布時の原本に対応するため、再署名前に元の IPA を検証してください。

検証時は、まず Manager の起動やゲームスキャンでコアが読み込まれないことを確認します。次に各コアで動作確認済みのサンプルを用いて ABI v4 と初回フレームを確認し、同一プロセス内でゲームを閉じて再度開きます。ログに dyld エラーや Objective-C クラス名の衝突がないことも確認してください。

### OpenHarmony Manager

DevEco Studio に付属する OpenHarmony Native SDK 5.0.5（API 17）を使用します。Rust ターゲット `aarch64-unknown-linux-ohos` を導入し、`OHOS_SDK_NATIVE` を `sdk/default/openharmony/native` に設定します。HAP を作成する際は、`SHINKI_EMU_OHOS_SIGNING_DIR` にリポジトリ外のディレクトリを指定します。パッケージングツールは SDK リンカーを設定し、既定の `--bundled-cores none` によって SDK テスト PKI 署名の 0 コアベース HAP を生成します。市販端末へのインストールや実機起動は未検証です。

Manager `0.4.0` 以降、OpenHarmony ホストは **`wgpu 30.0.1`**（EGL/GLES）および **`FemtoVGWGPURenderer`** によるハードウェアアクセラレーションに対応しており、GPU の初期化や描画で異常が発生すると自動でソフトウェアレンダラーへフォールバックします。デバッグやドライバー不具合の切り分けでソフトウェア描画を強制する場合は、環境変数 `SHINKI_EMU_OHOS_SOFTWARE=1` を設定してください（設定画面からもソフトウェア描画へ切り替えられます）。

#### HAP 対応コア一覧と実機検証

[`build/cores.toml`](../../build/cores.toml) で現在 `ohos_hap` に対応しているコアは次の 4 つです。

- `shinki.emu.musica`（`libshinki_emu_core_musica.so`）
- `shinki.emu.cmvs`（`libshinki_emu_core_cmvs.so`、`arm64-v8a` 限定）
- `shinki.emu.adv32`（`libshinki_emu_core_adv32.so`、`arm64-v8a` 限定）
- `shinki.emu.lucifen`（`libshinki_emu_core_lucifen.so`、`arm64-v8a` 限定）

Manager はバンドル内の署名済みマニフェストに従い、OS がインストールした同ディレクトリまたは同一 HAP から ABI v4 コアを解決します。書き込み可能なリソースから実行パスを指定することはできません。[OpenHarmony musl ローダー](https://github.com/openharmony/third_party_musl/blob/OpenHarmony-5.0.0-Release/ldso/linux/dynlink.c)は直接読み込む HAP エントリーに無圧縮かつページ境界整列を要求し、アプリのリンカー名前空間が `DT_NEEDED` に従って共有依存を解決します。

組み込みおよびパッケージング時には、署名証明書、署名プロファイル、バージョン、ソースコミット、ABI、ELF エントリーポイント、および同梱ライブラリ・全リソースのハッシュを照合します。同名かつ同一内容の共有依存は 1 回だけ収録し、同名で内容が異なる場合は組み込みを拒否します。`ohos.json` とリリース記録は `bundled_cores` 配列に各コアの出自を、`native_libraries` に Manager・コア・共有依存のパスと SHA-256 を記載し、署名済み HAP のハッシュも記録します。

専用の ARM64・API 12 以降の端末で、Vulkan/GLES、音声出力、開発者デバッグが利用可能かつ SDK テスト PKI を信頼済みであることを確認します。端末がテスト署名を拒否した場合はインストールを中止し、端末の信頼設定を変更しないでください。SDK の `hdc` を `PATH` に追加したうえで、まず 0 コアのベース HAP をビルドし、`shinki-pack assemble`（`--ohos-*` 署名引数は[CLI・環境変数リファレンス](cli-reference.md)を参照）または `.github/workflows/assemble-mobile.yml` で必要なコアを組み込みます。

```powershell
$version = '0.1.0-qa.1'
cargo xtask package --target aarch64-unknown-linux-ohos --manager --version $version --out .work/ohos-base-qa
```

ベースビルドとコア組み込みが完了したら検証機を接続し、`hdc list targets` から端末 ID を確認して `$device` に設定します。

```powershell
$hap = ".work/ShinkiEMU-${version}-ohos-arm64-v8a-assembled.hap"
hdc -t $device install $hap
```

`hdc` がインストール成功を返したら、デバッグモードで起動します。

```powershell
hdc -t $device shell aa start -D -a EntryAbility -b org.shinkirou.shinkiemu
```

以下では Musica コアを例に実機検証手順を示します（他の組み込み OHOS コアも同様の遅延読み込みと描画検証フローに従います）。

1. 起動時に DevEco ネイティブデバッガーをアタッチします。プロセス再開前に 1 回、コア一覧を開いて正規所有の Musica ゲームをスキャンした後に 1 回、それぞれ LLDB で `image list -f` を実行します。どちらにも `libshinki_emu_core_musica.so` が含まれず、`filesDir/ShinkiEMU/diagnostics` 内の今回ログにも `shinki.emu.ohos.core_open` が出ていないことを確認します。
2. 手動で Musica を選ぶ場合は、先にコア設定を開かないでください。原版 PAZ/SC ファイルと有効な非公開 `key.toml` でゲームを起動します。`shinki.emu.ohos.core_open` が 1 回出力された後、インストール先パスから `shinki.emu.musica`・ABI 4 を読み込んだことを示す `shinki.emu.ohos.core_abi_ready` が出力され、この時点で `image list -f` に同ライブラリが現れます。
3. 判別可能なゲーム画面まで進め、BGM やボイスが再生されることと `shinki.emu.ohos.audio_started` を確認します。同一 Manager プロセス内でゲームを閉じて再度開き、モジュールを再読み込みせずに再生が復帰することを確認します。端末、OS バージョン、結果を記録し、鍵やゲームデータは共有しないでください。

#### x86_64 シミュレーターでのローカル QA

専用の HarmonyOS x86_64 シミュレーターで検証する場合は、ローカルの `x86_64-unknown-linux-ohos` Manager ターゲットで 0 コアベース HAP をビルドし、同アーキテクチャの Musica コアパッケージを組み込みます（`cmvs`、`adv32`、`lucifen` はマニフェスト上 `arm64-v8a` 限定）。このターゲットはホスト CI、公開リリース、公開コアカタログには含めず、HAP と `ohos.json` は内部のみで管理します。

x86_64 sysroot ライブラリと `libc++_shared.so` を含む DevEco OpenHarmony API 26 Native SDK を用意し、前述のとおり `OHOS_SDK_NATIVE`、非公開署名ディレクトリ、`cargo-about` を構成します。

x64 Visual Studio 開発者ターミナル上で、コミット済みワークツリーから実行します。

```powershell
rustup target add --toolchain stable x86_64-unknown-linux-ohos
cargo xtask package --target x86_64-unknown-linux-ohos --manager --version 0.1.0-qa.1 --out .work/ohos-x64-qa
```

生成される HAP のファイル名には `ohos-x86_64-local-qa` が含まれます。インストール前に、独立した書き込みデータ領域を持ち、ゲスト ABI が x86_64、SDK テスト PKI 信頼済み、デバッグ・グラフィックスドライバー・音声が利用可能な API 26 シミュレーターインスタンスを新規作成する承認を得てください。インストール時はそのインスタンスの `hdc` 識別子を指定し、署名が拒否された場合は直ちに中止します。イメージ名に `x86` とあってもゲスト ABI の証明にはならず、API 26 ツールチェーンでターゲットを認識できることも API 17 イメージの動作保証にはなりません。パッケージング成功や Manager UI の起動だけでは、ゲーム画面・音声の検証代わりにはなりません。

## ビルド、チェック、テスト

Manager リポジトリのルートで `shinki-emu-manager` とモバイル組み込みツール `shinki-pack` をビルドします。

```sh
cargo build --locked --release -p shinki-emu-manager
cargo build --locked --release -p shinki-emu-pack
cargo check --locked -p shinki-emu-manager
cargo test --locked -p xtask
```

特定のネイティブターゲットを指定する場合は `--target <triple>` を渡します。ホスト側のテストは該当機能を実装するクレートを直接指定して実行します。ローカルビルドのバリアントは Cargo feature で切り替えられます（例：Manager に `--features no-core-download`）。Manager の製品バージョンは `SHINKI_EMU_PRODUCT_VERSION` で指定でき、未指定時はパッケージバージョンが使われます。

Android ホストライブラリのみをビルドする場合は cargo-ndk で API 28 を指定します（以下は ARM64 の例）。

```sh
cargo ndk -t arm64-v8a -P 28 build --locked --release -p shinki-emu-manager --lib
```

デスクトップと Android では、実行中プロセスのターゲットに一致する v2 コア ZIP をインポートできます。利用可能な実装と Android context 要件はパッケージ内マニフェストで宣言されるため、ローカル取り込みやサードパーティー配布のために Manager のコア一覧を変更する必要はありません。iOS と OHOS は署名済みアプリバンドル内マニフェストに記載されたコアのみを読み込み、0 コアの空ベースパッケージおよび `shinki-pack` 組み込み済みのマルチコアパッケージの両方に対応します。[`build/cores.toml`](../../build/cores.toml) は公式ビルドターゲットの記録であり、実行時の許可リストではありません。ビルド可能であることとゲームの動作確認済みであることは別問題です。

デスクトップでの描画検証を行う場合は、対応するコアリポジトリから対象プラットフォーム用 ZIP を取得し、`CORE_ZIP` と `GAME_DIR` を設定してヘッドレス検証ツールを実行します。

```sh
cargo run --locked --release -p shinki-emu-headless -- \
  run --core "$CORE_ZIP" --game-dir "$GAME_DIR" --frames 60 --output .work/acceptance
```

メタデータスナップショットの検証・生成には `cargo xtask metadata` サブコマンドを使用します。

```sh
cargo xtask metadata validate
cargo xtask metadata build --out .work/metadata-snapshot
cargo xtask metadata build-runtime --out .work/metadata-runtime
```

`build` は完全なスナップショットを生成し、`build-runtime` は旧 v1 コアパッケージを除いた v2 ランタイムデータストリームのみを生成します。詳細仕様は[メタデータとパッチ投稿](metadata.md)を参照してください。

### コンパイル時に組み込むストアプラグイン

Manager は既定で `store-steam`、`store-dlsite`、`store-dmm` を有効にします。Steam のみを有効にする場合は Cargo に `--no-default-features --features store-steam` を渡します。新しいストアを追加するには、`shinki-emu-store` trait を実装するクレートを作成し、任意の依存関係と feature を接続したうえで `manager_app/store.rs` へ登録します。ストアプラグインは不透明なプラン、認証情報を含まない固定エラー、およびアカウント所有作品一覧を返します。一時ファイルは渡された `.shinki/store/<provider>/` へ書き込み、認証情報は `SecretStore` に保存します。

## コアのビルドと供給元の更新

自社コアは [Musica](https://github.com/Project-Shinkirou/shinki-emu-musica)、[CMVS](https://github.com/Project-Shinkirou/shinki-emu-cmvs)、[ADV32](https://github.com/Project-Shinkirou/shinki-emu-adv32)、[Lucifen](https://github.com/Project-Shinkirou/shinki-emu-lucifen) の各リポジトリで保守されています。サードパーティー製コアは [`build/core-producers.toml`](../../build/core-producers.toml) が指定する組織 fork を使用します。たとえば Musica の作業コピーでは次のようにビルド・テストします。

```sh
cargo build --locked --release -p shinki-emu-core-shinki-emu-musica
cargo test --locked -p shinki-emu-musica --lib
```

アダプター、CoreKit 固定コミット、ネイティブ依存関係、ライセンス、`Cargo.lock` はすべて各コアリポジトリが管理します。リリース前にはビルドに使用したコミットが公開取得可能であることを確認してください。独立コアの追加・更新に Manager 側の変更は不要です。公式ビルド行列やモバイル宿主入力を更新する場合のみ [`build/cores.toml`](../../build/cores.toml) や [`build/core-producers.toml`](../../build/core-producers.toml) を更新します。

### 上流およびコア Fork のローカルデバッグ

変更とビルドは対象コアリポジトリのローカル作業コピー内で実施します。独立コアパッケージを検証する際は、生成した v2 ZIP をローカルの Manager へ直接インポートするか、[ヘッドレスランナー](headless.md#ビルドとコア実行)へ渡して自動描画チェックを実行します。iOS や OpenHarmony のモバイル構成を検証する場合は、まず `cargo xtask package`（既定の `--bundled-cores none`）で 0 コアベースパッケージを生成し、ローカルビルドした `shinki-pack`（`cargo build --locked --release -p shinki-emu-pack`）で対象コア ZIP を組み込んで `shinki-pack verify` を実行します。これにより正式組み込みと同一のマニフェストおよびハッシュ照合経路で検証できます。

## マトリクスと CI

```sh
cargo xtask matrix
cargo xtask matrix --json --ci --since origin/main
cargo xtask ci --target x86_64-pc-windows-msvc --component manager --report .work/reports/manager-windows.json
```

`matrix` は Manager と各コアのターゲット対応状況とブロック理由を表示します。`matrix --json` と `ci` は Manager の行のみを扱います。ARM64 行がユニバーサル APK を担当する場合、`--ci` は重複する Android x86_64 行を除外します。`--since` は変更の影響を受ける行のみを残します。審査済みのモバイル入力がない環境では CI は Manager のコンパイルのみを行い、インストール可能な署名パッケージは生成しません。OpenHarmony は DevEco を導入したローカル環境またはリリースワークフローで処理します。各コアの CI はそれぞれのリポジトリで実行されます。

## アプリアイコン

**アプリアイコン**：Windows、macOS、iOS、Android、Linux のパッケージは `Assets/Branding/shinkiemu-icon.svg` を使用します。Android のアダプティブアイコンは前景と背景を分けて描画し、OpenHarmony は引き続き専用のアイコンリソースを使用します。詳細は[ブランドガイドライン](../../Assets/Branding/BRANDING.md)を参照してください。

## パッケージングとリリース

パッケージングコマンド、署名、二段階モバイル組み込み、外部コアのバージョン規則、公開条件はメンテナー手順書の[パッケージングとリリース](release-runbook.md#パッケージングとリリース)を参照してください。

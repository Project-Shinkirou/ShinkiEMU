---
title: ソースからのビルド
description: Cargo によるローカルビルド、固定されたネイティブ依存関係、対応ビルド行列。
---

# ソースからのビルド

ShinkiEMU リポジトリでは Manager をビルドします。ネイティブコアのビルド、テスト、パッケージングは、それぞれのコアを管理するリポジトリで行います。公開手順と過去の配布内容は[リリース・メンテナー手順書](release-runbook.md)、フレーム検証やリプレイ、UI 撮影は[ヘッドレス実行](headless.md)をご覧ください。

## ゲームディレクトリ内の保存先

ShinkiEMU がゲームディレクトリ内に書き込むファイルは `<game>/.shinki/` 配下に置きます。Musica のセーブは `musica/saves/`、ダウンロードしたパッチは `patch/`、処理中のファイルは `staging/`、元ファイルとマニフェストは `backup/<id>/`、上書き適用の結果は `patch-result.json` に保存します。パスを検証し、ディレクトリのリンクはたどりません。サードパーティー製コアは上流の保存規約に従います。

## 入力と依存関係

Manager は [Cargo.toml](../../Cargo.toml) と [Cargo.lock](../../Cargo.lock) で、公開されている [ShinkiEMU CoreKit](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit) の ABI、SDK、共通ライブラリを同じコミットに固定します。コアのランタイムは Manager の Cargo 依存関係に含まれません。[コア定義](../../build/cores.toml)は対応ターゲットと読み込み方針、[コアの供給元](../../build/core-producers.toml)は組織 fork の URL と審査済みコミットを記録します。[Manager の依存関係](../../build/dependencies.toml)と[ターゲット定義](../../build/targets.toml)も参照してください。

`git clone --recurse-submodules https://github.com/Project-Shinkirou/ShinkiEMU` でクローンします。既存のクローンでは `git submodule update --init --recursive` でワークスペースの `ThirdParty/cpal` パッチを初期化します。Git と rustup を導入し、[`rust-toolchain.toml`](../../rust-toolchain.toml) が指定する Rust 1.99.1 を使います。対象の Rust ターゲットと、必要なネイティブコンパイラー、CMake、Ninja、SDK を用意してください。

CoreKit のビルドヘルパーは固定リビジョンの vcpkg を `.work/vcpkg` に用意し、マニフェストと triplet ごとに `.work/vcpkg-installs/<triplet>-<key>/installed/` にインストールします。キャッシュは `.work/vcpkg-downloads/` と `.work/vcpkg-binary-cache/` にあります。固定リビジョンの vcpkg を共有するには `SHINKI_EMU_VCPKG_ROOT` を指定します。ホストのシステムパッケージと SDK は別途導入します。コア固有の依存関係は各コアのビルド手順に従ってください。

パッケージング、`ci` の実行、リリースの準備に先立ち、ホストにライセンス収集ツールを導入します。

```sh
cargo install cargo-about --version 0.9.3 --locked --features cli --bin cargo-about
```

### モバイル用の入力

署名するモバイルパッケージは、各コアのビルドで生成した入力を非公開のビルド環境で組み込みます。`SHINKI_EMU_CORE_INPUTS` に入力を配置したディレクトリ、`SHINKI_EMU_CORE_INPUT_LOCK` に別途審査した JSON ファイルを指定します。ロックの `schema` は `shinki.emu.core-input-lock.v1` で、`receipts` は入力ルートからの相対パスと、その受領書の SHA-256 の対応表です。受領書だけでは入力を信頼できません。ロックは配布された入力とは別に管理します。

| 対象 | ロックに記録する受領書 | Manager が検証する入力 |
| --- | --- | --- |
| Android | `android-host/<core>/host.json` | `kirikiroid2-web` と `krkr2` の Java、AIDL、JAR、ライセンス。供給元と `host_commit`、Activity アダプター、各ファイルのハッシュを Gradle の実行前に照合 |
| iOS、OpenHarmony | `<target>/<plugin_id>/origin.json` | 対象用にリンク済みの ABI v3 ライブラリ、`core.json`、リソース、ライセンス、必要な共有依存。ターゲット、供給元、コミット、マニフェストと各ファイルのハッシュを照合 |

iOS と OpenHarmony の入力は `signed-input` モードで生成し、Manager 側で最終バンドルを署名します。Manager はコアを再ビルド・再リンクしません。生成手順は [CoreKit のコアビルド仕様](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit/tree/main/tools/core-ci)を参照してください。

### Windows x64

Visual Studio の C++ ツール、CMake、Ninja、NASM を導入します。Cargo とパッケージングは x64 開発者シェル（`vcvars64.bat`、PowerShell なら `Launch-VsDevShell.ps1 -Arch amd64`）で実行します。`VCRUNTIME140.dll` などの MSVC 再頒布ファイルは `%VCToolsRedistDir%\x64` から取得します。

Impacto と KiriKiri を同一プロセスで使う場合、Windows は同じファイル名の DLL を再利用するため、両コアの `fmt.dll` の ABI を揃えてください。Impacto では [#37](https://github.com/Project-Shinkirou/ShinkiEMU/issues/37) の対策に fmt 11.2.0 を使います。

### Linux デスクトップ

Ubuntu 24.04 ではデスクトップビルドに必要な開発パッケージを導入します。

```sh
sudo apt-get install -y --no-install-recommends build-essential cmake ninja-build pkg-config nasm yasm patchelf autoconf automake libtool libltdl-dev autoconf-archive python3-jinja2 python3-venv libxtst-dev libxxf86vm-dev libxinerama-dev bison flex gperf libssl-dev libasound2-dev libudev-dev libx11-dev libx11-xcb-dev libxcb1-dev libxrandr-dev libxi-dev libxcursor-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libfontconfig1-dev libegl1-mesa-dev libgl1-mesa-dev libvulkan-dev libgtk-3-dev libwebkit2gtk-4.1-dev mesa-vulkan-drivers xvfb xauth unzip jq
```

RFVP 側のビルドでは `pkg-config` で GStreamer と GLib を検出します。コア ZIP にはこれらのライブラリを同梱しません。実行先の Ubuntu には `libgstreamer1.0-0 libgstreamer-plugins-base1.0-0 libglib2.0-0t64 gstreamer1.0-plugins-base gstreamer1.0-plugins-good gstreamer1.0-libav` を導入します。t64 移行前のリリースでは `libglib2.0-0` を使います。

グラフィックスドライバーを備えた X11 または Wayland 環境で、展開した Manager ディレクトリから `./shinki-emu-manager` を実行します。ディストリビューションの glibc、libstdc++、fontconfig、udev、ALSA と、ストアへのサインインに使う GTK 3、WebKitGTK 4.1 が必要です（Ubuntu では `libwebkit2gtk-4.1-0` を入れると GTK 3 も入ります）。Impacto は `libdrm2` も必要です。KiriKiri2 はシステムの OpenGL、X11、OpenMP、Pango、GTK を使います（Ubuntu 24.04 では `libgl1 libglx0 libopengl0 libx11-6 libgomp1 libpangocairo-1.0-0 libpangoft2-1.0-0 libgtk-3-0t64`）。

### Android

ユニバーサル Manager APK には cargo-ndk 4.1.2 と両方の Rust ターゲットが必要です。`ANDROID_HOME` を SDK ディレクトリに、`ANDROID_NDK_HOME` をその中の `ndk/30.0.16248370` に設定します。APK のパッケージングには JDK 27（`JAVA_HOME` とその `bin` を `PATH` に設定）、SDK platform 37.2、build-tools 37.0.0 が必要です。Gradle Wrapper はリポジトリに含まれています。

[Gradle 9.8.2 の互換性表](https://docs.gradle.org/9.8.2/userguide/compatibility.html#java_runtime)では JDK 27 で Wrapper を実行できます。[Android Gradle Plugin 9.4](https://developer.android.com/build/releases/agp-9-4-0-release-notes) の最低要件は JDK 17 です。本プロジェクトは AGP 9.4.1 を使い、Java と Kotlin のバイトコードは引き続き JVM 17 を対象とします。

```sh
cargo install cargo-ndk --locked --version 4.1.2
rustup target add aarch64-linux-android x86_64-linux-android
sdkmanager --sdk_root="$ANDROID_HOME" --channel=0 "platforms;android-37.2" "build-tools;37.0.0" "ndk;30.0.16248370"
```

APK を作る前に、[モバイル用の入力](#モバイル用の入力)に沿って KiriKiri の両ホスト入力を用意します。Manager の APK にはネイティブコアを組み込みません。[Impacto](https://github.com/Project-Shinkirou/impacto) や [Ren’Py](https://github.com/Project-Shinkirou/renpy) などの単独コアは、それぞれのリポジトリで `aarch64-linux-android` と `x86_64-linux-android` 用に別々の ZIP を作ります。対象プロセスと同じ ABI の ZIP を使用してください。Gradle で署名するのは APK です。

### Apple

ネイティブビルドには Xcode をインストールし、`xcode-select` で選択してライセンスに同意します。最小バージョンは macOS 13 と iOS 16 です。macOS は `x86_64-apple-darwin` または `aarch64-apple-darwin`、iOS 実機は `aarch64-apple-ios`、シミュレーターは `aarch64-apple-ios-sim` または `x86_64-apple-ios` の Rust ターゲットを導入します。

Linux からデスクトップ macOS Manager をビルドする場合は、Docker と Buildx、cross 0.2.5、apple-codesign 0.29.0（`rcodesign`）を用意します。macOS 上の [Xcode](https://developer.apple.com/download/all/) から `xcrun --sdk macosx --show-sdk-path` で SDK を探し、非公開で転送します。`SHINKI_APPLE_SDK_DIR` を、展開した `SDKSettings.json`、`System/`、`usr/` を含むディレクトリに設定し、ターゲット用のイメージを作ります。SDK とそれを含むイメージは公開しないでください。iOS のパッケージングには macOS の Xcode が必要です。

Linux x86_64 用の固定版 [Buildx v0.38.1 バイナリー](https://github.com/docker/buildx/releases/download/v0.38.1/buildx-v0.38.1.linux-amd64) の SHA-256 は `e25d5cd675092bb5d1d03632fdc46cdf3fede7b514dc5f023a105e00d3ce5ad4` です。ダウンロードを確認してから、専用の Docker 設定の `$DOCKER_CONFIG/cli-plugins/docker-buildx` に実行権限を付けて配置できます。sudo は不要です。`docker buildx version` で確認し、イメージの作成に備えて `/` に 8 GiB 以上の空きを確保します。

```sh
cargo xtask apple-image --target aarch64-apple-darwin
cross build --locked --release --target aarch64-apple-darwin -p shinki-emu-manager
```

#### iOS テスト配布

[`build/cores.toml`](../../build/cores.toml) の `ios_framework` が指定する全コアについて、対象に合わせた[リンク済み入力](#モバイル用の入力)を用意します。実機は `aarch64-apple-ios`、シミュレーターは `aarch64-apple-ios-sim` または `x86_64-apple-ios` を選びます。Manager はアプリ内の署名済み ABI v3 フレームワークだけをロードします。コアをダウンロードしたり、静的コアに切り替えたりはしません。

上記の手順で `cargo-about` を導入します。実機向けには `SHINKI_EMU_IOS_SIGN_IDENTITY` に Apple Development の署名 ID を指定し、対応する秘密鍵をキーチェーンに入れます。`SHINKI_EMU_IOS_PROVISIONING_PROFILE` に `org.shinkirou.shinkiemu` とテスト端末に対応する開発用プロファイルを、`SHINKI_EMU_IOS_ENTITLEMENTS` にそのプロファイルに合った権限ファイルを指定します。シミュレーターは ad hoc 署名を使うため、これらの入力は不要です。

```sh
target=aarch64-apple-ios-sim
version=0.1.0-qa.1
cargo xtask package \
  --target "$target" --manager --version "$version" --out ".work/ios-test-$target"
```

シミュレーターの出力は `ShinkiEMU-simulator-test.app` です。実機用の `*-device-test.ipa` には `Payload/ShinkiEMU.app` とアプリ内の `embedded.mobileprovision` が入ります。各フレームワークを先に署名し、その後にアプリを署名します。`ios.json` には Manager のコミットとは別に各コアの出所とハッシュを記録し、実際のパッケージと照合します。

Manager の起動やスキャンではコアがロードされないことを確認します。各コアで動作実績のあるゲームを開き、ABI v3 と最初のフレームを確認してから、同じプロセスでゲームを開き直します。ログに dyld エラーや Objective-C クラスの重複がないことも確認します。

### OpenHarmony Manager

DevEco Studio と付属の OpenHarmony Native SDK 5.0.5（API 17）を使います。Rust ターゲット `aarch64-unknown-linux-ohos` を導入し、`OHOS_SDK_NATIVE` を `sdk/default/openharmony/native` に設定します。HAP を作るには `SHINKI_EMU_OHOS_SIGNING_DIR` にリポジトリ外のディレクトリを指定します。パッケージャーは SDK のリンカーを設定し、SDK のテスト PKI で署名した HAP を生成します。HAP は実験用で、市販端末へのインストールと実機起動は未確認です。

#### HAP のコア一覧と Musica の実機テスト

[`build/cores.toml`](../../build/cores.toml) の `ohos_hap` でコアのライブラリ名を指定します。`abis` で `arm64-v8a` または `x86_64` に限定でき、省略すると両 ABI が対象になります。対象 ABI に含める全コアの[リンク済み入力](#モバイル用の入力)を用意します。外部コアを追加するのは上流が HarmonyOS に対応している場合だけです。Manager は自身に組み込まれた一覧から、OS がインストールした自身のライブラリと同じディレクトリ、または同じ署名済み HAP 内にある ABI v3 のコアを読み込みます。書き込み可能な展開済みリソースから実行パスを取得しません。[OpenHarmony の musl ローダー](https://github.com/openharmony/third_party_musl/blob/OpenHarmony-5.0.0-Release/ldso/linux/dynlink.c)が HAP から直接読む項目は、非圧縮でページ境界に整列している必要があります。共有依存はアプリのリンカー名前空間で `DT_NEEDED` に従って解決されます。

パッケージング時に署名証明書とプロファイル、バージョン、ソースコミット、ABI、ELF エントリーポイント、同梱ライブラリとリソースのハッシュを検証します。同じ名前と内容の共有依存は一度だけ収録し、同名で内容が異なる場合は拒否します。`ohos.json` とリリース記録は Manager のコミット、`bundled_cores` に各コアの出所とコミット、`native_libraries` に Manager とコアおよび共有依存のパスと SHA-256 を記録します。

API 12 以降の専用 ARM64 端末を用意し、Vulkan、音声出力、開発者デバッグ、SDK テスト PKI への既存の信頼設定を確認します。テスト署名が拒否されたらそこで止め、端末の信頼設定は変更しません。SDK の `hdc` を `PATH` に追加し、PowerShell で HAP を作ります。

```powershell
$version = '0.1.0-qa.1'
cargo xtask package --target aarch64-unknown-linux-ohos --manager --version $version --out .work/ohos-musica-qa
```

パッケージングが成功したらテスト端末を接続し、`hdc list targets` に表示される対象端末のキーを `$device` に設定します。

```powershell
$hap = ".work/ohos-musica-qa/ShinkiEMU-${version}-ohos-arm64-v8a-debug-test-signed.hap"
hdc -t $device install $hap
```

`hdc` がインストールの成功を報告してから、デバッグモードで起動します。

```powershell
hdc -t $device shell aa start -D -a EntryAbility -b org.shinkirou.shinkiemu
```

1. 起動時に DevEco のネイティブデバッガーを接続します。実行を再開する前と、コア一覧を開いて正規に入手した Musica ゲームをスキャンした後に、LLDB の `image list -f` を実行します。どちらにも `libshinki_emu_core_musica.so` が表示されず、`filesDir/ShinkiEMU/diagnostics` の今回のログに `shinki.emu.ohos.core_open` がないことを確認します。
2. 必要ならコア設定を開かずに Musica を選びます。元の PAZ/SC と有効な非公開 `key.toml` を使って再生します。`shinki.emu.ohos.core_open` が一度出た後、インストール先から `shinki.emu.musica` を ABI 3 で開いた `shinki.emu.ohos.core_abi_ready` が出ることを確認します。この時点で `image list -f` にライブラリが表示されます。
3. 起動画面を進め、ゲーム画面が表示されて音楽や音声が聞こえることを確認し、`shinki.emu.ohos.audio_started` と照合します。同じ Manager プロセスでゲームを閉じて再度開き、ライブラリを再ロードせず再生が始まることを確認します。端末、OS ビルド、結果を記録し、鍵とゲームデータは共有しません。

#### x86_64 シミュレーターでのローカル QA

x86_64 の sysroot と `libc++_shared.so` を含む DevEco の OpenHarmony Native SDK API 26 を使います。`OHOS_SDK_NATIVE` とテスト署名用ディレクトリを上記のとおり設定し、`cargo-about` と x86_64 用のリンク済みコア入力を用意します。

```powershell
rustup target add --toolchain 1.99.1 x86_64-unknown-linux-ohos
cargo xtask package --target x86_64-unknown-linux-ohos --manager --version 0.1.0-qa.1 --out .work/ohos-x64-qa
```

HAP の名前には `ohos-x86_64-local-qa` が付きます。このターゲットの HAP と `ohos.json` はローカル QA 用です。ホスト CI、リリース、公開コアカタログの対象にはなりません。

## ビルド、チェック、テスト

Manager のリポジトリのルートで `shinki-emu-manager` をビルドします。

```sh
cargo build --locked --release -p shinki-emu-manager
cargo test --locked -p xtask
```

特定のネイティブターゲットには `--target <triple>` を指定し、ホスト上のテストは対象の処理を持つクレートに対して実行します。ローカルビルドの構成は Cargo feature で切り替えます。たとえば Manager に `--features no-core-download` を指定できます。Manager の製品バージョンは `SHINKI_EMU_PRODUCT_VERSION` で上書きでき、省略時は Manager のパッケージバージョンを使います。

Android のホストライブラリを単体でビルドする際は、cargo-ndk で API 28 を指定します。

```sh
cargo ndk -t arm64-v8a -P 28 build --locked --release -p shinki-emu-manager --lib
```

デスクトップと Android では各コアのリポジトリで作成した ZIP をインストールします。Android はプロセスの ABI、ABI v3、マニフェストのハッシュ、`android_dynamic` の最低リリースを照合します。自社コアは検証済みの `source-commit.txt` も必要です。ローカル ZIP の取り込みに公式カタログへの掲載は不要です。iOS と OHOS は署名済みパッケージ内のライブラリだけを読み込み、コアを追加インストールできません。対応ターゲットは [`build/cores.toml`](../../build/cores.toml) で確認できます。ビルド対応はゲームの動作確認とは別です。

### コンパイル時に組み込むストア

Manager は `store-steam`、`store-dlsite`、`store-dmm` を既定で有効にします。Steam のみ有効にするには Cargo に `--no-default-features --features store-steam` を指定します。ストアを追加するには `shinki-emu-store` の trait を実装するクレートを用意し、任意の依存関係と feature を追加して `manager_app/store.rs` に登録します。プロバイダーは不透明なプラン、秘密情報を含まない固定エラー、所有済み作品を返します。一時ファイルは指定された `.shinki/store/<provider>/` に置き、認証情報は `SecretStore` に保存します。

## コアのビルドと供給元の更新

自社コアは [Musica](https://github.com/Project-Shinkirou/shinki-emu-musica)、[CMVS](https://github.com/Project-Shinkirou/shinki-emu-cmvs)、[ADV32](https://github.com/Project-Shinkirou/shinki-emu-adv32)、[Lucifen](https://github.com/Project-Shinkirou/shinki-emu-lucifen) の各リポジトリにあります。サードパーティー製コアは [`build/core-producers.toml`](../../build/core-producers.toml) の組織 fork を使います。たとえば Musica のチェックアウトでは次のようにビルド・テストできます。

```sh
cargo build --locked --release -p shinki-emu-core-shinki-emu-musica
cargo test --locked -p shinki-emu-musica --lib
```

アダプター、CoreKit の固定リビジョン、ネイティブ依存関係、ライセンス、`Cargo.lock` は各コアのリポジトリで管理します。ローカルの依存パッチもコアの作業ツリーに置き、リリース前に公開コミットへ戻します。Manager 側ではコアの ID、対応ターゲット、読み込み方針を `build/cores.toml`、外部コアの供給元と審査済みコミットを `build/core-producers.toml` で更新します。Manager の Cargo マニフェストにコアを追加する必要はありません。

## マトリクスと CI

```sh
cargo xtask matrix
cargo xtask matrix --json --ci --since origin/main
cargo xtask ci --target x86_64-pc-windows-msvc --component manager --report .work/reports/manager-windows.json
```

`matrix` は Manager とコアの対応状況や対象外の理由を表示します。`matrix --json` と `ci` が扱うのは Manager の行だけです。`--ci` は ARM64 行でユニバーサル APK を扱う場合、重複する Android x86_64 の行を除きます。`--since` は変更の影響を受ける行に絞ります。モバイルは審査済み入力がなければ Manager のコンパイルまでで、署名パッケージは別途組み立てます。OpenHarmony はローカルの DevEco で処理します。各コアの CI は供給元のリポジトリで実行します。

## アプリアイコン

Windows、macOS、iOS、Android、Linux の Manager パッケージは `Assets/Branding/shinkiemu-icon.svg` を使用します。Android のアダプティブアイコンは前景を分け、OpenHarmony は専用のアイコンリソースを使用します（[ブランドガイドライン](../../Assets/Branding/BRANDING.md)）。

## パッケージングとリリース

パッケージコマンド、署名、外部コアのバージョン、公開条件は[パッケージングとリリース](release-runbook.md#パッケージングとリリース)を参照してください。

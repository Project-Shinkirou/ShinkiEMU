#!/usr/bin/env bash
# Read-only build of the same Manager tag that starts the GitHub release.
set -euo pipefail
export PATH="$HOME/.cargo/bin:$PATH"
export RUSTUP_TOOLCHAIN=stable
[[ "$METADATA_COMMIT" =~ ^[0-9a-f]{40}$ ]]
# Forgejo mirrors need not duplicate the published Git LFS objects.
git remote add public-fonts https://github.com/Project-Shinkirou/ShinkiEMU.git
git lfs pull --include='Assets/Fonts/*.ttf' --exclude='' public-fonts
git lfs fsck
git init -q .work/shinki-metadata
git -C .work/shinki-metadata fetch -q --no-tags --depth=1 \
  https://github.com/Project-Shinkirou/shinki-metadata.git "$METADATA_COMMIT"
git -C .work/shinki-metadata -c core.autocrlf=false checkout -q --detach FETCH_HEAD
test "$(git -C .work/shinki-metadata rev-parse HEAD)" = "$METADATA_COMMIT"
export SHINKI_EMU_METADATA_DIR="$PWD/.work/shinki-metadata"
rustup update stable --no-self-update
rustc -V
cargo -V

case "$PLATFORM" in
  linux)
    targets=(x86_64-unknown-linux-gnu)
    # Only provision an ephemeral job container. Host runners
    # use their installed development packages.
    if [[ -f /.dockerenv && "$EUID" == 0 ]] && command -v apt-get >/dev/null; then
      apt-get update
      DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
        build-essential cmake ninja-build pkg-config nasm yasm patchelf autoconf \
        automake libtool libltdl-dev autoconf-archive python3-jinja2 python3-venv \
        libxtst-dev libxxf86vm-dev libxinerama-dev bison flex gperf libssl-dev \
        libasound2-dev libudev-dev libx11-dev libx11-xcb-dev libxcb1-dev libxrandr-dev \
        libxi-dev libxcursor-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
        libfontconfig1-dev libegl1-mesa-dev libgl1-mesa-dev libvulkan-dev \
        mesa-vulkan-drivers xvfb xauth unzip jq libglib2.0-dev libgtk-3-dev libwebkit2gtk-4.1-dev
    elif [[ -f /.dockerenv && "$EUID" == 0 && -f /etc/arch-release ]]; then
      pacman -Syu --noconfirm --needed base-devel cmake ninja pkgconf nasm yasm patchelf \
        autoconf-archive python-jinja xorgproto libxtst libxxf86vm libxinerama \
        gperf openssl alsa-lib libx11 libxcb libxrandr libxi libxcursor libxkbcommon \
        libxkbcommon-x11 wayland fontconfig mesa vulkan-headers vulkan-icd-loader \
        unzip jq gtk3 webkit2gtk-4.1
    fi
    pkg-config --modversion gtk+-3.0 webkit2gtk-4.1 alsa libudev
    ;;
  windows)
    targets=(x86_64-pc-windows-msvc)
    # Git Bash on the Windows runner, as used by the native core builds.
    vswhere='/c/Program Files (x86)/Microsoft Visual Studio/Installer/vswhere.exe'
    vs=$("$vswhere" -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath | tr -d '\r')
    test -n "$vs"
    printf '@echo off\r\ncall "%s\\VC\\Auxiliary\\Build\\vcvars64.bat" >nul || exit /b 1\r\n' "$vs" > .work/vc.cmd
    printf 'set %s\r\n' VCToolsRedistDir INCLUDE LIB LIBPATH VCToolsInstallDir WindowsSdkDir WindowsSDKVersion VSINSTALLDIR >> .work/vc.cmd
    MSYS2_ARG_CONV_EXCL='*' cmd.exe /d /c .work\\vc.cmd > .work/vc-env
    while IFS='=' read -r k v; do
      case "$k" in
        VCToolsRedistDir|INCLUDE|LIB|LIBPATH|VCToolsInstallDir|WindowsSdkDir|WindowsSDKVersion|VSINSTALLDIR)
          export "$k=${v%$'\r'}" ;;
      esac
    done < .work/vc-env
    export PATH="$(cygpath -u "$VCToolsInstallDir")/bin/Hostx64/x64:$PATH"
    export SHINKI_EMU_METADATA_DIR="$(cygpath -m "$SHINKI_EMU_METADATA_DIR")"
    ;;
  macos)
    # Build both app bundles on one host for the universal DMG verifier.
    targets=(x86_64-apple-darwin aarch64-apple-darwin)
    export MACOSX_DEPLOYMENT_TARGET=13.0
    unset IPHONEOS_DEPLOYMENT_TARGET
    xcrun --sdk macosx --show-sdk-version
    ;;
  ios)
    targets=(aarch64-apple-ios)
    unset MACOSX_DEPLOYMENT_TARGET
    xcrun --sdk iphoneos --show-sdk-version
    ;;
  ohos)
    targets=(aarch64-unknown-linux-ohos)
    if [[ -z "${SHINKI_EMU_OHOS_CLI_ROOT:-}" ]]; then
      mkdir .work/ohos
      for part in aa ab; do
        curl -fsSL --retry 3 --proto '=https' --proto-redir '=https' --max-time 1200 \
          "https://github.com/ErBWs/ohos-sdk/releases/download/26.0.0.821/ohos-sdk-linux-amd64.tar.gz.$part" \
          -o ".work/sdk.$part"
      done
      sha256sum -c <<'DIGESTS'
4321eb328558169e9531594139910a42b1c88057fb09f852be85ff2487e6adbc  .work/sdk.aa
26e9ae251e761fbc9ec4e7ad780b5b291130e7824af2324167530941e11ad592  .work/sdk.ab
DIGESTS
      cat .work/sdk.aa .work/sdk.ab | tar -xzf - -C .work/ohos
      export SHINKI_EMU_OHOS_CLI_ROOT="$PWD/.work/ohos/command-line-tools"
    fi
    export HOS_SDK_HOME="$SHINKI_EMU_OHOS_CLI_ROOT/sdk"
    export OHOS_SDK_NATIVE="$HOS_SDK_HOME/default/openharmony/native"
    export SHINKI_EMU_OHOS_SIGNING_DIR="$(mktemp -d)"
    ;;
  android-compile)
    targets=(aarch64-linux-android x86_64-linux-android)
    export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-${ANDROID_NDK_ROOT:-${ANDROID_HOME:-}/ndk/30.0.16248370}}"
    grep -Fq '30.0.16248370' "$ANDROID_NDK_HOME/source.properties"
    if ! cargo ndk --version | grep -Fq '4.1.2'; then
      cargo install cargo-ndk --version 4.1.2 --locked --root "$PWD/.work/tools"
      export PATH="$PWD/.work/tools/bin:$PATH"
    fi
    ;;
  web) targets=() ;;
  *) exit 2 ;;
esac

if [[ "$PLATFORM" != web ]]; then
  rustup target add "${targets[@]}"
  if [[ "$PLATFORM" != android-compile ]] && ! cargo-about --version 2>/dev/null | grep -Fq '0.9.3'; then
    cargo install cargo-about --version 0.9.3 --locked --features cli --bin cargo-about --root "$PWD/.work/tools"
    export PATH="$PWD/.work/tools/bin:$PATH"
  fi
fi
export BUILD_STARTED_AT=$(date +%s)
release=(cargo xtask release --component manager --version "$VERSION" --scope all --bundled-cores none)
out=".work/release/$VERSION"
case "$PLATFORM" in
  web)
    bash .github/scripts/build-web.sh
    python3 -B .github/scripts/web_release.py .work/player/web candidate "$SOURCE_COMMIT" "$VERSION"
    ;;
  android-compile)
    # The reviewed Java host inputs and release signing are GitHub-only.
    unset SHINKI_EMU_CORE_INPUTS SHINKI_EMU_CORE_INPUT_LOCK
    cargo xtask ci --target aarch64-linux-android --component manager --report candidate/android.json
    ;;
  *)
    for target in "${targets[@]}"; do
      "${release[@]}" --target "$target"
    done
    if [[ "$PLATFORM" == macos ]]; then
      python3 -B .github/scripts/manager-dmg.py "$out" "$VERSION" "$SOURCE_COMMIT" \
        "$out/ShinkiEMU-Manager-$VERSION-macos-universal.dmg"
    elif [[ "$PLATFORM" == linux ]]; then
      image="$out/x86_64-unknown-linux-gnu/ShinkiEMU-Manager-$VERSION-linux-x86_64.AppImage"
      APPIMAGE_EXTRACT_AND_RUN=1 "$image" --version
      APPIMAGE_EXTRACT_AND_RUN=1 SHINKI_HEADLESS_AUDIO_DEVICE=nullaudiodevice \
        "$image" headless-ui --page library --language zh-CN --output .work/smoke
      test -s .work/smoke/library-zh-CN.png
    fi
    mv "$out" candidate
    ;;
esac
python3 -B .forgejo/receipt.py "${targets[@]}"

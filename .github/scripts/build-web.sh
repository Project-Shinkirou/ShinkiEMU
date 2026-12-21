#!/usr/bin/env bash
set -euo pipefail
export CARGO_TARGET_DIR="$PWD/.work/player"
export CARGO_PROFILE_RELEASE_OPT_LEVEL=1 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=32
mkdir -p "$CARGO_TARGET_DIR"
rustup toolchain install stable --profile minimal --no-self-update
rustup target add wasm32-unknown-unknown wasm32-unknown-emscripten --toolchain stable
curl -fLsS --retry 3 https://github.com/wasm-bindgen/wasm-bindgen/releases/download/0.2.130/wasm-bindgen-0.2.130-x86_64-unknown-linux-musl.tar.gz -o .work/bindgen.tar.gz
echo '9687f3bb551b9f66f37ed32a40d7913a00f7962db653054e56857bc306c3227f  .work/bindgen.tar.gz' | sha256sum -c -
tar -xf .work/bindgen.tar.gz -C .work --strip-components=1 wasm-bindgen-0.2.130-x86_64-unknown-linux-musl/wasm-bindgen
export WASM_BINDGEN="$PWD/.work/wasm-bindgen"
# Both on-demand workers need Emscripten. Pin the SDK as well
# as the compiler to keep player builds reproducible on a cold runner.
git init -q .work/emsdk
git -C .work/emsdk fetch --depth=1 https://github.com/emscripten-core/emsdk.git 9981799f744be74ac67b1c1813ff172f63be0630
git -C .work/emsdk checkout -q --detach FETCH_HEAD
.work/emsdk/emsdk install 6.0.6
.work/emsdk/emsdk activate 6.0.6
set +u
source .work/emsdk/emsdk_env.sh
set -u
export EM_CACHE="$CARGO_TARGET_DIR/web-patch/emcache"
python3 Platforms/Web/web.py build

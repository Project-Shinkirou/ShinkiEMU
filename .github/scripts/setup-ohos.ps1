$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

# Pinned Windows equivalent of the HarmonyOS CLI bundle used by hosted CI.
$version = '26.0.0.821'
$base = "https://github.com/ErBWs/ohos-sdk/releases/download/$version"
$parts = [ordered]@{
    'aa' = 'f0e3873d0d02357b78ccd1d7fc8dde56f4ff951e8ab5660a7bcdf4dc442f7855'
    'ab' = 'ea6c862860843a8e7cf68852d4b793dd64f56826d3b2d4e68bca4c2eba6533cf'
}
$work = Join-Path $env:RUNNER_TEMP 'shinki-ohos'
$bundle = Join-Path $work 'ohos.zip'
New-Item -ItemType Directory -Path $work | Out-Null
$output = [IO.File]::Open($bundle, 'CreateNew')
try {
    foreach ($suffix in $parts.Keys) {
        $part = Join-Path $work "ohos.zip.$suffix"
        curl.exe --fail --location --silent --show-error --proto '=https' --proto-redir '=https' `
            --max-time 1200 --output $part "$base/ohos-sdk-windows-amd64.zip.$suffix"
        if ((Get-FileHash -LiteralPath $part -Algorithm SHA256).Hash -ine $parts[$suffix]) {
            throw "Pinned HarmonyOS CLI archive part $suffix failed SHA-256 verification."
        }
        $inputStream = [IO.File]::OpenRead($part)
        try { $inputStream.CopyTo($output) } finally { $inputStream.Dispose() }
        Remove-Item -LiteralPath $part
    }
} finally { $output.Dispose() }

tar.exe -xf $bundle -C $work
Remove-Item -LiteralPath $bundle
$cli = Join-Path $work 'command-line-tools'
$sdk = Join-Path $cli 'sdk'
$native = Join-Path $sdk 'default/openharmony/native'
foreach ($required in @(
    'tool/node/node.exe', 'hvigor/bin/hvigorw.js', 'ohpm/bin/pm-cli.js',
    'sdk/default/openharmony/native/llvm/bin/clang.exe',
    'sdk/default/openharmony/native/sysroot/usr/lib/aarch64-linux-ohos',
    'sdk/default/openharmony/toolchains/lib/hap-sign-tool.jar',
    'sdk/default/openharmony/toolchains/lib/OpenHarmony.p12'
)) {
    if (!(Test-Path -LiteralPath (Join-Path $cli $required))) {
        throw "The pinned HarmonyOS CLI bundle is missing $required."
    }
}
$meta = Get-Content -Raw -LiteralPath (Join-Path $native 'oh-uni-package.json') | ConvertFrom-Json
"SHINKI_EMU_OHOS_CLI_ROOT=$cli" >> $env:GITHUB_ENV
"HOS_SDK_HOME=$sdk" >> $env:GITHUB_ENV
"OHOS_SDK_NATIVE=$native" >> $env:GITHUB_ENV
"SHINKI_EMU_OHOS_SIGNING_DIR=$(Join-Path $work 'test-signing')" >> $env:GITHUB_ENV
"HarmonyOS CLI $version; OpenHarmony native SDK $($meta.version), API $($meta.apiVersion)" >> $env:GITHUB_STEP_SUMMARY

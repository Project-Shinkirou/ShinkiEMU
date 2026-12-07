$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

# Use the same SDK test PKI as Manager's OpenHarmony base.
$lib = Join-Path $env:HOS_SDK_HOME 'default/openharmony/toolchains/lib'
$tool = Join-Path $lib 'hap-sign-tool.jar'
$work = $env:SHINKI_EMU_OHOS_SIGNING_DIR
$chain = Join-Path $lib 'OpenHarmonyProfileDebug.pem'
$password = '123456'
$alias = 'shinkiemu debug'
$bundle = 'org.shinkirou.shinkiemu'
New-Item -ItemType Directory -Path $work | Out-Null
Push-Location $work
try {
    Copy-Item (Join-Path $lib 'OpenHarmony.p12') 'debug.p12'
    $certs = [regex]::Matches((Get-Content -Raw $chain), '(?s)-----BEGIN CERTIFICATE-----.*?-----END CERTIFICATE-----')
    if ($certs.Count -ne 3) { throw 'Unexpected OpenHarmony debug certificate chain.' }
    Set-Content 'root-ca.cer' $certs[0].Value
    Set-Content 'sub-ca.cer' $certs[1].Value
    $keystore = @('-keystoreFile', 'debug.p12', '-keystorePwd', $password)
    java -jar $tool generate-keypair -keyAlias $alias -keyPwd $password -keyAlg ECC -keySize NIST-P-256 @keystore
    java -jar $tool generate-app-cert -keyAlias $alias -keyPwd $password -signAlg SHA256withECDSA `
        -issuer 'C=CN,O=OpenHarmony,OU=OpenHarmony Team,CN=OpenHarmony Application CA' `
        -issuerKeyAlias 'openharmony application ca' -issuerKeyPwd $password `
        -subject 'C=CN,O=Project-Shinkirou,OU=ShinkiEMU,CN=ShinkiEMU OHOS Debug' -validity 3650 `
        -rootCaCertFile 'root-ca.cer' -subCaCertFile 'sub-ca.cer' -outForm certChain -outFile 'app-cert.cer' @keystore
    $leaf = [regex]::Match((Get-Content -Raw 'app-cert.cer'), '(?s)-----BEGIN CERTIFICATE-----.*?-----END CERTIFICATE-----')
    if (!$leaf.Success) { throw 'Missing generated OpenHarmony application certificate.' }
    $profile = Get-Content -Raw (Join-Path $lib 'UnsgnedDebugProfileTemplate.json') | ConvertFrom-Json -AsHashtable
    $now = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
    $profile['uuid'] = [guid]::NewGuid().ToString()
    $profile['validity'] = @{ 'not-before' = $now; 'not-after' = $now + 3650 * 86400 }
    $profile['bundle-info']['developer-id'] = 'Project-Shinkirou'
    $profile['bundle-info']['bundle-name'] = $bundle
    $profile['bundle-info']['development-certificate'] = ($leaf.Value -replace "`r`n", "`n") + "`n"
    $profile.Remove('debug-info') | Out-Null
    $profile | ConvertTo-Json -Depth 100 | Set-Content -Encoding utf8NoBOM 'profile.json'
    java -jar $tool sign-profile -mode localSign -keyAlias 'openharmony application profile debug' -keyPwd $password `
        -profileCertFile $chain -inFile 'profile.json' -signAlg SHA256withECDSA -outFile 'profile.p7b' @keystore
    java -jar $tool verify-profile -inFile 'profile.p7b'
} finally {
    Pop-Location
}

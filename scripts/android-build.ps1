# Builds the Android apk: Rust library (cargo-ndk) then the Gradle package.
#   .\scripts\android-build.ps1 -Abi x86_64            # debug apk for the MuMu emulator
#   .\scripts\android-build.ps1 -Abi arm64-v8a -Release # signed apk for phones
param([string[]]$Abi = @('arm64-v8a'), [switch]$Release)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
if (-not $env:ANDROID_HOME) { $env:ANDROID_HOME = 'D:\android\sdk' }
if (-not $env:ANDROID_NDK_HOME) { $env:ANDROID_NDK_HOME = (Get-ChildItem "$env:ANDROID_HOME\ndk" | Sort-Object Name | Select-Object -Last 1).FullName }
$targets = $Abi | ForEach-Object { '-t'; $_ }
Push-Location $root
try {
    # Only the ABIs asked for go into this apk.
    Remove-Item -Recurse -Force android/app/src/main/jniLibs -ErrorAction SilentlyContinue
    cargo ndk @targets -P 26 -o android/app/src/main/jniLibs build -p soundpuff-mobile --release
    if ($LASTEXITCODE) { throw 'cargo ndk failed' }
    $gradle = if (Test-Path 'D:\android\gradle-8.11.1\bin\gradle.bat') { 'D:\android\gradle-8.11.1\bin\gradle.bat' } else { 'gradle' }
    Push-Location android
    & $gradle --no-daemon -q $(if ($Release) { 'assembleRelease' } else { 'assembleDebug' })
    if ($LASTEXITCODE) { throw 'gradle failed' }
    Pop-Location
    if ($Release) {
        # The name the phone app's update check looks for on GitHub releases.
        New-Item -ItemType Directory -Force dist | Out-Null
        $signed = 'android/app/build/outputs/apk/release/app-release.apk'
        if (Test-Path $signed) {
            Copy-Item $signed dist/soundpuff-android-arm64.apk -Force
        } else {
            Write-Warning 'SOUNDPUFF_KEYSTORE is not set: the release apk is unsigned and cannot be installed.'
        }
    }
    Get-ChildItem android/app/build/outputs/apk -Recurse -Filter *.apk | Select-Object FullName, Length
} finally { Pop-Location }

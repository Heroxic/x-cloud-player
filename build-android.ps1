# XCloudPlayer Android TV APK build script
# Usage: powershell -NoProfile -ExecutionPolicy Bypass -File .\build-android.ps1
# Requires JDK17, Android SDK/NDK, Rust aarch64-linux-android target, and Gradle.
$ErrorActionPreference = 'Stop'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$root = $PSScriptRoot
$sdk = 'D:\Android\Sdk'
$ndk = "$sdk\ndk\26.1.10909125"
$abi = 'arm64-v8a'
$target = 'aarch64-linux-android'

# ---------- Environment ----------
$jdk = Get-ChildItem 'C:\Program Files\Microsoft\jdk-17*' -Directory | Select-Object -First 1
$env:JAVA_HOME = $jdk.FullName
$env:PATH = "$($jdk.FullName)\bin;$env:PATH"
$env:ANDROID_HOME = $sdk
$env:ANDROID_NDK_HOME = $ndk
$env:RUSTUP_DIST_SERVER = 'https://rsproxy.cn'
$env:RUSTUP_UPDATE_ROOT = 'https://rsproxy.cn/rustup'

$licenses = "$sdk\licenses"
New-Item -ItemType Directory -Force -Path $licenses | Out-Null
Set-Content -Path "$licenses\android-sdk-license" -Encoding ascii -Value "24333f8a63b6825ea9c5514f83c2829b004d1fee`nd56f5187479451eabf01fb78af6dfcb131a6481e"
Set-Content -Path "$licenses\android-sdk-preview-license" -Encoding ascii -Value '84831b9409646a918e30573bab4c9c91346d8abd'

$ndkBin = "$ndk\toolchains\llvm\prebuilt\windows-x86_64\bin"
$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER = "$ndkBin\aarch64-linux-android24-clang.cmd"
$env:CC_aarch64_linux_android = "$ndkBin\aarch64-linux-android24-clang.cmd"
$env:AR_aarch64_linux_android = "$ndkBin\llvm-ar.exe"

# ---------- 1. Cross-compile Rust core ----------
Write-Host '[1/6] Building Rust core for Android...' -ForegroundColor Cyan
Push-Location $root
rustup target add $target
if ($LASTEXITCODE -ne 0) { throw 'Rust target installation failed' }
cargo build --release --target $target -p xcp-core
if ($LASTEXITCODE -ne 0) { throw 'Rust Android build failed' }
Pop-Location

$jniDir = "$root\android-tv\app\src\main\jniLibs\$abi"
New-Item -ItemType Directory -Force -Path $jniDir | Out-Null
Copy-Item "$root\target\$target\release\libxcp_core.so" "$jniDir\libxcp_core.so" -Force

# ---------- 2. Build frontend into Android assets ----------
Write-Host '[2/6] Building frontend...' -ForegroundColor Cyan
Push-Location $root
npm run build
if ($LASTEXITCODE -ne 0) { throw 'Frontend build failed' }
Pop-Location
$wwwDir = "$root\android-tv\app\src\main\assets\www"
if (Test-Path $wwwDir) { Remove-Item -Recurse -Force $wwwDir }
New-Item -ItemType Directory -Force -Path $wwwDir | Out-Null
Copy-Item "$root\dist\*" $wwwDir -Recurse -Force

# ---------- 3. Prepare icons and TV banner ----------
Write-Host '[3/6] Preparing icons...' -ForegroundColor Cyan
$resDir = "$root\android-tv\app\src\main\res"
foreach ($density in @('mdpi', 'hdpi', 'xhdpi', 'xxhdpi', 'xxxhdpi')) {
    $dst = "$resDir\mipmap-$density"
    New-Item -ItemType Directory -Force -Path $dst | Out-Null
    Copy-Item "$root\src-tauri\icons\android\mipmap-$density\ic_launcher.png" $dst -Force
}
New-Item -ItemType Directory -Force -Path "$resDir\drawable" | Out-Null
& "$root\src-tauri\runtime\ffmpeg.exe" -hide_banner -loglevel error `
    -f lavfi -i 'color=0x1565C0:s=320x180' -i "$root\src-tauri\icons\logo-source.png" `
    -filter_complex '[1]scale=110:-1[logo];[0][logo]overlay=(W-w)/2:(H-h)/2' `
    -frames:v 1 -y "$resDir\drawable\tv_banner.png"

# ---------- 4. Configure signing ----------
Write-Host '[4/6] Preparing signing...' -ForegroundColor Cyan
$keystore = "$root\android-tv\xcp-release.keystore"
if (-not (Test-Path $keystore)) {
    & keytool -genkeypair -v -keystore $keystore -alias xcp -keyalg RSA -keysize 2048 `
        -validity 10000 -storepass xcp123456 -keypass xcp123456 `
        -dname 'CN=XCloudPlayer, OU=Personal, O=XCloud, L=Hangzhou, C=CN' | Out-Host
}
Set-Content -Path "$root\android-tv\keystore.properties" -Encoding ascii -Value @"
storeFile=xcp-release.keystore
storePassword=xcp123456
keyAlias=xcp
keyPassword=xcp123456
"@
Set-Content -Path "$root\android-tv\local.properties" -Encoding ascii -Value 'sdk.dir=D:\\Android\\Sdk'

# ---------- 5. Prepare Gradle ----------
Write-Host '[5/6] Preparing Gradle...' -ForegroundColor Cyan
$gradleHome = 'D:\BuildTools\gradle-8.7'
if (-not (Test-Path "$gradleHome\bin\gradle.bat")) {
    $zip = 'D:\Temp\gradle-8.7-bin.zip'
    New-Item -ItemType Directory -Force -Path 'D:\Temp' | Out-Null
    Invoke-WebRequest -Uri 'https://mirrors.cloud.tencent.com/gradle/gradle-8.7-bin.zip' -OutFile $zip
    Expand-Archive -Path $zip -DestinationPath 'D:\BuildTools' -Force
}

# ---------- 6. Build APK ----------
Write-Host '[6/6] Building APK...' -ForegroundColor Cyan
Push-Location "$root\android-tv"
& "$gradleHome\bin\gradle.bat" assembleRelease --no-daemon
if ($LASTEXITCODE -ne 0) { throw 'Gradle build failed' }
Pop-Location

$outDir = "$root\dist-android"
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
Copy-Item "$root\android-tv\app\build\outputs\apk\release\app-release.apk" "$outDir\XCloudPlayer_0.1.0_$abi.apk" -Force
Write-Host "APK: $outDir\XCloudPlayer_0.1.0_$abi.apk" -ForegroundColor Green

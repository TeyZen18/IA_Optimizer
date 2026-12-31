# IA Optimizer - build.ps1
# Compila el demonio para Android arm64 y empaqueta el modulo .zip
# Uso:  powershell -ExecutionPolicy Bypass -File build.ps1

$ErrorActionPreference = "Stop"
$root   = Split-Path -Parent $MyInvocation.MyCommand.Path
$ndk    = "$env:LOCALAPPDATA\Android\Sdk\ndk\30.0.16248370"
$clang  = "$ndk\toolchains\llvm\prebuilt\windows-x86_64\bin\aarch64-linux-android21-clang.cmd"

if (-not (Test-Path $clang)) { Write-Error "No se encontro el NDK en $ndk"; exit 1 }

$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER = $clang

Write-Host "== compilando iaopt (aarch64-linux-android) =="
Push-Location $root
cargo build --release --target aarch64-linux-android -p iaopt-daemon
if ($LASTEXITCODE -ne 0) { Pop-Location; Write-Error "cargo build fallo (exit $LASTEXITCODE)"; exit 1 }
Pop-Location

$stage = "$root\build\module"
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Force -Path "$stage\bin" | Out-Null

foreach ($f in @("module.prop","action.sh","customize.sh","post-fs-data.sh","service.sh","uninstall.sh","NOTICE.md")) {
    Copy-Item "$root\$f" "$stage\$f" -Force
}

# module.prop.new: module.prop listo para despliegue de binario sobre un
# módulo ya instalado. deploy.sh lo copia a $MOD/module.prop; sin esto el
# dispositivo queda con la versión del zip flashado, no la del binario
# desplegado (quedó v0.9.3 vs v0.9.7 en nuestro caso).
Copy-Item "$root\module.prop" "$root\build\module.prop.new" -Force
(Get-Content "$root\build\module.prop.new" -Raw) -replace "`r`n", "`n" |
    Set-Content "$root\build\module.prop.new" -NoNewline

$bin = "$root\target\aarch64-linux-android\release\iaopt"
Copy-Item $bin "$stage\bin\iaopt" -Force

# APK companion dentro del modulo: se instala como app de sistema (system/app).
$apk = "$root\IAOptimizerApp\app\build\outputs\apk\debug\app-debug.apk"
if (-not (Test-Path $apk)) { Write-Error "No se encontro la APK companion: $apk"; exit 1 }
New-Item -ItemType Directory -Force -Path "$stage\system\app\IAOptimizer" | Out-Null
Copy-Item $apk "$stage\system\app\IAOptimizer\IAOptimizer.apk" -Force
Write-Host "apk: $apk ($((Get-Item $apk).Length) bytes)"

# APK standalone para la release (actualización desde la app).
$appVer = (Select-String -Path "$root\IAOptimizerApp\app\build.gradle.kts" -Pattern 'versionName\s*=\s*"([^"]+)"').Matches.Groups[1].Value
$apkOut = "$root\build\IAOptimizer-v$appVer.apk"
Copy-Item $apk $apkOut -Force

# LF para los scripts (Magisk los ejecuta con sh)
foreach ($f in @("action.sh","customize.sh","post-fs-data.sh","service.sh","uninstall.sh")) {
    $p = "$stage\$f"
    (Get-Content $p -Raw) -replace "`r`n", "`n" | Set-Content $p -NoNewline
}

$ver   = (Select-String -Path "$root\module.prop" -Pattern '^version=(.+)$').Matches.Groups[1].Value
$zip   = "$root\build\IA_Optimizer-$ver.zip"

# Empaquetado con permisos Unix correctos: Magisk/APatch ejecutan
# customize.sh y bin/iaopt directamente; con modos 0666 falla el flasheo.
# package_module.py escribe entradas con '/' y bits 0755 para scripts/bin.
$packer = "$root\tools\package_module.py"
if (-not (Test-Path $packer)) { Write-Error "No se encontro $packer"; exit 1 }
& python $packer $stage $zip
if ($LASTEXITCODE -ne 0) { Pop-Location; Write-Error "fallo al empaquetar el modulo (exit $LASTEXITCODE)"; exit 1 }

Write-Host ""
Write-Host "== OK == " -ForegroundColor Green
Write-Host "zip: $zip"
Write-Host "bin: $bin ($((Get-Item $bin).Length) bytes)"
$zipHash = (Get-FileHash $zip -Algorithm SHA256).Hash
$apkHash = (Get-FileHash $apkOut -Algorithm SHA256).Hash
Set-Content -Path "$zip.sha256" -Value "$zipHash  $(Split-Path $zip -Leaf)"
Set-Content -Path "$apkOut.sha256" -Value "$apkHash  $(Split-Path $apkOut -Leaf)"
Write-Host "sha256 zip: $zipHash"
Write-Host "sha256 apk: $apkHash"

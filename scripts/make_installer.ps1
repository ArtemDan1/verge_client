# Собирает инсталлятор Windows. Версию берёт из pubspec.yaml — дублировать её
# в .iss или в workflow нельзя, иначе рано или поздно разъедутся.
#
# Запуск: pwsh scripts/make_installer.ps1          — Flutter-версия
#         pwsh scripts/make_installer.ps1 -Tauri   — Tauri-версия (собирает сам)
# Требует: iscc в PATH; без -Tauri — готовый build\windows\x64\runner\Release.
param([switch]$Tauri)
$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
$pubspec = Join-Path $root 'pubspec.yaml'

$versionLine = Select-String -Path $pubspec -Pattern '^version:\s*(.+)$' |
  Select-Object -First 1
if (-not $versionLine) {
  throw "Не нашёл поле version в $pubspec"
}
# "1.2.3+4" → "1.2.3": build-номер в имя инсталлятора не идёт, как и в .pkg.
$version = $versionLine.Matches[0].Groups[1].Value.Trim().Split('+')[0]

$iss = Join-Path $root 'packaging\windows\verge.iss'
if ($Tauri) {
  # Файлом: кавычки JSON в аргументе PowerShell теряет.
  $config = Join-Path ([IO.Path]::GetTempPath()) 'verge-version.json'
  Set-Content -Path $config -Value "{`"version`":`"$version`"}"
  Push-Location (Join-Path $root 'app')
  try {
    npm run tauri build -- --no-bundle --config $config
    if ($LASTEXITCODE -ne 0) { throw "tauri build: код $LASTEXITCODE" }
    cargo build --release -p verge-tunnel
    if ($LASTEXITCODE -ne 0) { throw "cargo build: код $LASTEXITCODE" }
    $target = (cargo metadata --format-version 1 --no-deps | ConvertFrom-Json).target_directory
  } finally {
    Pop-Location
  }
  & iscc "/DAppVersion=$version" /DTauri "/DTargetDir=$target\release" $iss
} else {
  $release = Join-Path $root 'build\windows\x64\runner\Release'
  if (-not (Test-Path (Join-Path $release 'sing-box.exe'))) {
    throw "Нет $release\sing-box.exe — сначала flutter build windows --release"
  }
  & iscc "/DAppVersion=$version" $iss
}
if ($LASTEXITCODE -ne 0) { throw "iscc завершился с кодом $LASTEXITCODE" }

$out = Join-Path $root "dist\Verge-$version-setup.exe"
if (-not (Test-Path $out)) { throw "Инсталлятор не появился: $out" }
Write-Host $out

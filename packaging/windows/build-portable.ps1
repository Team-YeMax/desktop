# Builds the Windows portable zip.
# Output: <dist>\YeMax-<version>-windows-x64-portable.zip
# Contents: YeMax\yemax.exe, YeMax\portable.flag (empty marker), YeMax\README.txt
#
# portable.flag tells the application to keep WebView data in a "data" folder
# next to yemax.exe (the app falls back to LOCALAPPDATA if that folder is not
# writable). The marker is included ONLY in the portable zip, not in installers.

[CmdletBinding()]
param(
    [string]$Version = '',
    [string]$Binary = '',
    [string]$DistDir = ''
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'common.ps1')

$pkgDir = Split-Path -Parent $PSScriptRoot
$paths = Resolve-YeMaxPaths -PkgDir $pkgDir -Binary $Binary -DistDir $DistDir
$ver = Resolve-YeMaxVersion -Requested $Version -DesktopDir $paths.DesktopDir
Assert-YeMaxBinary -Binary $paths.Binary -DesktopDir $paths.DesktopDir

$out = Join-Path $paths.DistDir ("YeMax-{0}-windows-x64-portable.zip" -f $ver)
if (Test-Path -LiteralPath $out) { Remove-Item -LiteralPath $out -Force }

$work = Join-Path ([System.IO.Path]::GetTempPath()) ("yemax-portable-" + [guid]::NewGuid().ToString('N'))
$stage = Join-Path $work 'YeMax'
try {
    New-Item -ItemType Directory -Force -Path $stage | Out-Null
    Copy-Item -LiteralPath $paths.Binary -Destination (Join-Path $stage 'yemax.exe') -Force

    # Empty marker file: must be present next to yemax.exe.
    $marker = Join-Path $stage 'portable.flag'
    [System.IO.File]::WriteAllBytes($marker, (New-Object byte[] 0))

    $readme = @"
YeMax Desktop $ver (Windows x64 portable)
=========================================

Запуск:
  Распакуйте архив целиком в папку с правами на запись и запустите yemax.exe.

Портативный режим:
  Файл portable.flag рядом с yemax.exe включает хранение данных WebView
  в папке data рядом с yemax.exe. Если папка недоступна для записи,
  приложение откатывается в %LOCALAPPDATA%.

Зависимости:
  - Windows 10 64-bit или новее; Visual C++ Redistributable не требуется.
  - Microsoft Edge WebView2 Runtime (Evergreen) обычно уже установлен в Windows 11
    и актуальной Windows 10. Если его нет, приложение при первом запуске само
    скачает официальный установщик Microsoft и установит WebView2 (нужен интернет;
    может потребоваться подтверждение UAC). При необходимости можно заранее
    положить установщик рядом и указать переменную YEMAX_WEBVIEW2_BOOTSTRAPPER.

Приложение открывает https://web.max.ru в отдельном обычном окне без лишних элементов.
"@
    [System.IO.File]::WriteAllText(
        (Join-Path $stage 'README.txt'),
        $readme,
        (New-Object System.Text.UTF8Encoding($true))
    )

    Compress-Archive -LiteralPath $stage -DestinationPath $out -Force
} finally {
    if (Test-Path -LiteralPath $work) { Remove-Item -LiteralPath $work -Recurse -Force }
}

if (-not (Test-Path -LiteralPath $out)) { throw "Failed to create portable zip: $out" }
Write-Host "Built: $out"

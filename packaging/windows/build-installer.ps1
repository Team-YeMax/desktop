# Builds the Inno Setup installer (.exe).
# Output: <dist>\YeMax-<version>-windows-x64-setup.exe
#
# Requires Inno Setup 6.3+ (ISCC.exe). Inno Setup 6.5 is preinstalled at
# "C:\Program Files (x86)\Inno Setup 6\ISCC.exe" on the build machine.
#
# WebView2: if a bootstrapper (MicrosoftEdgeWebview2Setup.exe) is supplied via
# -WebView2Bootstrapper, YEMAX_WEBVIEW2_BOOTSTRAPPER or placed at
# packaging\windows\redist\MicrosoftEdgeWebview2Setup.exe, it is embedded and
# run silently when WebView2 Runtime is missing. Otherwise the installer opens
# the official download page.

[CmdletBinding()]
param(
    [string]$Version = '',
    [string]$Binary = '',
    [string]$DistDir = '',
    [string]$WebView2Bootstrapper = '',
    [string]$IsccPath = ''
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'common.ps1')

$pkgDir = Split-Path -Parent $PSScriptRoot
$paths = Resolve-YeMaxPaths -PkgDir $pkgDir -Binary $Binary -DistDir $DistDir
$ver = Resolve-YeMaxVersion -Requested $Version -DesktopDir $paths.DesktopDir
Assert-YeMaxBinary -Binary $paths.Binary -DesktopDir $paths.DesktopDir

$iss = Join-Path $PSScriptRoot 'yemax.iss'
if (-not (Test-Path -LiteralPath $iss)) { throw "Inno Setup script not found: $iss" }

# Locate ISCC.exe
$iscc = $IsccPath
if (-not $iscc -and $env:ISCC) { $iscc = $env:ISCC }
if (-not $iscc) {
    $cmd = Get-Command 'ISCC.exe' -ErrorAction SilentlyContinue
    if ($cmd) { $iscc = $cmd.Source }
}
if (-not $iscc) {
    $candidates = @(
        (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'),
        (Join-Path $env:ProgramFiles 'Inno Setup 6\ISCC.exe')
    )
    foreach ($c in $candidates) {
        if ($c -and (Test-Path -LiteralPath $c)) { $iscc = $c; break }
    }
}
if (-not $iscc -or -not (Test-Path -LiteralPath $iscc)) {
    throw 'ISCC.exe (Inno Setup 6.3+) not found. Install Inno Setup 6 or pass -IsccPath.'
}

# Resolve optional WebView2 bootstrapper.
$bootstrapper = $WebView2Bootstrapper
if (-not $bootstrapper -and $env:YEMAX_WEBVIEW2_BOOTSTRAPPER) { $bootstrapper = $env:YEMAX_WEBVIEW2_BOOTSTRAPPER }
if (-not $bootstrapper) {
    $defaultBootstrapper = Join-Path $PSScriptRoot 'redist\MicrosoftEdgeWebview2Setup.exe'
    if (Test-Path -LiteralPath $defaultBootstrapper) { $bootstrapper = $defaultBootstrapper }
}

$tempDir = Join-Path ([System.IO.Path]::GetTempPath()) ("yemax-iss-" + [guid]::NewGuid().ToString('N'))
$saved = @{
    YEMAX_VERSION               = $env:YEMAX_VERSION
    YEMAX_BUILD_DIR             = $env:YEMAX_BUILD_DIR
    YEMAX_DIST_DIR              = $env:YEMAX_DIST_DIR
    YEMAX_WEBVIEW2_BOOTSTRAPPER = $env:YEMAX_WEBVIEW2_BOOTSTRAPPER
}
try {
    New-Item -ItemType Directory -Force -Path $tempDir | Out-Null

    $buildDir = Split-Path -Parent $paths.Binary
    $binaryName = Split-Path -Leaf $paths.Binary
    if ($binaryName -ne 'yemax.exe') {
        # The .iss expects yemax.exe in the build dir.
        Copy-Item -LiteralPath $paths.Binary -Destination (Join-Path $tempDir 'yemax.exe') -Force
        $buildDir = $tempDir
    }

    $env:YEMAX_VERSION = $ver
    $env:YEMAX_BUILD_DIR = $buildDir
    $env:YEMAX_DIST_DIR = $paths.DistDir

    if ($bootstrapper) {
        if (-not (Test-Path -LiteralPath $bootstrapper -PathType Leaf)) {
            throw "WebView2 bootstrapper not found: $bootstrapper"
        }
        # Fixed filename: the .iss extracts it by this name.
        $bootCopy = Join-Path $tempDir 'MicrosoftEdgeWebview2Setup.exe'
        if ([System.IO.Path]::GetFullPath($bootstrapper) -ne [System.IO.Path]::GetFullPath($bootCopy)) {
            Copy-Item -LiteralPath $bootstrapper -Destination $bootCopy -Force
        }
        $env:YEMAX_WEBVIEW2_BOOTSTRAPPER = $bootCopy
    } else {
        $env:YEMAX_WEBVIEW2_BOOTSTRAPPER = ''
        Write-Host 'No WebView2 bootstrapper supplied: installer will open the download page if WebView2 is missing.'
    }

    & $iscc $iss
    if ($LASTEXITCODE -ne 0) {
        throw "ISCC failed with exit code $LASTEXITCODE"
    }
} finally {
    foreach ($key in $saved.Keys) {
        if ($null -eq $saved[$key]) { Remove-Item "Env:$key" -ErrorAction SilentlyContinue }
        else { Set-Item "Env:$key" $saved[$key] }
    }
    if (Test-Path -LiteralPath $tempDir) { Remove-Item -LiteralPath $tempDir -Recurse -Force }
}

$out = Join-Path $paths.DistDir ("YeMax-{0}-windows-x64-setup.exe" -f $ver)
if (-not (Test-Path -LiteralPath $out)) { throw "Installer was not created: $out" }
Write-Host "Built: $out"

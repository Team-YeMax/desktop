# Builds the MSI installer using WiX Toolset.
# Output: <dist>\YeMax-<version>-windows-x64.msi
#
# Supported toolchains:
#   - WiX v4 / v5: `wix` CLI (`wix build`) - e.g. installed via
#       dotnet tool install --global wix --version 5.0.2
#     (WiX v6/v7 require accepting the OSMF EULA and are not used here.)
#   - WiX v3: candle.exe + light.exe (WiX Toolset v3.11)
#
# Override discovery with -WixPath (wix.exe) or -Wix3BinDir (folder with
# candle.exe/light.exe), or environment variables WIX_EXE / WIX3_BIN.

[CmdletBinding()]
param(
    [string]$Version = '',
    [string]$Binary = '',
    [string]$DistDir = '',
    [string]$WixPath = '',
    [string]$Wix3BinDir = '',
    [string]$WebView2Bootstrapper = ''
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'common.ps1')

$pkgDir = Split-Path -Parent $PSScriptRoot
$paths = Resolve-YeMaxPaths -PkgDir $pkgDir -Binary $Binary -DistDir $DistDir
$ver = Resolve-YeMaxVersion -Requested $Version -DesktopDir $paths.DesktopDir
Assert-YeMaxBinary -Binary $paths.Binary -DesktopDir $paths.DesktopDir

$icon = Join-Path $paths.AssetsDir 'icon.ico'
if (-not (Test-Path -LiteralPath $icon)) { throw "Icon not found: $icon" }

$out = Join-Path $paths.DistDir ("YeMax-{0}-windows-x64.msi" -f $ver)
if (Test-Path -LiteralPath $out) { Remove-Item -LiteralPath $out -Force }

function Find-WixExe {
    param([string]$Explicit)
    if ($Explicit) {
        if (Test-Path -LiteralPath $Explicit) { return [System.IO.Path]::GetFullPath($Explicit) }
        $cmd = Get-Command $Explicit -ErrorAction SilentlyContinue
        if ($cmd) { return $cmd.Source }
        return $null
    }
    if ($env:WIX_EXE) {
        if (Test-Path -LiteralPath $env:WIX_EXE) { return [System.IO.Path]::GetFullPath($env:WIX_EXE) }
    }
    foreach ($name in @('wix.exe', 'wix')) {
        $cmd = Get-Command $name -ErrorAction SilentlyContinue
        if ($cmd) { return $cmd.Source }
    }
    $candidates = @()
    if ($env:USERPROFILE) { $candidates += (Join-Path $env:USERPROFILE '.dotnet\tools\wix.exe') }
    if ($env:ProgramFiles) { $candidates += (Join-Path $env:ProgramFiles 'WiX Toolset v5\bin\wix.exe') }
    foreach ($c in $candidates) {
        if (Test-Path -LiteralPath $c) { return $c }
    }
    return $null
}

function Find-Wix3Bin {
    param([string]$Explicit)
    if ($Explicit) {
        if (Test-Path -LiteralPath (Join-Path $Explicit 'candle.exe')) { return [System.IO.Path]::GetFullPath($Explicit) }
        return $null
    }
    if ($env:WIX3_BIN -and (Test-Path -LiteralPath (Join-Path $env:WIX3_BIN 'candle.exe'))) {
        return [System.IO.Path]::GetFullPath($env:WIX3_BIN)
    }
    $cmd = Get-Command 'candle.exe' -ErrorAction SilentlyContinue
    if ($cmd) { return (Split-Path -Parent $cmd.Source) }
    $candidates = @(
        (Join-Path ${env:ProgramFiles(x86)} 'WiX Toolset v3.11\bin'),
        (Join-Path $env:ProgramFiles 'WiX Toolset v3.11\bin'),
        (Join-Path ${env:ProgramFiles(x86)} 'WiX Toolset v3.14\bin'),
        (Join-Path $env:ProgramFiles 'WiX Toolset v3.14\bin')
    )
    foreach ($c in $candidates) {
        if ($c -and (Test-Path -LiteralPath (Join-Path $c 'candle.exe'))) { return $c }
    }
    return $null
}

$wixExe = Find-WixExe -Explicit $WixPath
$wix3 = $null

if ($wixExe) {
    $verOut = (& $wixExe --version 2>&1 | Out-String).Trim()
    if ($LASTEXITCODE -ne 0) {
        $wixExe = $null
    } else {
        if ($verOut -match '^v?(\d+)\.') { $major = [int]$Matches[1] } else { $major = 0 }
        if ($major -lt 4) {
            # `wix.exe` here is not the v4+ CLI; fall back to v3 discovery.
            $wixExe = $null
        } else {
            Write-Host "Using WiX $verOut ($wixExe)"
            $bootstrapper = $WebView2Bootstrapper
            if (-not $bootstrapper -and $env:YEMAX_WEBVIEW2_BOOTSTRAPPER) { $bootstrapper = $env:YEMAX_WEBVIEW2_BOOTSTRAPPER }
            if (-not $bootstrapper) {
                $defaultBootstrapper = Join-Path $PSScriptRoot 'redist\MicrosoftEdgeWebview2Setup.exe'
                if (Test-Path -LiteralPath $defaultBootstrapper) { $bootstrapper = $defaultBootstrapper }
            }
            if (-not $bootstrapper -or -not (Test-Path -LiteralPath $bootstrapper -PathType Leaf)) {
                throw "WebView2 bootstrapper not found: $bootstrapper. Place MicrosoftEdgeWebview2Setup.exe into packaging\windows\redist\ or pass -WebView2Bootstrapper."
            }
            $bootstrapper = (Resolve-Path -LiteralPath $bootstrapper).Path
            $wxs = Join-Path $PSScriptRoot 'yemax.wxs'
            $args = @(
                'build',
                '-arch', 'x64',
                '-d', "Version=$ver",
                '-d', "YemaxBinary=$($paths.Binary)",
                '-d', "IconFile=$icon",
                '-d', "Wv2Bootstrapper=$bootstrapper",
                '-o', $out,
                $wxs
            )
            & $wixExe @args
            if ($LASTEXITCODE -ne 0) { throw "wix build failed with exit code $LASTEXITCODE" }
        }
    }
}

if (-not $wixExe) {
    $wix3 = Find-Wix3Bin -Explicit $Wix3BinDir
    if ($wix3) {
        Write-Host "Using WiX v3 tools in $wix3"
        $candle = Join-Path $wix3 'candle.exe'
        $light = Join-Path $wix3 'light.exe'
        if (-not (Test-Path -LiteralPath $light)) { throw "light.exe not found in ${wix3}" }
        $wxs = Join-Path $PSScriptRoot 'yemax-v3.wxs'
        $objDir = Join-Path ([System.IO.Path]::GetTempPath()) ("yemax-wix-" + [guid]::NewGuid().ToString('N'))
        try {
            New-Item -ItemType Directory -Force -Path $objDir | Out-Null
            $wixobj = Join-Path $objDir 'yemax.wixobj'
            & $candle -arch x64 -d "Version=$ver" -d "YemaxBinary=$($paths.Binary)" -d "IconFile=$icon" -out $wixobj $wxs
            if ($LASTEXITCODE -ne 0) { throw "candle failed with exit code $LASTEXITCODE" }
            & $light -out $out $wixobj
            if ($LASTEXITCODE -ne 0) { throw "light failed with exit code $LASTEXITCODE" }
        } finally {
            if (Test-Path -LiteralPath $objDir) { Remove-Item -LiteralPath $objDir -Recurse -Force }
        }
    }
}

if (-not $wixExe -and -not $wix3) {
    throw ('WiX Toolset not found. Install one of:' + "`n" +
           '  - WiX v5 (recommended): dotnet tool install --global wix --version 5.0.2' + "`n" +
           '  - WiX v3.11: https://github.com/wixtoolset/wix3/releases' + "`n" +
           'Then re-run, pass -WixPath/-Wix3BinDir, or build without MSI via build-all.ps1 -SkipMsi.')
}

$pdb = [System.IO.Path]::ChangeExtension($out, '.wixpdb')
if (Test-Path -LiteralPath $pdb) { Remove-Item -LiteralPath $pdb -Force }

if (-not (Test-Path -LiteralPath $out)) { throw "MSI was not created: $out" }
Write-Host "Built: $out"

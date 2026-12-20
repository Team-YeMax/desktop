# YeMax Windows PowerShell build helper (shared by build-*.ps1).
# ASCII-only file: Windows PowerShell 5.1 reads BOM-less scripts as ANSI.

Set-StrictMode -Version Latest

function Resolve-YeMaxVersion {
    param(
        [string]$Requested = '',
        [Parameter(Mandatory = $true)][string]$DesktopDir
    )
    if ($Requested) { $v = $Requested }
    elseif ($env:YEMAX_VERSION) { $v = $env:YEMAX_VERSION }
    else {
        $v = '0.1.0'
        $cargo = Join-Path $DesktopDir 'Cargo.toml'
        if (Test-Path -LiteralPath $cargo) {
            $lines = Get-Content -LiteralPath $cargo
            foreach ($line in $lines) {
                if ($line -match '^\s*version\s*=\s*"([^"]+)"') {
                    $v = $Matches[1]
                    break
                }
            }
        }
    }
    if ($v -notmatch '^[0-9][0-9A-Za-z.+~-]*$') {
        throw "Invalid version '$v' (allowed: digits, letters, '.', '+', '~', '-'; must start with a digit)"
    }
    return $v
}

function Resolve-YeMaxPaths {
    param(
        [Parameter(Mandatory = $true)][string]$PkgDir,
        [string]$Binary = '',
        [string]$DistDir = ''
    )
    $PkgDir = [System.IO.Path]::GetFullPath($PkgDir)
    $desktopDir = Split-Path -Parent $PkgDir
    if (-not $DistDir) {
        if ($env:YEMAX_DIST_DIR) { $DistDir = $env:YEMAX_DIST_DIR }
        else { $DistDir = Join-Path $desktopDir 'dist' }
    }
    if (-not $Binary) {
        if ($env:YEMAX_BIN) { $Binary = $env:YEMAX_BIN }
        else { $Binary = Join-Path $desktopDir 'target\release\yemax.exe' }
    }
    $Binary = [System.IO.Path]::GetFullPath($Binary)
    $DistDir = [System.IO.Path]::GetFullPath($DistDir)
    New-Item -ItemType Directory -Force -Path $DistDir | Out-Null
    return [pscustomobject]@{
        PkgDir     = $PkgDir
        DesktopDir = $desktopDir
        AssetsDir  = Join-Path $PkgDir 'assets'
        DistDir    = $DistDir
        Binary     = $Binary
    }
}

function Assert-YeMaxBinary {
    param([string]$Binary, [string]$DesktopDir)
    if (-not (Test-Path -LiteralPath $Binary -PathType Leaf)) {
        throw "Binary not found: $Binary`nBuild it first: cd `"$DesktopDir`"; cargo build --release"
    }
}

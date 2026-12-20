# Builds all Windows packaging artifacts into desktop\dist:
#   YeMax-<version>-windows-x64-portable.zip
#   YeMax-<version>-windows-x64-setup.exe   (Inno Setup)
#   YeMax-<version>-windows-x64.msi         (WiX, optional - skipped with warning if WiX is missing)
#
# Usage (from desktop):
#   powershell -ExecutionPolicy Bypass -File packaging\build-all.ps1
#   pwsh -File packaging\build-all.ps1 -Version 0.1.0 -Binary target\release\yemax.exe -SkipMsi
#   pwsh -File packaging\build-all.ps1 -RequireMsi   # fail if WiX is not available

[CmdletBinding()]
param(
    [string]$Version = '',
    [string]$Binary = '',
    [string]$DistDir = '',
    [switch]$SkipPortable,
    [switch]$SkipInstaller,
    [switch]$SkipMsi,
    [switch]$RequireMsi
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'windows\common.ps1')

$pkgDir = $PSScriptRoot
$paths = Resolve-YeMaxPaths -PkgDir $pkgDir -Binary $Binary -DistDir $DistDir
$ver = Resolve-YeMaxVersion -Requested $Version -DesktopDir $paths.DesktopDir
Assert-YeMaxBinary -Binary $paths.Binary -DesktopDir $paths.DesktopDir

Write-Host "YeMax $ver | binary: $($paths.Binary)"
Write-Host "Output directory: $($paths.DistDir)"

$common = @{ Version = $ver; Binary = $paths.Binary; DistDir = $paths.DistDir }

if (-not $SkipPortable) {
    & (Join-Path $PSScriptRoot 'windows\build-portable.ps1') @common
}

if (-not $SkipInstaller) {
    & (Join-Path $PSScriptRoot 'windows\build-installer.ps1') @common
}

if (-not $SkipMsi) {
    try {
        & (Join-Path $PSScriptRoot 'windows\build-msi.ps1') @common
    } catch {
        if ($RequireMsi) { throw }
        Write-Warning "MSI was not built: $($_.Exception.Message)"
        Write-Warning 'Install WiX 5 (dotnet tool install --global wix --version 5.0.2) and re-run to produce the MSI.'
    }
} elseif ($RequireMsi) {
    throw '-SkipMsi and -RequireMsi cannot be used together'
}

$built = @(Get-ChildItem -LiteralPath $paths.DistDir -File -ErrorAction SilentlyContinue |
    Where-Object { $_.Name -like "YeMax-$ver-windows-x64-*" -or $_.Name -eq "YeMax-$ver-windows-x64.msi" } |
    Sort-Object Name)
if ($built.Count -eq 0) { throw "No artifacts were created in $($paths.DistDir)" }

Write-Host ''
Write-Host 'Artifacts:'
foreach ($item in $built) {
    Write-Host ("  {0}  ({1:N0} bytes)" -f (Join-Path $paths.DistDir $item.Name), $item.Length)
}

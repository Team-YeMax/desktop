# Generates packaging assets from the extension icons:
#   assets/icon16.png, assets/icon48.png, assets/icon128.png (copied)
#   assets/icon.ico   - multi-size Windows icon (16, 32, 48, 64, 128 as DIB, 256 as PNG)
#   assets/AppIcon.icns - macOS icon container with PNG frames (16, 32, 64, 128, 256)
#
# Usage (from anywhere):
#   powershell -ExecutionPolicy Bypass -File desktop\packaging\make-icon.ps1
#
# Requires Windows PowerShell 5.1+ (System.Drawing).

[CmdletBinding()]
param(
    [string]$SourceIconsDir = '',
    [string]$AssetsDir = ''
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

if (-not $SourceIconsDir) { $SourceIconsDir = Join-Path $PSScriptRoot '..\..\web\yemenyu\icons' }
if (-not $AssetsDir) { $AssetsDir = Join-Path $PSScriptRoot 'assets' }

$SourceIconsDir = [System.IO.Path]::GetFullPath($SourceIconsDir)
$AssetsDir = [System.IO.Path]::GetFullPath($AssetsDir)
New-Item -ItemType Directory -Force -Path $AssetsDir | Out-Null

function Get-SourceImage {
    param([int]$Size)
    if ($Size -le 16) { $name = 'icon16.png' }
    elseif ($Size -le 48) { $name = 'icon48.png' }
    else { $name = 'icon128.png' }
    $path = Join-Path $SourceIconsDir $name
    if (-not (Test-Path -LiteralPath $path)) {
        throw "Source icon not found: $path"
    }
    return [System.Drawing.Image]::FromFile($path)
}

function New-ManagedBitmap {
    param([int]$Size)
    $src = Get-SourceImage -Size $Size
    try {
        $bmp = New-Object System.Drawing.Bitmap($Size, $Size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
        $g = [System.Drawing.Graphics]::FromImage($bmp)
        try {
            $g.Clear([System.Drawing.Color]::Transparent)
            $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
            $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality
            $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
            $g.CompositingQuality = [System.Drawing.Drawing2D.CompositingQuality]::HighQuality
            $g.DrawImage($src, 0, 0, $Size, $Size)
        }
        finally {
            $g.Dispose()
        }
        return $bmp
    }
    finally {
        $src.Dispose()
    }
}

function Get-PngBytes {
    param([System.Drawing.Bitmap]$Bitmap)
    $ms = New-Object System.IO.MemoryStream
    try {
        $Bitmap.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
        return $ms.ToArray()
    }
    finally {
        $ms.Dispose()
    }
}

function Get-IconDibBytes {
    param([System.Drawing.Bitmap]$Bitmap)
    $w = $Bitmap.Width
    $h = $Bitmap.Height
    $rect = New-Object System.Drawing.Rectangle(0, 0, $w, $h)
    $data = $Bitmap.LockBits($rect, [System.Drawing.Imaging.ImageLockMode]::ReadOnly, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    try {
        $stride = $data.Stride
        $pixels = New-Object byte[] ($stride * $h)
        [System.Runtime.InteropServices.Marshal]::Copy($data.Scan0, $pixels, 0, $pixels.Length)
    }
    finally {
        $Bitmap.UnlockBits($data)
    }

    $maskStride = [int]([math]::Floor(($w + 31) / 32) * 4)
    $xorSize = $w * $h * 4
    $andSize = $maskStride * $h

    $ms = New-Object System.IO.MemoryStream
    $bw = New-Object System.IO.BinaryWriter($ms)
    try {
        $bw.Write([int32]40)
        $bw.Write([int32]$w)
        $bw.Write([int32]($h * 2))
        $bw.Write([int16]1)
        $bw.Write([int16]32)
        $bw.Write([int32]0)
        $bw.Write([int32]($xorSize + $andSize))
        $bw.Write([int32]0)
        $bw.Write([int32]0)
        $bw.Write([int32]0)
        $bw.Write([int32]0)

        for ($y = $h - 1; $y -ge 0; $y--) {
            $bw.Write($pixels, $y * $stride, $w * 4)
        }
        $bw.Write((New-Object byte[] $andSize))
        $bw.Flush()
        return $ms.ToArray()
    }
    finally {
        $bw.Dispose()
        $ms.Dispose()
    }
}

function Write-BE32 {
    param([System.IO.BinaryWriter]$Writer, [uint32]$Value)
    $Writer.Write([byte](($Value -shr 24) -band 0xFF))
    $Writer.Write([byte](($Value -shr 16) -band 0xFF))
    $Writer.Write([byte](($Value -shr 8) -band 0xFF))
    $Writer.Write([byte]($Value -band 0xFF))
}

# --- Copy base PNG icons -----------------------------------------------------
foreach ($pngName in @('icon16.png', 'icon48.png', 'icon128.png')) {
    $srcPath = Join-Path $SourceIconsDir $pngName
    if (-not (Test-Path -LiteralPath $srcPath)) { throw "Source icon not found: $srcPath" }
    Copy-Item -LiteralPath $srcPath -Destination (Join-Path $AssetsDir $pngName) -Force
}

# --- Build icon.ico ----------------------------------------------------------
$icoFrames = New-Object System.Collections.ArrayList
foreach ($size in @(16, 32, 48, 64, 128)) {
    $bmp = New-ManagedBitmap -Size $size
    try { $bytes = Get-IconDibBytes -Bitmap $bmp } finally { $bmp.Dispose() }
    [void]$icoFrames.Add([pscustomobject]@{ Size = $size; Bytes = $bytes })
}
$bmp256 = New-ManagedBitmap -Size 256
try { $bytes256 = Get-PngBytes -Bitmap $bmp256 } finally { $bmp256.Dispose() }
[void]$icoFrames.Add([pscustomobject]@{ Size = 256; Bytes = $bytes256 })

$icoPath = Join-Path $AssetsDir 'icon.ico'
$fs = [System.IO.File]::Create($icoPath)
$bw = New-Object System.IO.BinaryWriter($fs)
try {
    $bw.Write([uint16]0)
    $bw.Write([uint16]1)
    $bw.Write([uint16]$icoFrames.Count)
    $offset = 6 + 16 * $icoFrames.Count
    foreach ($frame in $icoFrames) {
        $dim = if ($frame.Size -ge 256) { 0 } else { $frame.Size }
        $bw.Write([byte]$dim)
        $bw.Write([byte]$dim)
        $bw.Write([byte]0)
        $bw.Write([byte]0)
        $bw.Write([uint16]1)
        $bw.Write([uint16]32)
        $bw.Write([uint32]$frame.Bytes.Length)
        $bw.Write([uint32]$offset)
        $offset += $frame.Bytes.Length
    }
    foreach ($frame in $icoFrames) {
        $bw.Write([byte[]]$frame.Bytes)
    }
}
finally {
    $bw.Dispose()
    $fs.Dispose()
}

# --- Build AppIcon.icns ------------------------------------------------------
# PNG-based chunks supported by modern macOS (10.7+).
$icnsChunks = New-Object System.Collections.ArrayList
$icp4 = [System.IO.File]::ReadAllBytes((Join-Path $SourceIconsDir 'icon16.png'))
[void]$icnsChunks.Add([pscustomobject]@{ Type = 'icp4'; Bytes = $icp4 })
foreach ($spec in @(
    @{ Type = 'icp5'; Size = 32 },
    @{ Type = 'icp6'; Size = 64 },
    @{ Type = 'ic07'; Size = 128 },
    @{ Type = 'ic08'; Size = 256 },
    @{ Type = 'ic11'; Size = 32 },
    @{ Type = 'ic12'; Size = 64 },
    @{ Type = 'ic13'; Size = 256 }
)) {
    $bmp = New-ManagedBitmap -Size $spec.Size
    try { $png = Get-PngBytes -Bitmap $bmp } finally { $bmp.Dispose() }
    [void]$icnsChunks.Add([pscustomobject]@{ Type = $spec.Type; Bytes = $png })
}

$icnsPath = Join-Path $AssetsDir 'AppIcon.icns'
$fs = [System.IO.File]::Create($icnsPath)
$bw = New-Object System.IO.BinaryWriter($fs)
try {
    $total = 8
    foreach ($chunk in $icnsChunks) { $total += 8 + $chunk.Bytes.Length }
    $ascii = [System.Text.Encoding]::ASCII
    $bw.Write($ascii.GetBytes('icns'))
    Write-BE32 -Writer $bw -Value ([uint32]$total)
    foreach ($chunk in $icnsChunks) {
        $bw.Write($ascii.GetBytes($chunk.Type))
        Write-BE32 -Writer $bw -Value ([uint32](8 + $chunk.Bytes.Length))
        $bw.Write([byte[]]$chunk.Bytes)
    }
}
finally {
    $bw.Dispose()
    $fs.Dispose()
}

# --- Verify outputs ----------------------------------------------------------
# Note: .NET Framework Icon class cannot load PNG-compressed 256px frames,
# so only DIB sizes are verified via System.Drawing. The 256px entry is
# checked from the ICONDIR header below.
foreach ($size in @(16, 32, 48, 128)) {
    $icon = New-Object System.Drawing.Icon($icoPath, $size, $size)
    if ($icon.Width -ne $size) { throw "icon.ico verification failed for size $size (got $($icon.Width))" }
    $icon.Dispose()
}
$icoBytesCheck = [System.IO.File]::ReadAllBytes($icoPath)
$icoCount = [int]$icoBytesCheck[4] + [int]$icoBytesCheck[5] * 256
$sizesInIco = @()
for ($i = 0; $i -lt $icoCount; $i++) {
    $w = [int]$icoBytesCheck[6 + 16 * $i]
    $sizesInIco += $(if ($w -eq 0) { 256 } else { $w })
}
if ($sizesInIco -notcontains 256) { throw 'icon.ico is missing the 256px frame' }
if ((Get-Item -LiteralPath $icoPath).Length -le 0) { throw 'icon.ico is empty' }
if ((Get-Item -LiteralPath $icnsPath).Length -le 0) { throw 'AppIcon.icns is empty' }

Write-Host "Assets written to $AssetsDir"
Write-Host ("  icon.ico      {0} bytes" -f (Get-Item -LiteralPath $icoPath).Length)
Write-Host ("  AppIcon.icns  {0} bytes" -f (Get-Item -LiteralPath $icnsPath).Length)

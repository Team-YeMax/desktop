param(
    [string]$Binary = '',
    [int]$TimeoutSec = 45
)

$ErrorActionPreference = 'Stop'
if (-not $Binary) {
    $Binary = Join-Path (Split-Path -Parent $PSScriptRoot) 'target\release\yemax.exe'
}
if (-not (Test-Path -LiteralPath $Binary)) {
    throw "Binary not found: $Binary. Build it first: cargo build --release"
}
$Binary = (Resolve-Path -LiteralPath $Binary).Path

$listener = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
$listener.Start()
$port = $listener.LocalEndpoint.Port
$listener.Stop()

$dataDir = Join-Path ([System.IO.Path]::GetTempPath()) ("yemax-smoke-" + [guid]::NewGuid().ToString('N'))
$savedPort = $env:YEMAX_REMOTE_DEBUG_PORT
$savedData = $env:YEMAX_DATA_DIR
$env:YEMAX_REMOTE_DEBUG_PORT = [string]$port
$env:YEMAX_DATA_DIR = $dataDir

$process = Start-Process -FilePath $Binary -PassThru
try {
    $ready = $false
    $deadline = (Get-Date).AddSeconds($TimeoutSec)
    while ((Get-Date) -lt $deadline) {
        if ($process.HasExited) {
            throw "YeMax exited before opening a diagnostic page (exit code $($process.ExitCode))"
        }
        try {
            $tabs = Invoke-RestMethod -Uri "http://127.0.0.1:$port/json" -TimeoutSec 2
            $page = @($tabs) | Where-Object { $_.type -eq 'page' -and $_.url -like 'https://web.max.ru/*' } | Select-Object -First 1
            if ($page) { $ready = $true; break }
        } catch {
        }
        Start-Sleep -Milliseconds 500
    }
    if (-not $ready) {
        throw "web.max.ru page did not appear in CDP within $TimeoutSec seconds"
    }

    & node (Join-Path $PSScriptRoot 'live-smoke.cjs') $port
    if ($LASTEXITCODE -ne 0) {
        throw "Live smoke test failed (exit code $LASTEXITCODE)"
    }
} finally {
    try { & taskkill.exe /PID $process.Id /T /F 2>$null | Out-Null } catch {}
    if ($null -eq $savedPort) { Remove-Item Env:YEMAX_REMOTE_DEBUG_PORT -ErrorAction SilentlyContinue }
    else { $env:YEMAX_REMOTE_DEBUG_PORT = $savedPort }
    if ($null -eq $savedData) { Remove-Item Env:YEMAX_DATA_DIR -ErrorAction SilentlyContinue }
    else { $env:YEMAX_DATA_DIR = $savedData }
    Remove-Item -LiteralPath $dataDir -Recurse -Force -ErrorAction SilentlyContinue
}

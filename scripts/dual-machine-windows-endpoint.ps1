param(
    [Parameter(Mandatory = $true)][string]$Cli,
    [Parameter(Mandatory = $true)][string]$DataDir,
    [Parameter(Mandatory = $true)][string]$Log,
    [Parameter(Mandatory = $true)][string]$ErrorLog,
    [int]$TimeoutSec = 20
)

$ErrorActionPreference = 'Stop'

function Ensure-ParentDirectory([string]$Path) {
    $parent = Split-Path -Parent $Path
    if ($parent -and -not (Test-Path -LiteralPath $parent)) {
        New-Item -ItemType Directory -Force -Path $parent | Out-Null
    }
}

Ensure-ParentDirectory $Log
Ensure-ParentDirectory $ErrorLog
if (-not (Test-Path -LiteralPath $DataDir)) {
    New-Item -ItemType Directory -Force -Path $DataDir | Out-Null
}

$cliArgs = @(
    'hosting-member-serve',
    '--data-dir', $DataDir,
    '--listen', '127.0.0.1:0',
    '--instance-generation', '1'
)
$process = Start-Process -FilePath $Cli -ArgumentList $cliArgs -PassThru -WindowStyle Hidden `
    -RedirectStandardOutput $Log -RedirectStandardError $ErrorLog
try {
    $deadline = (Get-Date).AddSeconds($TimeoutSec)
    $readyLine = $null
    while ((Get-Date) -lt $deadline) {
        if (Test-Path -LiteralPath $Log) {
            try {
                $lines = Get-Content -LiteralPath $Log -ErrorAction Stop
                $readyLine = $lines | Where-Object { $_ -match 'member-serve ready' } | Select-Object -First 1
            } catch {
                $readyLine = $null
            }
            if ($readyLine) { break }
        }
        if ($process.HasExited) { break }
        Start-Sleep -Milliseconds 100
    }
    if (-not $readyLine) {
        $errText = ''
        if (Test-Path -LiteralPath $ErrorLog) {
            $errText = (Get-Content -LiteralPath $ErrorLog -ErrorAction SilentlyContinue | Out-String)
        }
        throw "member-serve ready line not observed (exit=$($process.HasExited): $errText)"
    }
    if ($readyLine -notmatch 'endpoint=([0-9a-f]{64})') {
        throw "endpoint missing from ready line: $readyLine"
    }
    Write-Output ("endpoint=" + $Matches[1])
} finally {
    if (-not $process.HasExited) {
        try { Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue } catch {}
        try { Wait-Process -Id $process.Id -Timeout 5 -ErrorAction SilentlyContinue } catch {}
    }
}

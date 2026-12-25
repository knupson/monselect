[CmdletBinding()]
param(
    [string]$RulesPath = (Join-Path $env:APPDATA 'MonSelect\rules.yaml'),
    [string]$OutputDirectory = (Join-Path $env:TEMP 'monselect-parity')
)

$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
$rules = (Resolve-Path -LiteralPath $RulesPath).Path
$output = [IO.Path]::GetFullPath($OutputDirectory)
$previousOffline = $env:CARGO_NET_OFFLINE

function Invoke-Checked([string]$Executable, [string[]]$Arguments) {
    & $Executable @Arguments
    if ($LASTEXITCODE -ne 0) { throw "Falló $Executable (código $LASTEXITCODE)." }
}

function Save-Plan([string]$Executable, [string]$Destination) {
    # Captura stdout sin mezclar stderr ni agregar BOM; igual en PS 5 y PS 7.
    $lines = @(& $Executable --plan $rules)
    if ($LASTEXITCODE -ne 0) { throw "Falló el plan de $Executable (código $LASTEXITCODE)." }
    $text = if ($lines.Count) { ($lines -join "`n") + "`n" } else { '' }
    [IO.File]::WriteAllText($Destination, $text, [Text.UTF8Encoding]::new($false))
    return ,$lines
}

function Compare-Plans([string[]]$Csharp, [string[]]$Rust) {
    $left = @{}; $right = @{}
    foreach ($line in $Csharp) { $row = $line | ConvertFrom-Json; $left[$row.hwnd] = $line }
    foreach ($line in $Rust) { $row = $line | ConvertFrom-Json; $right[$row.hwnd] = $line }
    $handles = @(@($left.Keys) + @($right.Keys) | Sort-Object -Unique)
    $equal = 0
    foreach ($handle in $handles) {
        if ($left.ContainsKey($handle) -and $right.ContainsKey($handle) -and
            [string]::Equals($left[$handle], $right[$handle], [StringComparison]::Ordinal)) { $equal++ }
        else {
            Write-Output "C#   $($left[$handle])"
            Write-Output "Rust $($right[$handle])"
        }
    }
    Write-Output "$($handles.Count) ventanas, $equal iguales, $($handles.Count - $equal) distintas"
}

try {
    $env:CARGO_NET_OFFLINE = 'true'
    Push-Location $repo
    try {
        # Sólo cache local de NuGet: no requiere red ni agrega paquetes.
        Invoke-Checked 'dotnet' @('build', 'tools/probe', '-c', 'Release', '--source', (Join-Path $env:USERPROFILE '.nuget\packages'), '-p:NuGetAudit=false')
        Push-Location $PSScriptRoot
        try { Invoke-Checked 'cargo' @('build', '--offline', '-p', 'monselect-probe', '--release') }
        finally { Pop-Location }
        [IO.Directory]::CreateDirectory($output) | Out-Null
        $csharpPath = Join-Path $output 'csharp.jsonl'
        $rustPath = Join-Path $output 'rust.jsonl'
        $oldEncoding = [Console]::OutputEncoding
        try {
            [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
            $csharp = Save-Plan (Join-Path $repo 'tools\probe\bin\Release\net10.0-windows\Probe.exe') $csharpPath
            $rust = Save-Plan (Join-Path $PSScriptRoot 'target\release\monselect-probe.exe') $rustPath
        }
        finally { [Console]::OutputEncoding = $oldEncoding }
        Compare-Plans $csharp $rust
    }
    finally { Pop-Location }
}
finally { $env:CARGO_NET_OFFLINE = $previousOffline }

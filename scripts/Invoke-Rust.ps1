# All local Rust checks go through this entry point. Never launch an unbounded
# compiler retry after a Windows loader failure.
[CmdletBinding()]
param(
    [ValidateSet('check', 'test', 'build', 'clippy', 'format')]
    [string]$Action = 'check',
    [string[]]$CargoArguments = @('-p', 'jp-api'),
    [int]$ProbeTimeoutSeconds = 10
)
$ErrorActionPreference = 'Stop'
$temporaryRoot = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../.test-tmp'))
[void][System.IO.Directory]::CreateDirectory($temporaryRoot)
$savedEnvironment = @{}
foreach ($variableName in @('TEMP', 'TMP', 'SystemTemp', 'CARGO_PROFILE_DEV_DEBUG')) {
    $savedEnvironment[$variableName] = [Environment]::GetEnvironmentVariable($variableName, 'Process')
    if ($variableName -eq 'CARGO_PROFILE_DEV_DEBUG') {
        if (-not $savedEnvironment[$variableName]) { $env:CARGO_PROFILE_DEV_DEBUG = '0' }
    } else {
        [Environment]::SetEnvironmentVariable($variableName, $temporaryRoot, 'Process')
    }
}
if ($env:OS -eq 'Windows_NT') {
    if (-not ('JpRustErrorMode' -as [type])) {
        Add-Type @'
using System.Runtime.InteropServices;
public static class JpRustErrorMode {
    [DllImport("kernel32.dll")]
    public static extern uint SetErrorMode(uint mode);
}
'@
    }
    # Inherited by child processes: loader/compiler failures must return errors,
    # not create modal Windows error boxes on the user's desktop.
    $previousErrorMode = [JpRustErrorMode]::SetErrorMode(0x8003)
}
$probe = $null
try {
    $rustcPath = (Get-Command rustc.exe -ErrorAction Stop).Source
    $start = [System.Diagnostics.ProcessStartInfo]::new()
    $start.FileName = $rustcPath
    $start.Arguments = '--version'
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $probe = [System.Diagnostics.Process]::Start($start)
    if (-not $probe.WaitForExit($ProbeTimeoutSeconds * 1000)) {
        # rustc may be a rustup shim; terminate this probe's child tree as well.
        if ($PSVersionTable.PSEdition -eq 'Core') {
            $probe.Kill($true)
        } else {
            & taskkill /PID $probe.Id /T /F *> $null
        }
        throw 'The Rust startup probe timed out. The build was stopped before compilation.'
    }
    $version = $probe.StandardOutput.ReadToEnd()
    $detail = $probe.StandardError.ReadToEnd()
    if ($probe.ExitCode -ne 0 -or $version -notmatch '^rustc \d') {
        throw "Rust startup failed (exit code $($probe.ExitCode)). $detail"
    }
    $manifest = Join-Path $PSScriptRoot '../rust/Cargo.toml'
    if ($Action -eq 'format') {
        & rustfmt --edition 2024 --config skip_children=true @CargoArguments
    } else {
        & cargo $Action --manifest-path $manifest -j 1 @CargoArguments
    }
    if ($LASTEXITCODE -ne 0) {
        throw "The Rust command exited with status $LASTEXITCODE."
    }
}
finally {
    if ($null -ne $probe) { $probe.Dispose() }
    if ($env:OS -eq 'Windows_NT') {
        [void][JpRustErrorMode]::SetErrorMode($previousErrorMode)
    }
    foreach ($variableName in $savedEnvironment.Keys) {
        [Environment]::SetEnvironmentVariable($variableName, $savedEnvironment[$variableName], 'Process')
    }
}

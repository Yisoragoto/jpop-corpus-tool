[CmdletBinding()]
param([switch]$Browser, [switch]$Build)

$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$app = Join-Path $repo 'app'
$data = Join-Path $repo '.windows-dev'
$port = 5178
$url = "http://127.0.0.1:$port"
$state = @{
    JPOP_CORPUS_HOME = Join-Path $data 'library'
    LOCALAPPDATA = Join-Path $data 'local'
    WEBVIEW2_USER_DATA_FOLDER = Join-Path $data 'webview'
}
$target = Join-Path $data 'target'
$binary = Join-Path $target 'debug/jp-app.exe'
$viteEntry = Join-Path $app 'node_modules/vite/bin/vite.js'

function Test-DevPort {
    $socket = [Net.Sockets.TcpClient]::new()
    try {
        $socket.Connect('127.0.0.1', $port)
        return $true
    } catch [Net.Sockets.SocketException] {
        return $false
    } finally {
        $socket.Dispose()
    }
}

[void][IO.Directory]::CreateDirectory($data)
try {
    $lock = [IO.File]::Open((Join-Path $data 'desktop.lock'), 'OpenOrCreate', 'ReadWrite', 'None')
} catch [IO.IOException] {
    if ($Build -or $Browser) { throw 'Close the running Windows Dev session first.' }
    return
}

$saved = @{}
$vite = $null
$desktop = $null
try {
    if ($Build) {
        if (-not (Test-Path -LiteralPath $viteEntry -PathType Leaf)) {
            & npm.cmd --prefix $app ci --no-audit --no-fund
            if ($LASTEXITCODE -ne 0) { throw "npm ci failed ($LASTEXITCODE)." }
        }
        $baseConfig = Get-Content -LiteralPath (Join-Path $repo 'rust/crates/jp-app/tauri.conf.json') -Raw | ConvertFrom-Json
        $baseConfig.app.windows[0].title = 'JPOP Corpus Tool Dev'
        $devConfig = @{
            productName = 'JPOP Corpus Tool Dev'
            build = @{ devUrl = $url }
            app = @{ windows = $baseConfig.app.windows }
        }
        $state['TAURI_CONFIG'] = $devConfig | ConvertTo-Json -Depth 20 -Compress
    }
    foreach ($name in $state.Keys) {
        $saved[$name] = [Environment]::GetEnvironmentVariable($name, 'Process')
        [Environment]::SetEnvironmentVariable($name, $state[$name], 'Process')
    }
    if ($Build) {
        & (Join-Path $PSScriptRoot 'Invoke-Rust.ps1') -Action build -CargoArguments @('-p', 'jp-app', '--target-dir', $target)
        [Environment]::SetEnvironmentVariable('TAURI_CONFIG', $saved['TAURI_CONFIG'], 'Process')
    }
    if (-not $Browser -and -not (Test-Path -LiteralPath $binary -PathType Leaf)) {
        throw 'The Windows Dev executable is missing. Run scripts/Start-WindowsDev.ps1 -Build.'
    }
    if (-not (Test-Path -LiteralPath $viteEntry -PathType Leaf)) {
        throw 'Vite is missing. Run npm ci in the app folder.'
    }
    if ($Browser) {
        Write-Host "Windows dev preview: $url/dev-mock.html"
        & node.exe $viteEntry --host 127.0.0.1 --port $port
        if ($LASTEXITCODE -ne 0) { throw "Vite exited with status $LASTEXITCODE." }
        return
    }

    # A fresh workspace opens an empty dev library. Explicit settings prevent
    # the ancestor search from selecting the library under D:\jp_corpus.
    $library = $state['JPOP_CORPUS_HOME']
    $settings = Join-Path $state['LOCALAPPDATA'] 'JPOP Corpus Tool/settings.json'
    [void][IO.Directory]::CreateDirectory($library)
    [void][IO.Directory]::CreateDirectory((Split-Path -Parent $settings))
    $settingsJson = if (Test-Path -LiteralPath $settings) {
        Get-Content -LiteralPath $settings -Raw | ConvertFrom-Json
    } else {
        [pscustomobject]@{}
    }
    $settingsJson | Add-Member -NotePropertyName libraryRoot -NotePropertyValue $library -Force
    [IO.File]::WriteAllText($settings, ($settingsJson | ConvertTo-Json -Depth 20))

    if (Test-DevPort) { throw "Port $port is already in use." }
    $vite = Start-Process -FilePath (Get-Command node.exe -ErrorAction Stop).Source `
        -ArgumentList @('node_modules/vite/bin/vite.js', '--host', '127.0.0.1', '--port', $port) `
        -WorkingDirectory $app -WindowStyle Hidden -PassThru `
        -RedirectStandardOutput (Join-Path $data 'vite.log') -RedirectStandardError (Join-Path $data 'vite-error.log')
    $deadline = [DateTime]::UtcNow.AddSeconds(15)
    do {
        if ($vite.HasExited) { throw 'Vite could not start. See .windows-dev/vite-error.log.' }
        $serverReady = Test-DevPort
        if (-not $serverReady) { Start-Sleep -Milliseconds 100 }
    } until ($serverReady -or [DateTime]::UtcNow -ge $deadline)
    if (-not $serverReady) { throw 'Vite did not become ready. See .windows-dev/vite-error.log.' }

    $desktopStart = [Diagnostics.ProcessStartInfo]::new($binary)
    $desktopStart.WorkingDirectory = $repo
    $desktopStart.UseShellExecute = $false
    $desktopStart.CreateNoWindow = $true
    $desktop = [Diagnostics.Process]::Start($desktopStart)
    $desktop.WaitForExit()
    if ($desktop.ExitCode -ne 0) { throw "Windows Dev exited with status $($desktop.ExitCode)." }
} catch {
    Add-Content -LiteralPath (Join-Path $data 'launcher-error.log') -Value "$(Get-Date -Format o) $($_.Exception.Message)"
    throw
} finally {
    if ($null -ne $desktop) { $desktop.Dispose() }
    if ($null -ne $vite) {
        if (-not $vite.HasExited) { $vite.Kill() }
        $vite.Dispose()
    }
    foreach ($name in $saved.Keys) {
        [Environment]::SetEnvironmentVariable($name, $saved[$name], 'Process')
    }
    $lock.Dispose()
}

# Run in a disposable Windows profile. Refuse to touch an existing installation.
[CmdletBinding()]
param([switch] $TestWindow)
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
# Fixtures only. Never download or install Git on the runner.
powershell.exe -NoProfile -NonInteractive -File ./scripts/test-git.ps1
if ($LASTEXITCODE) {throw 'Git bootstrap validation failed'}
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\GitLuneo'
$shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'GitLuneo.lnk'
if ((Test-Path -LiteralPath $key) -or (Test-Path -LiteralPath $shortcut)) {
    throw 'GitLuneo is already installed. Use a clean test profile.'
}
$root = Join-Path ([IO.Path]::GetTempPath()) ("gitluneo-test-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $root | Out-Null
$dest = Join-Path $root 'Programs\GitLuneo'
$installer = (Resolve-Path -LiteralPath 'dist\GitLuneo-Setup-x64.exe').Path
$zip = (Resolve-Path -LiteralPath 'dist\GitLuneo-Portable-x64.zip').Path
$lines = Get-Content -LiteralPath 'dist\SHA256SUMS.txt'
foreach ($file in @($installer,$zip)) {
    $expected = (Get-FileHash -LiteralPath $file).Hash.ToLowerInvariant() + '  ' + [IO.Path]::GetFileName($file)
    if ($expected -cnotin $lines) { throw 'Checksum mismatch' }
}
Expand-Archive -LiteralPath $zip -DestinationPath "$root\portable"
$reference = Get-Item -LiteralPath "$root\portable\GitLuneo.exe"
$hash = (Get-FileHash -LiteralPath $reference.FullName).Hash
$version = $reference.VersionInfo.ProductVersion
function Invoke-SetupStep([string] $File, [string] $Arguments) {
    $proc = Start-Process -FilePath $File -ArgumentList $Arguments -WindowStyle Hidden -PassThru
    if (!$proc.WaitForExit(60000) -or $proc.ExitCode -ne 0) { throw "Setup failed at $File" }
}
$previous = $env:LOCALAPPDATA
$env:LOCALAPPDATA = Join-Path $root 'AppData'
$envPath = $env:PATH
try {
    New-Item -ItemType Directory -Path $env:LOCALAPPDATA | Out-Null
    foreach ($phase in @("Install", "Upgrade")) {
        Invoke-SetupStep $installer "/S /NOGIT /D=$dest"
        $record = Get-ItemProperty -LiteralPath $key
        if ($record.InstallLocation -ne $dest -or $record.DisplayVersion -ne $version) { throw 'Wrong registration' }
        if (!(Test-Path -LiteralPath $shortcut)) { throw 'Missing shortcut' }
        if ((Get-FileHash -LiteralPath "$dest\GitLuneo.exe").Hash -ne $hash) { throw 'Installed EXE differs' }
        if ($phase -eq 'Install') {
            Set-Content -LiteralPath "$dest\user-owned.txt" -Value 'keep me'
        }
        Write-Output "$phase passed on $version"
    }
    if ($TestWindow) {
        # Only the test process inherits this isolated environment without Git on PATH.
        $env:PATH = "$env:SystemRoot\System32;$env:SystemRoot"
        $app = Start-Process -FilePath "$dest\GitLuneo.exe" -WindowStyle Hidden -PassThru -WorkingDirectory $root
        $ready = $false
        for ($i=0; $i -lt 100; $i++) {
            Start-Sleep -Milliseconds 100
            $app.Refresh()
            if ($app.HasExited) { break }
            if ($app.MainWindowHandle -ne 0 -and $app.MainWindowTitle -eq 'GitLuneo' -and $app.Responding) { $ready=$true; break }
        }
        if (!$ready -or !$app.Responding) { throw 'No responsive GitLuneo window' }
        Start-Sleep -Seconds 1
        $app.Refresh()
        if (!$app.CloseMainWindow() -or !$app.WaitForExit(10000)) { throw 'Could not close the smoke-test window' }
        $env:PATH = $envPath
        if (!(Test-Path -LiteralPath "$env:LOCALAPPDATA\GitLuneo\workspace.sqlite3")) { throw 'Missing isolated state' }
        Write-Output 'First launch without Git on PATH passed'
    }
} finally {
    $env:PATH = $envPath
    $env:LOCALAPPDATA = $previous
    if ((Test-Path -LiteralPath "$dest\Uninstall.exe") -and
        (Get-ItemProperty -LiteralPath $key).InstallLocation -eq $dest) {
        Invoke-SetupStep "$dest\Uninstall.exe" "/S _?=$dest"
    }
}
if ((Test-Path -LiteralPath "$dest\GitLuneo.exe") -or (Test-Path -LiteralPath $key) -or
    (Test-Path -LiteralPath $shortcut) -or !(Test-Path -LiteralPath "$dest\user-owned.txt")) {
    throw 'Unexpected result after uninstall'
}
if ($TestWindow -and !(Test-Path -LiteralPath "$root\AppData\GitLuneo\workspace.sqlite3")) {
    throw 'Uninstall removed the cache'
}
Write-Output 'Uninstall preserves unrelated files and user state'

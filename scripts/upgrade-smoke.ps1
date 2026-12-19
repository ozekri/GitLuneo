# Windows desktop test. Never changes the running user's GitLuneo workspace.
[CmdletBinding()]
param([switch] $WithInstaller)
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
$base=Join-Path ([IO.Path]::GetTempPath()) ("gitluneo-upgrade-"+[guid]::NewGuid())
New-Item $base -ItemType Directory | Out-Null
Write-Output "Test workspace $base"
python -I scripts/test-feed.py $base
if ($LASTEXITCODE) {throw 'fixture'}
$meta=cargo metadata --locked --format-version 1 --no-deps|ConvertFrom-Json
$version=$meta.packages[0].version
$env:CARGO_TARGET_DIR=$meta.target_directory
cargo build --locked --manifest-path "$base\client\Cargo.toml" --message-format short
if ($LASTEXITCODE){throw 'old build'}
$old="$env:CARGO_TARGET_DIR\debug\gitluneo.exe"
$oldHash=(Get-FileHash $old).Hash
Expand-Archive -LiteralPath dist\GitLuneo-Portable-x64.zip -DestinationPath "$base\reference"
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\GitLuneo'
$shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'GitLuneo.lnk'
$tests=@('corrupt','rollback','upgrade')
if($WithInstaller){
    if((Test-Path -LiteralPath $key) -or (Test-Path -LiteralPath $shortcut)){throw 'Use a profile without an existing installation'}
    $tests+='installed'
}
$previous=$env:LOCALAPPDATA
foreach ($test in $tests) {
    $bin="$base\$test\GitLuneo test"
    $env:LOCALAPPDATA="$base\$test\AppData"
    $feed=if($test -eq 'installed'){"$base\upgrade"}else{"$base\$test"}
    New-Item -ItemType Directory -Force -Path $bin,$env:LOCALAPPDATA | Out-Null
    $exe="$bin\GitLuneo.exe"
    try {
        if($test -eq 'installed'){
            $setup=(Resolve-Path 'dist\GitLuneo-Setup-x64.exe').Path
            $p=Start-Process -FilePath $setup -ArgumentList "/S /NOGIT /D=$bin" -WindowStyle Hidden -PassThru
            if(!$p.WaitForExit(60000) -or $p.ExitCode -ne 0 -or (Get-ItemProperty $key).InstallLocation -ne $bin){throw 'installer'}
            Set-ItemProperty -LiteralPath $key -Name DisplayVersion -Value '0.0.0'
        }
        Copy-Item -LiteralPath $old -Destination $exe -Force
        foreach ($file in @('LICENSE.txt','README.txt','THIRD-PARTY-NOTICES.txt')){Set-Content "$bin\$file" -Value 'previous'}
        Set-Content "$bin\user.txt" -Value 'keep'
        $p=Start-Process -FilePath $exe -ArgumentList '--test-feed' -WorkingDirectory $feed -WindowStyle Hidden -PassThru -RedirectStandardError "$bin\result.log"
        if(!$p.WaitForExit(60000)){throw 'timeout'}
        if ($test -eq 'corrupt') {
            if ($p.ExitCode -ne 2 -or (Get-FileHash $exe).Hash -ne $oldHash -or !(Get-Content "$bin\result.log" -Raw).Contains('modifié')){throw 'Expected hash rejection'}
            Write-Output 'Corrupt payload rejected without replacing the EXE'
            continue
        }
        if ($p.ExitCode -ne 0){throw (Get-Content "$bin\result.log" -Raw)}
        $running=$null
        for ($i=0;$i -lt 135;$i++){
            Start-Sleep -Milliseconds 400
            $running=Get-Process -Name GitLuneo -ErrorAction SilentlyContinue | Where-Object Path -eq $exe
            if ($running -and $running.MainWindowHandle -ne 0 -and
                $running.MainWindowTitle -eq 'GitLuneo' -and $running.Responding -and
                !(Get-ChildItem -LiteralPath $bin -Force -Filter '.gitluneo-update*')) {break}
        }
        if (!$running -or !$running.Responding -or $running.MainWindowTitle -ne 'GitLuneo'){throw "Relaunch failed at $test"}
        if (!$running.CloseMainWindow() -or !$running.WaitForExit(10000)){throw 'Cannot close test copy'}
        if ((Get-Content "$bin\user.txt") -ne 'keep'){throw 'Unrelated file changed'}
        if (Get-ChildItem -LiteralPath $bin -Force -Filter '.gitluneo-update*'){throw 'Update did not clean up'}
        if ($test -eq 'rollback'){
            if((Get-FileHash $exe).Hash -ne $oldHash -or (Get-Content "$bin\README.txt") -ne 'previous'){throw 'Rollback failed'}
        } else {
            foreach($file in Get-ChildItem -LiteralPath "$base\reference"){
                if((Get-FileHash "$bin\$($file.Name)").Hash -ne (Get-FileHash $file.FullName).Hash){throw 'Unexpected file after update'}
            }
            if($test -eq 'installed' -and (Get-ItemProperty $key).DisplayVersion -ne $version){throw 'Registry not updated'}
        }
        Write-Output "$test passed with a responsive window"
    } finally {
        if ($test -eq 'installed' -and (Test-Path "$bin\Uninstall.exe") -and (Get-ItemProperty $key).InstallLocation -eq $bin){
            $un=Start-Process -FilePath "$bin\Uninstall.exe" -ArgumentList "/S _?=$bin" -WindowStyle Hidden -PassThru
            if(!$un.WaitForExit(30000) -or $un.ExitCode -ne 0){throw 'test uninstall failed'}
        }
        $env:LOCALAPPDATA=$previous
    }
}

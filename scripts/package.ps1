# Run from a Windows x64 PowerShell 7 shell with Rust, Python 3 and NSIS.
[CmdletBinding()]
param([string] $Tag, [string] $Makensis, [switch] $SkipBuild, [string] $OutputDirectory)
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
$repo = (Get-Location).Path
$meta = cargo metadata --format-version 1 --no-deps --locked | ConvertFrom-Json
if ($LASTEXITCODE) { throw 'Cargo metadata failed' }
$version = ($meta.packages | Where-Object name -eq 'gitluneo').version
if ($version -notmatch '^\d+\.\d+\.\d+$' -or ($Tag -and $Tag -cne "v$version")) {
    throw 'The tag must match the Cargo package version'
}
$platform = 'x86_64-pc-windows-msvc'
$target = $meta.target_directory
if (!$SkipBuild) {
    $cargoDir = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
    $rustupDir = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $HOME '.rustup' }
    $env:CARGO_ENCODED_RUSTFLAGS = @(
        "-Ctarget-feature=+crt-static"
        "--remap-path-prefix=$cargoDir=cargo"
        "--remap-path-prefix=$rustupDir=rustup"
        "--remap-path-prefix=$target=target"
        "--remap-path-prefix=$repo=gitluneo"
    ) -join [char]31
    cargo build --locked --release --target $platform
    if ($LASTEXITCODE) { throw 'Windows build failed' }
}
$release = Join-Path $target "$platform\release"
$exe = Join-Path $release 'gitluneo.exe'
if ((Get-Item -LiteralPath $exe).VersionInfo.ProductVersion -ne $version) { throw 'EXE version mismatch' }
python scripts/verify.py $exe
if ($LASTEXITCODE) { throw 'Executable rejected' }
if (!$Makensis) { $Makensis = (Get-Command makensis.exe -ErrorAction Stop).Source }
$mark = Get-ChildItem (Join-Path $release 'build') -Recurse -Filter lune.ico |
    Sort-Object LastWriteTimeUtc -Descending | Select-Object -First 1 -ExpandProperty FullName
if (!$mark) { throw 'Missing icon' }
$out = if ($OutputDirectory) { [IO.Path]::GetFullPath($OutputDirectory) } else { Join-Path $repo 'dist' }
if (Test-Path -LiteralPath (Join-Path $out 'GitLuneo-update.json')) {
    throw 'Choose a clean output directory. This one contains a signed release.'
}
$payload = Join-Path $target ("pack-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $payload,$out | Out-Null
Copy-Item -LiteralPath $exe -Destination "$payload\GitLuneo.exe"
Copy-Item -LiteralPath LICENSE -Destination "$payload\LICENSE.txt"
Copy-Item -LiteralPath docs\WINDOWS.txt -Destination "$payload\README.txt"
python scripts/notices.py "$payload\THIRD-PARTY-NOTICES.txt"
if ($LASTEXITCODE) { throw 'Could not collect notices' }
Compress-Archive -Path "$payload\*" -DestinationPath "$out\GitLuneo-Portable-x64.zip" -Force -CompressionLevel Optimal
& $Makensis /V2 /INPUTCHARSET UTF8 "/DVERSION=$version" "/DPAYLOAD=$payload" "/DOUT=$out" "/DMARK=$mark" "$repo\installer\gitluneo.nsi"
if ($LASTEXITCODE) { throw 'NSIS failed' }
python scripts/verify.py $out
if ($LASTEXITCODE) { throw 'Release verification failed' }
Get-ChildItem -LiteralPath $out | Select-Object Name, Length

# Windows CI only. Verify the archive before extracting any executable.
$ErrorActionPreference = 'Stop'
$base = Join-Path ([System.IO.Path]::GetTempPath()) ("gitluneo-nsis-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $base | Out-Null
$file = Join-Path $base 'nsis-3.13-setup.exe'
# Microsoft WinGet manifest NSIS.NSIS 3.13
$expected = 'DB9A1038BBC0E53FEF24F423FD609979BD578E942F1BE1198DB186D1C42652A3'
$verified = $false
foreach ($url in @(
    'https://sourceforge.net/projects/nsis/files/NSIS%203/3.13/nsis-3.13-setup.exe/download',
    'https://downloads.sourceforge.net/project/nsis/NSIS%203/3.13/nsis-3.13-setup.exe',
    'https://master.dl.sourceforge.net/project/nsis/NSIS%203/3.13/nsis-3.13-setup.exe'
)) {
    curl.exe -fsSL --retry 2 --max-time 60 $url -o $file
    if (!$LASTEXITCODE -and (Get-FileHash -LiteralPath $file).Hash -eq $expected) {
        $verified = $true
        break
    }
}
if (!$verified) { throw 'NSIS checksum mismatch or download failed' }
& 7z.exe x "-o$base\tools" -y $file | Out-Null
if ($LASTEXITCODE) { throw 'Failed to extract NSIS' }
Join-Path $base 'tools\makensis.exe'

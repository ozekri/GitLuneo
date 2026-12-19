# Windows PowerShell 5.1 + PowerShell 7. No setup is executed.
[CmdletBinding()]
param([switch]$Online)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot '..\installer\git.ps1')
function Assert-Rejected([scriptblock]$Test) {
    try { & $Test | Out-Null } catch { return }
    throw 'Unsafe Git package accepted'
}

$asset = [pscustomobject]@{
    name='Git-2.56.1.2-64-bit.exe'; state='uploaded'; size=75000000
    digest=('sha256:' + 'b'*64)
    browser_download_url='https://github.com/git-for-windows/git/releases/download/v2.56.1.windows.2/Git-2.56.1.2-64-bit.exe'
}
$release = [pscustomobject]@{tag_name='v2.56.1.windows.2'; draft=$false; prerelease=$false; assets=@($asset)}
if ((Get-GitPackage $release).name -ne $asset.name) {throw 'Expected x64 package'}
foreach ($key in 'draft','prerelease') {
    $release.$key=$true
    Assert-Rejected { Get-GitPackage $release }
    $release.$key=$false
}
$release.assets=@($asset,$asset)
Assert-Rejected { Get-GitPackage $release }
$release.assets=@($asset)
foreach ($pair in @(
    @('name','PortableGit-2.56.1.2-64-bit.7z.exe'),
    @('name','Git-2.56.1.2-arm64.exe'),
    @('browser_download_url','https://example.org/Git-2.56.1.2-64-bit.exe'),
    @('digest','sha256:0123'),
    @('size',201MB),
    @('state','new')
)) {
    $key,$value=$pair
    $old=$asset.$key
    $asset.$key=$value
    Assert-Rejected {Get-GitPackage $release}
    $asset.$key=$old
}

if ($Online) {
    $file=Join-Path ([IO.Path]::GetTempPath()) ("git-check-"+[guid]::NewGuid()+'.exe')
    try {
        $package=Get-OfficialGitPackage $file
        if ((Get-Item $file).Length -ne $package.size -or
            ('sha256:'+(Get-FileHash $file -Algorithm SHA256).Hash.ToLowerInvariant()) -cne $package.digest -or
            !(Test-GitPublisher (Get-AuthenticodeSignature $file) (Get-Item $file).VersionInfo)) {
            throw 'Unexpected installer.'
        }
        Write-Output "Verified official package $($package.name) without installation."
    } finally { if (Test-Path -LiteralPath $file) { Remove-Item -LiteralPath $file -Force } }
}

# Stub every side effect. Exercise the real decision, hashing and cleanup logic.
& {
    $state = @{present=$true; manager=$true; downloads=0; launches=0; valid=$false; signed=$false}
    function Find-GitCommand([switch]$WithManager) {
        if ($state.present -and (!$WithManager -or $state.manager)) { return 'Get-FixtureVersion' }
    }
    function Get-FixtureVersion { $global:LASTEXITCODE=0; return 'git version 2.56.1.windows.2' }
    function Get-OfficialGitPackage([string]$Destination) {
        $state.downloads++
        $state.file=$Destination
        [IO.File]::WriteAllBytes($Destination,[byte[]](42,43))
        $sha=if ($state.valid) { (Get-FileHash $Destination).Hash.ToLowerInvariant() } else { '0'*64 }
        return @{size=2;digest="sha256:$sha"}
    }
    function Confirm-GitSignature([string]$file) {
        if (!$state.signed) { throw 'Synthetic unsigned package' }
    }
    function Invoke-GitSetup([string]$file) {
        if (!$state.signed -or !$state.valid -or $file -ne $state.file) {throw 'Bad installation request'}
        $state.launches++
        $state.present=$true
        $state.manager=$true
    }
    Install-GitDependency
    if($state.downloads -ne 0){throw 'Existing Git was not left alone'}
    $state.manager=$false
    if ((Get-GitState) -ne 11) {throw 'Expected repair prompt for missing manager'}
    Assert-Rejected {Install-GitDependency}
    if ($state.downloads) {throw 'Existing Git was modified without confirmation'}
    $state.present=$false
    if ((Get-GitState) -ne 10) {throw 'Expected automatic installation'}
    Assert-Rejected {Install-GitDependency}
    $state.valid=$true
    Assert-Rejected {Install-GitDependency}
    if($state.launches -or (Test-Path -LiteralPath $state.file)){throw 'Invalid package retained or launched'}
    $state.signed=$true
    Install-GitDependency
    Install-GitDependency
    if ($state.downloads -ne 3 -or $state.launches -ne 1 -or (Test-Path -LiteralPath $state.file)) {
        throw 'Incorrect bootstrap behavior'
    }
    $state.manager=$false
    Install-GitDependency -AllowRepair
    if (!$state.manager -or $state.launches -ne 2) {throw 'Confirmed repair failed'}
}
Write-Output 'Git detection, selection, integrity, signature gate, install decision and cleanup passed.'

# Windows PowerShell 5.1. Only extracted into the private NSIS plugin directory.
[CmdletBinding()]
param([switch]$Check, [switch]$Repair)

function Find-GitCommand([switch]$WithManager) {
    $dirs = @($env:Path -split ';' | ForEach-Object { $_.Trim('"') })
    foreach ($key in 'HKCU:\Software\GitForWindows', 'HKLM:\Software\GitForWindows') {
        $base = (Get-ItemProperty -LiteralPath $key -ErrorAction SilentlyContinue).InstallPath
        if ($base) { $dirs += "$base\cmd" }
    }
    $dirs += "$env:LOCALAPPDATA\Programs\Git\cmd", "$env:ProgramFiles\Git\cmd"
    foreach ($dir in $dirs) {
        # Never search the working directory or a network share.
        if ($dir -notmatch '^[a-zA-Z]:[\\/]') { continue }
        $file = "$dir\git.exe"
        if (Test-Path -LiteralPath $file -PathType Leaf -ErrorAction SilentlyContinue) {
            if (!$WithManager -or (Test-GitManager $dir)) { return $file }
        }
    }
}

function Test-GitManager([string]$Directory) {
    foreach ($rel in 'git-credential-manager.exe', '..\mingw64\bin\git-credential-manager.exe',
        '..\mingw64\libexec\git-core\git-credential-manager.exe', '..\libexec\git-core\git-credential-manager.exe') {
        if (Test-Path -LiteralPath "$Directory\$rel" -PathType Leaf -ErrorAction SilentlyContinue) { return $true }
    }
    return $false
}

function Get-GitState {
    if (Find-GitCommand -WithManager) { return 0 }
    if (Find-GitCommand) { return 11 }
    return 10
}

function Get-GitPackage($Release) {
    if ($Release.draft -ne $false -or $Release.prerelease -ne $false -or
        $Release.tag_name -cnotmatch '^v(\d+\.\d+\.\d+)\.windows\.([1-9]\d*)$') {
        throw 'Not a stable Git for Windows release.'
    }
    $version = $Matches[1]
    if ($Matches[2] -ne '1') { $version += '.' + $Matches[2] }
    $name = "Git-$version-64-bit.exe"
    $assets = @($Release.assets | Where-Object { $_.name -ceq $name })
    $url = "https://github.com/git-for-windows/git/releases/download/$($Release.tag_name)/$name"
    if ($assets.Count -ne 1 -or $assets[0].state -cne 'uploaded' -or
        $assets[0].browser_download_url -cne $url -or
        $assets[0].digest -cnotmatch '^sha256:[0-9a-f]{64}$' -or
        [long]$assets[0].size -le 0 -or [long]$assets[0].size -gt 200MB) {
        throw 'Missing or invalid Git for Windows x64 package.'
    }
    return $assets[0]
}

function Get-OfficialGitPackage([string]$Destination) {
    Add-Type -AssemblyName System.Net.Http
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    $handler = New-Object Net.Http.HttpClientHandler
    $handler.AllowAutoRedirect = $false
    $http = New-Object Net.Http.HttpClient($handler)
    $http.DefaultRequestHeaders.UserAgent.ParseAdd('GitLuneo-Setup')
    $http.Timeout = [TimeSpan]::FromSeconds(120)
    $http.MaxResponseContentBufferSize = 2MB
    try {
        $api = 'https://api.github.com/repos/git-for-windows/git/releases/latest'
        $metadata = $http.GetStringAsync($api).GetAwaiter().GetResult() | ConvertFrom-Json
        $asset = Get-GitPackage $metadata
        $url = [Uri]$asset.browser_download_url
        for ($hop = 0; $hop -lt 4; $hop++) {
            $response = $http.GetAsync($url, [Net.Http.HttpCompletionOption]::ResponseHeadersRead).GetAwaiter().GetResult()
            try {
                if ([int]$response.StatusCode -in 301,302,303,307,308) {
                    $url = $response.Headers.Location
                    if (!$url.IsAbsoluteUri -or $url.Scheme -ne 'https' -or $url.Port -ne 443 -or $url.UserInfo -or
                        $url.Host -notin 'github.com','release-assets.githubusercontent.com','objects.githubusercontent.com') {
                        throw 'Unexpected download redirect.'
                    }
                    continue
                }
                if ([int]$response.StatusCode -ne 200) { throw 'Git download unavailable.' }
                $inputStream = $response.Content.ReadAsStreamAsync().GetAwaiter().GetResult()
                if ($inputStream.CanTimeout) { $inputStream.ReadTimeout = 30000 }
                $out = [IO.File]::Open($Destination, 'CreateNew', 'Write', 'None')
                try {
                    $buffer = New-Object byte[] 131072
                    $next = 10MB
                    while (($n = $inputStream.Read($buffer,0,$buffer.Length)) -gt 0) {
                        if ($out.Length + $n -gt $asset.size) { throw 'Unexpected Git package size.' }
                        $out.Write($buffer,0,$n)
                        if ($out.Length -ge $next) {
                            Write-Host ("Git for Windows   {0:P0}" -f ($out.Length / $asset.size))
                            $next += 10MB
                        }
                    }
                } finally { $out.Dispose() }
                return $asset
            } finally { $response.Dispose() }
        }
        throw 'Too many download redirects.'
    } finally { $http.Dispose() }
}

function Test-GitPublisher($Signature, $Version) {
    return ($Signature.Status -eq 'Valid' -and
        $Signature.SignerCertificate.GetNameInfo('SimpleName',$false) -ceq 'Johannes Schindelin' -and
        $Version.ProductName.Trim() -ceq 'Git' -and $Version.FileDescription.Trim() -ceq 'Git Setup')
}

function Confirm-GitSignature([string]$file) {
    $signature = Get-AuthenticodeSignature -LiteralPath $file
    if (!(Test-GitPublisher $signature (Get-Item -LiteralPath $file).VersionInfo)) {
        throw 'Git publisher signature rejected.'
    }
}

function Invoke-GitSetup([string]$file) {
    Write-Host 'Git for Windows   100%'
    $options = '/SP- /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /NOCLOSEAPPLICATIONS /CURRENTUSER /o:PathOption=Cmd /o:UseCredentialManager=Enabled'
    $proc = Start-Process -FilePath $file -ArgumentList $options -WindowStyle Hidden -Wait -PassThru
    if ($proc.ExitCode -ne 0) { throw 'Git setup failed.' }
}

function Install-GitDependency([switch]$AllowRepair) {
    $stateCode = Get-GitState
    if ($stateCode -eq 0) { return }
    if ($stateCode -eq 11 -and !$AllowRepair) { throw 'Existing Git installation needs user confirmation.' }
    $file = Join-Path $PSScriptRoot ("Git-" + [Guid]::NewGuid().ToString('N') + '.exe')
    try {
        $asset = Get-OfficialGitPackage $file
        # Keep the verified file locked against modification until setup exits.
        $lock = [IO.File]::Open($file, 'Open', 'Read', 'Read')
        try {
            if ($lock.Length -ne $asset.size -or
                ('sha256:' + (Get-FileHash -InputStream $lock -Algorithm SHA256).Hash.ToLowerInvariant()) -cne $asset.digest) {
                throw 'Git package checksum mismatch.'
            }
            Confirm-GitSignature $file
            $stateCode = Get-GitState
            if ($stateCode -eq 0) { return }
            if ($stateCode -eq 11 -and !$AllowRepair) { throw 'Another Git installation appeared.' }
            Invoke-GitSetup $file
        } finally { $lock.Dispose() }
        $git = Find-GitCommand -WithManager
        if (!$git -or (& $git --version) -notmatch '^git version ' -or $LASTEXITCODE) {
            throw 'Cannot find Git after setup.'
        }
    } finally {
        if (Test-Path -LiteralPath $file) { Remove-Item -LiteralPath $file -Force }
    }
}

if ($MyInvocation.InvocationName -ne '.') {
    $ErrorActionPreference = 'Stop'
    if ($Check) {
        exit (Get-GitState)
    }
    try { Install-GitDependency -AllowRepair:$Repair }
    catch { Write-Host 'Git for Windows setup failed.'; exit 1 }
    exit 0
}

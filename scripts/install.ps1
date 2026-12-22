# Install a prebuilt chipacabra CLI (`cpc`) release on Windows x64.
#
# Usage:
#   irm https://github.com/Xopoiii/chipacabra/releases/latest/download/install.ps1 | iex
#
# Environment overrides:
#   CHIPACABRA_VERSION      Release tag with or without the leading "v" (default: latest)
#   CHIPACABRA_INSTALL_DIR  Destination directory (default: %LOCALAPPDATA%\Programs\chipacabra)
#   CHIPACABRA_BASE_URL     Releases base URL (used for testing)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$repo = 'Xopoiii/chipacabra'
$baseUrl = if ($env:CHIPACABRA_BASE_URL) { $env:CHIPACABRA_BASE_URL } else { "https://github.com/$repo/releases" }
if ($env:CHIPACABRA_VERSION) {
    $tag = "v$($env:CHIPACABRA_VERSION.TrimStart('v'))"
    $downloadUrl = "$baseUrl/download/$tag"
} else {
    $downloadUrl = "$baseUrl/latest/download"
}
$installDir = if ($env:CHIPACABRA_INSTALL_DIR) { $env:CHIPACABRA_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA 'Programs\chipacabra' }

if (-not [Environment]::Is64BitOperatingSystem) {
    throw 'install.ps1: only 64-bit Windows is supported'
}
$arch = $env:PROCESSOR_ARCHITECTURE
if ($arch -eq 'ARM64') {
    throw 'install.ps1: Windows on ARM is not supported yet; only Windows x64 is available'
}
if ($arch -ne 'AMD64') {
    throw "install.ps1: unsupported processor architecture: $arch"
}

$target = 'x86_64-pc-windows-msvc'
$archive = "cpc-$target.zip"
$tmpDir = Join-Path ([IO.Path]::GetTempPath()) ("chipacabra-install-" + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $tmpDir | Out-Null
try {
    try {
        [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    } catch {
        # PowerShell 7 and newer .NET use the system TLS defaults.
    }

    Write-Host "Downloading $archive..."
    Invoke-WebRequest -UseBasicParsing -Uri "$downloadUrl/$archive" -OutFile (Join-Path $tmpDir $archive)
    Invoke-WebRequest -UseBasicParsing -Uri "$downloadUrl/SHA256SUMS" -OutFile (Join-Path $tmpDir 'SHA256SUMS')

    $sums = Get-Content -LiteralPath (Join-Path $tmpDir 'SHA256SUMS')
    $entry = $sums | Where-Object { ($_ -split '\s+')[1].TrimStart('*') -eq $archive } | Select-Object -First 1
    if (-not $entry) {
        throw "install.ps1: no checksum for $archive in SHA256SUMS"
    }
    $expected = ($entry -split '\s+')[0].ToLowerInvariant()
    $actual = (Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $tmpDir $archive)).Hash.ToLowerInvariant()
    if ($actual -ne $expected) {
        throw "install.ps1: SHA-256 checksum mismatch for $archive"
    }

    Expand-Archive -LiteralPath (Join-Path $tmpDir $archive) -DestinationPath $tmpDir -Force
    $binary = Join-Path $tmpDir 'cpc.exe'
    if (-not (Test-Path -LiteralPath $binary -PathType Leaf)) {
        throw 'install.ps1: archive does not contain cpc.exe'
    }
    New-Item -ItemType Directory -Force -Path $installDir | Out-Null
    $installed = Join-Path $installDir 'cpc.exe'
    Copy-Item -LiteralPath $binary -Destination $installed -Force

    $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
    if ($null -eq $userPath) {
        $userPath = ''
    }
    $pathEntries = @($userPath -split ';' | Where-Object { $_ -ne '' })
    if ($pathEntries -notcontains $installDir) {
        $newPath = if ($userPath -eq '') { $installDir } else { "$userPath;$installDir" }
        [Environment]::SetEnvironmentVariable('Path', $newPath, 'User')
        Write-Host "Added $installDir to the user PATH."
    }
    $currentEntries = @($env:Path -split ';' | Where-Object { $_ -ne '' })
    if ($currentEntries -notcontains $installDir) {
        $env:Path = "$installDir;$env:Path"
    }

    $version = (& $installed --version).Trim()
    Write-Host "Installed $version to $installed"
    Write-Host ''
    Write-Host 'Next steps: cpc check, cpc tui, cpc upgrade --all'
} finally {
    Remove-Item -LiteralPath $tmpDir -Recurse -Force -ErrorAction SilentlyContinue
}

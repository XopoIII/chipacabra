# Install the chipacabra desktop app and the `cpc` CLI on Windows x64.
#
# Usage:
#   irm https://github.com/Xopoiii/chipacabra/releases/latest/download/install.ps1 | iex
#
# Environment overrides:
#   CHIPACABRA_VERSION      Release tag with or without the leading "v" (default: latest)
#   CHIPACABRA_INSTALL_DIR  CLI destination directory (default: %LOCALAPPDATA%\Programs\chipacabra)
#   CHIPACABRA_BASE_URL     Releases base URL (used for testing)
#   CHIPACABRA_LAUNCH       What to start: gui, tui or none (skips the prompt)
#   CHIPACABRA_NO_LAUNCH    Set to 1 to skip the prompt and start nothing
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
$launch = if ($env:CHIPACABRA_LAUNCH) { $env:CHIPACABRA_LAUNCH.ToLowerInvariant() } else { '' }
if ($env:CHIPACABRA_NO_LAUNCH -eq '1') {
    $launch = 'none'
}
if ($launch -and $launch -notin @('gui', 'tui', 'none')) {
    throw "install.ps1: invalid CHIPACABRA_LAUNCH value: $launch (use gui, tui or none)"
}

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

function Get-ExpectedHash {
    param([string[]] $Sums, [string] $FileName)
    $entry = $Sums | Where-Object { ($_ -split '\s+').Count -ge 2 -and ($_ -split '\s+')[1].TrimStart('*') -eq $FileName } | Select-Object -First 1
    if (-not $entry) {
        throw "install.ps1: no checksum for $FileName in SHA256SUMS"
    }
    return ($entry -split '\s+')[0].ToLowerInvariant()
}

function Test-Checksum {
    param([string[]] $Sums, [string] $FilePath, [string] $FileName)
    $expected = Get-ExpectedHash -Sums $Sums -FileName $FileName
    $actual = (Get-FileHash -Algorithm SHA256 -LiteralPath $FilePath).Hash.ToLowerInvariant()
    if ($actual -ne $expected) {
        throw "install.ps1: SHA-256 checksum mismatch for $FileName"
    }
}

$target = 'x86_64-pc-windows-msvc'
$cliArchive = "cpc-$target.zip"
$guiArchive = "chipacabra-gui-$target-setup.exe"
$tmpDir = Join-Path ([IO.Path]::GetTempPath()) ("chipacabra-install-" + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $tmpDir | Out-Null
try {
    try {
        [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    } catch {
        # PowerShell 7 and newer .NET use the system TLS defaults.
    }

    Write-Host "Downloading $guiArchive, $cliArchive and SHA256SUMS..."
    Invoke-WebRequest -UseBasicParsing -Uri "$downloadUrl/$guiArchive" -OutFile (Join-Path $tmpDir $guiArchive)
    Invoke-WebRequest -UseBasicParsing -Uri "$downloadUrl/$cliArchive" -OutFile (Join-Path $tmpDir $cliArchive)
    Invoke-WebRequest -UseBasicParsing -Uri "$downloadUrl/SHA256SUMS" -OutFile (Join-Path $tmpDir 'SHA256SUMS')

    $sums = Get-Content -LiteralPath (Join-Path $tmpDir 'SHA256SUMS')
    Test-Checksum -Sums $sums -FilePath (Join-Path $tmpDir $guiArchive) -FileName $guiArchive
    Test-Checksum -Sums $sums -FilePath (Join-Path $tmpDir $cliArchive) -FileName $cliArchive

    Expand-Archive -LiteralPath (Join-Path $tmpDir $cliArchive) -DestinationPath $tmpDir -Force
    $binary = Join-Path $tmpDir 'cpc.exe'
    if (-not (Test-Path -LiteralPath $binary -PathType Leaf)) {
        throw 'install.ps1: archive does not contain cpc.exe'
    }
    $guiInstaller = Join-Path $tmpDir $guiArchive

    Write-Host 'Installing the chipacabra desktop app...'
    $installerProcess = Start-Process -FilePath $guiInstaller -ArgumentList '/S' -Wait -PassThru
    if ($installerProcess.ExitCode -ne 0) {
        throw "install.ps1: desktop installer exited with code $($installerProcess.ExitCode)"
    }

    $uninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\chipacabra'
    $guiDir = $null
    if (Test-Path -LiteralPath $uninstallKey) {
        $uninstallEntry = Get-ItemProperty -LiteralPath $uninstallKey -ErrorAction SilentlyContinue
        if ($null -ne $uninstallEntry -and $uninstallEntry.PSObject.Properties.Name -contains 'InstallLocation') {
            $guiDir = ([string]$uninstallEntry.InstallLocation).Trim('"')
        }
    }
    if (-not $guiDir) {
        $guiDir = Join-Path $env:LOCALAPPDATA 'chipacabra'
    }
    if (-not (Test-Path -LiteralPath $guiDir -PathType Container)) {
        throw "install.ps1: desktop app install directory was not found: $guiDir"
    }
    $guiExe = Join-Path $guiDir 'chipacabra-gui.exe'
    if (-not (Test-Path -LiteralPath $guiExe -PathType Leaf)) {
        $candidate = Get-ChildItem -LiteralPath $guiDir -Filter '*.exe' -File |
            Where-Object { $_.Name -notin @('uninstall.exe', 'uninstaller.exe') } |
            Select-Object -First 1
        if ($null -eq $candidate) {
            throw "install.ps1: desktop app executable was not found in $guiDir"
        }
        $guiExe = $candidate.FullName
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
    Write-Host "Installed chipacabra desktop app to $guiExe"

    $interactive = $false
    if ([Environment]::UserInteractive) {
        try {
            $interactive = -not [Console]::IsInputRedirected -and -not [Console]::IsOutputRedirected
        } catch {
            $interactive = $false
        }
    }
    if (-not $launch -and $interactive) {
        Write-Host ''
        Write-Host 'What do you want to launch?'
        Write-Host '  1) chipacabra desktop app'
        Write-Host '  2) cpc terminal UI (TUI)'
        Write-Host '  3) Nothing'
        $choice = Read-Host 'Choice [1]'
        if ([string]::IsNullOrWhiteSpace($choice)) {
            $choice = '1'
        }
        switch ($choice.Trim().ToLowerInvariant()) {
            '1' { $launch = 'gui' }
            'g' { $launch = 'gui' }
            'gui' { $launch = 'gui' }
            '2' { $launch = 'tui' }
            't' { $launch = 'tui' }
            'tui' { $launch = 'tui' }
            '3' { $launch = 'none' }
            'n' { $launch = 'none' }
            'none' { $launch = 'none' }
            default { throw "install.ps1: invalid launch choice: $choice" }
        }
    } elseif (-not $launch) {
        $launch = 'none'
    }

    switch ($launch) {
        'gui' {
            Write-Host ''
            Write-Host "Launching $guiExe..."
            Start-Process -FilePath $guiExe | Out-Null
        }
        'tui' {
            & $installed tui
        }
        'none' {
            Write-Host ''
            Write-Host "Next steps: open `"$guiExe`" or run `"$installed`" tui for the terminal UI."
        }
    }
} finally {
    Remove-Item -LiteralPath $tmpDir -Recurse -Force -ErrorAction SilentlyContinue
}

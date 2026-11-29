# DM Studio installer and updater for Windows x64 (NVIDIA GPU).
#
#   irm https://raw.githubusercontent.com/shmmsra/dmstudio/main/scripts/install.ps1 | iex
#
# Re-run to update. Extracts the latest GitHub Release zip, or the version in
# $env:DMSTUDIO_VERSION (for example v0.2.0), to %LOCALAPPDATA%\Programs\DM Studio
# and adds a Start menu shortcut without administrator rights. Models,
# settings, and images live in the user's app-data folder and are never touched.
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

$Repo = if ($env:DMSTUDIO_REPO) { $env:DMSTUDIO_REPO } else { "shmmsra/dmstudio" }
$Version = if ($env:DMSTUDIO_VERSION) { $env:DMSTUDIO_VERSION } else { "latest" }
$Asset = "DMStudio-windows-x64.zip"

if (-not [Environment]::Is64BitOperatingSystem) {
    throw "DM Studio requires 64-bit Windows."
}

$nvidia = Get-CimInstance Win32_VideoController -ErrorAction SilentlyContinue |
    Where-Object { $_.Name -like "*NVIDIA*" }
if (-not $nvidia) {
    Write-Warning "No NVIDIA GPU was found. DM Studio installs, but image generation on Windows needs an NVIDIA GPU and driver."
}

if (Get-Process -Name "dmstudio", "DM Studio", "dmstudio-inference-worker" -ErrorAction SilentlyContinue) {
    throw "DM Studio is running; close it and run the script again."
}

$Url = if ($Version -eq "latest") {
    "https://github.com/$Repo/releases/latest/download/$Asset"
} else {
    "https://github.com/$Repo/releases/download/$Version/$Asset"
}

$InstallDir = Join-Path $env:LOCALAPPDATA "Programs\DM Studio"
$ProgramsDir = Split-Path $InstallDir
$InstallId = [Guid]::NewGuid()
$Work = Join-Path $ProgramsDir ".dmstudio-$InstallId"
$Previous = Join-Path $ProgramsDir "DM Studio.previous-$InstallId"
New-Item -ItemType Directory -Path $ProgramsDir -Force | Out-Null
New-Item -ItemType Directory -Path $Work | Out-Null
try {
    $Zip = Join-Path $Work $Asset
    Write-Host "Downloading $Url"
    Invoke-WebRequest -Uri $Url -OutFile $Zip -UseBasicParsing
    # Expand-Archive can resolve PowerShell 7's Archive module from
    # Windows PowerShell 5.1, which calls an overload .NET Framework lacks.
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [System.IO.Compression.ZipFile]::ExtractToDirectory($Zip, $Work)
    $Unpacked = Join-Path $Work "DMStudio"
    foreach ($Required in @(
        "dmstudio.exe", "dmstudio-inference-worker.exe", "dmstudio-sdcpp-bridge.dll",
        "cudart64_*.dll", "cublas64_*.dll", "cublasLt64_*.dll"
    )) {
        if (-not (Test-Path -Path (Join-Path $Unpacked $Required) -PathType Leaf)) {
            throw "The download does not contain DMStudio\$Required."
        }
    }
    if (Test-Path -LiteralPath $InstallDir) {
        Move-Item -LiteralPath $InstallDir -Destination $Previous
    }
    try {
        Move-Item -LiteralPath $Unpacked -Destination $InstallDir
    } catch {
        $InstallError = $_
        if (Test-Path -LiteralPath $Previous) {
            try {
                if (Test-Path -LiteralPath $InstallDir) {
                    throw "The installation destination already exists."
                }
                Move-Item -LiteralPath $Previous -Destination $InstallDir
            } catch {
                throw "Installation failed: $($InstallError.Exception.Message). The previous version is at $Previous; restore it manually. Restore error: $($_.Exception.Message)"
            }
        }
        throw $InstallError
    }
    if (Test-Path -LiteralPath $Previous) {
        Remove-Item -LiteralPath $Previous -Recurse -Force
    }
} finally {
    try {
        Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction Stop
    } catch {
        Write-Warning "Could not remove temporary installation files at $($Work): $($_.Exception.Message)"
    }
}

$Shortcut = Join-Path ([Environment]::GetFolderPath("Programs")) "DM Studio.lnk"
$link = (New-Object -ComObject WScript.Shell).CreateShortcut($Shortcut)
$link.TargetPath = Join-Path $InstallDir "dmstudio.exe"
$link.WorkingDirectory = $InstallDir
$link.Save()

Write-Host "DM Studio installed in $InstallDir. Open it from the Start menu."

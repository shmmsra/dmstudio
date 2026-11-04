# DM Studio installer and updater for Windows x64 (NVIDIA GPU).
#
#   irm https://raw.githubusercontent.com/shmmsra/dmstudio/main/scripts/install.ps1 | iex
#
# Re-run to update. Installs the latest GitHub Release for the current user
# (no administrator rights) unless $env:DMSTUDIO_VERSION (for example v0.2.0)
# is set. Models, settings, and images live in the user's app-data folder and
# are never touched.
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

$Repo = if ($env:DMSTUDIO_REPO) { $env:DMSTUDIO_REPO } else { "shmmsra/dmstudio" }
$Version = if ($env:DMSTUDIO_VERSION) { $env:DMSTUDIO_VERSION } else { "latest" }
$Asset = "DMStudio-windows-x64-setup.exe"

if (-not [Environment]::Is64BitOperatingSystem) {
    throw "DM Studio requires 64-bit Windows."
}

$nvidia = Get-CimInstance Win32_VideoController -ErrorAction SilentlyContinue |
    Where-Object { $_.Name -like "*NVIDIA*" }
if (-not $nvidia) {
    Write-Warning "No NVIDIA GPU was found. DM Studio installs, but image generation on Windows needs an NVIDIA GPU and driver."
}

if (Get-Process -Name "dmstudio", "DM Studio", "dmstudio-inference-worker" -ErrorAction SilentlyContinue) {
    throw "DM Studio is running; close it and run the installer again."
}

$Url = if ($Version -eq "latest") {
    "https://github.com/$Repo/releases/latest/download/$Asset"
} else {
    "https://github.com/$Repo/releases/download/$Version/$Asset"
}

$Setup = Join-Path ([IO.Path]::GetTempPath()) "dmstudio-$([Guid]::NewGuid())-setup.exe"
try {
    Write-Host "Downloading $Url"
    Invoke-WebRequest -Uri $Url -OutFile $Setup -UseBasicParsing
    Write-Host "Installing DM Studio for the current user..."
    $process = Start-Process -FilePath $Setup -ArgumentList "/S" -Wait -PassThru
    if ($process.ExitCode -ne 0) {
        throw "The installer exited with code $($process.ExitCode)."
    }
} finally {
    Remove-Item -Path $Setup -Force -ErrorAction SilentlyContinue
}

Write-Host "DM Studio installed. Open it from the Start menu."

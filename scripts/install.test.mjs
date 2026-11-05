import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { test } from "node:test";

const repo = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const harness = String.raw`
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
$root = $env:DMS_TEST_ROOT
$installDir = Join-Path $env:LOCALAPPDATA "Programs\DM Studio"
$installedExe = Join-Path $installDir "dmstudio.exe"
$archiveApp = Join-Path $root "archive\DMStudio"
New-Item -ItemType Directory -Path $archiveApp -Force | Out-Null
foreach ($file in @(
    "dmstudio.exe", "dmstudio-inference-worker.exe", "dmstudio-sdcpp-bridge.dll",
    "cudart64_12.dll", "cublas64_12.dll", "cublasLt64_12.dll"
)) {
    if (($env:DMS_TEST_CASE -eq "missing-exe" -and $file -eq "dmstudio.exe") -or
        ($env:DMS_TEST_CASE -eq "missing-runtime" -and $file -eq "dmstudio-sdcpp-bridge.dll")) {
        continue
    }
    Set-Content -LiteralPath (Join-Path $archiveApp $file) -Value "new"
}
if ($env:DMS_TEST_CASE -ne "fresh") {
    New-Item -ItemType Directory -Path $installDir -Force | Out-Null
    Set-Content -LiteralPath $installedExe -Value "old"
}
$env:DMS_TEST_ZIP = Join-Path $root "release.zip"
Compress-Archive -Path $archiveApp -DestinationPath $env:DMS_TEST_ZIP

function Get-CimInstance {
    [CmdletBinding()] param([string]$ClassName)
    [PSCustomObject]@{ Name = "NVIDIA test GPU" }
}
function Get-Process {
    [CmdletBinding()] param([string[]]$Name)
}
function Invoke-WebRequest {
    [CmdletBinding()] param([string]$Uri, [string]$OutFile, [switch]$UseBasicParsing)
    Copy-Item -LiteralPath $env:DMS_TEST_ZIP -Destination $OutFile
}
function New-Object {
    [CmdletBinding()] param(
        [Parameter(Position=0)][string]$TypeName, [string]$ComObject, [object[]]$ArgumentList,
        [System.Collections.IDictionary]$Property, [switch]$Strict
    )
    if ($ComObject -ne "WScript.Shell") {
        return Microsoft.PowerShell.Utility\New-Object @PSBoundParameters
    }
    $shell = [PSCustomObject]@{}
    $shell | Add-Member -MemberType ScriptMethod -Name CreateShortcut -Value {
        param($path)
        $global:TestShortcut = [PSCustomObject]@{
            TargetPath = ""
            WorkingDirectory = ""
            Path = $path
        }
        $global:TestShortcut | Add-Member -MemberType ScriptMethod -Name Save -Value {}
        return $global:TestShortcut
    }
    return $shell
}
function Move-Item {
    [CmdletBinding()] param([string]$Path, [string]$LiteralPath, [string]$Destination)
    $source = if ($LiteralPath) { $LiteralPath } else { $Path }
    $leaf = Split-Path -Leaf $source
    if ($env:DMS_TEST_CASE -in @("failed-promotion", "failed-rollback") -and $Destination -eq $installDir) {
        if ($leaf -eq "DMStudio" -or $leaf -like "DM Studio.new-*") {
            throw "simulated promotion failure"
        }
        if ($env:DMS_TEST_CASE -eq "failed-rollback" -and $leaf -like "DM Studio.previous-*") {
            throw "simulated restore failure"
        }
    }
    Microsoft.PowerShell.Management\Move-Item -LiteralPath $source -Destination $Destination
}
function Remove-Item {
    [CmdletBinding()] param([string]$Path, [string]$LiteralPath, [switch]$Recurse, [switch]$Force)
    $source = if ($LiteralPath) { $LiteralPath } else { $Path }
    if ($env:DMS_TEST_CASE -eq "failed-cleanup" -and (Split-Path -Leaf $source) -like ".dmstudio-*") {
        Write-Error "simulated cleanup failure"
        return
    }
    Microsoft.PowerShell.Management\Remove-Item @PSBoundParameters
}

$failed = $false
$caughtError = ""
$warnings = @()
try {
    $warnings = @(& $env:DMS_TEST_SCRIPT 3>&1)
} catch {
    $failed = $true
    $caughtError = "$($_.Exception.Message) ($($_.ScriptStackTrace))"
}
$expectedFailure = $env:DMS_TEST_CASE -in @("missing-exe", "missing-runtime", "failed-promotion", "failed-rollback")
if ($failed -ne $expectedFailure) {
    throw "Unexpected installer result: failed=$failed, expected=$expectedFailure; $caughtError"
}
if ($env:DMS_TEST_CASE -in @("missing-exe", "missing-runtime") -and $caughtError -notlike "*does not contain*") {
    throw "Wrong error for incomplete archive: $caughtError"
}
if ($env:DMS_TEST_CASE -eq "failed-promotion" -and $caughtError -notlike "*simulated promotion failure*") {
    throw "Wrong error for failed promotion: $caughtError"
}
if ($env:DMS_TEST_CASE -eq "failed-rollback") {
    $previous = @(Get-ChildItem -LiteralPath (Split-Path $installDir) -Filter "DM Studio.previous-*" -Directory)
    if ($previous.Count -ne 1 -or -not $caughtError.Contains($previous[0].FullName) -or
        $caughtError -notlike "*simulated restore failure*") {
        throw "The previous installation's recovery path was not reported: $caughtError"
    }
    $installedExe = Join-Path $previous[0].FullName "dmstudio.exe"
}
if (-not (Test-Path -LiteralPath $installedExe -PathType Leaf)) { throw "Installed executable was lost" }
$expected = if ($expectedFailure) { "old" } else { "new" }
if ((Get-Content -LiteralPath $installedExe -Raw).Trim() -ne $expected) {
    throw "Installed executable has unexpected contents"
}
if (-not $expectedFailure -and
    ($global:TestShortcut.TargetPath -ne $installedExe -or
     $global:TestShortcut.WorkingDirectory -ne $installDir)) {
    throw "Start menu shortcut points to the wrong location"
}
if ($env:DMS_TEST_CASE -eq "failed-cleanup") {
    $work = @(Get-ChildItem -LiteralPath (Split-Path $installDir) -Filter ".dmstudio-*" -Force -Directory)
    $cleanupWarnings = @($warnings | Where-Object { $_ -is [System.Management.Automation.WarningRecord] })
    if ($work.Count -ne 1 -or $cleanupWarnings.Count -ne 1 -or
        -not $cleanupWarnings[0].Message.Contains($work[0].FullName)) {
        throw "The cleanup failure and its path were not reported"
    }
}
$leftovers = @(Get-ChildItem -LiteralPath (Split-Path $installDir) -Force |
    Where-Object {
        ($env:DMS_TEST_CASE -ne "failed-cleanup" -and $_.Name -like ".dmstudio-*") -or
        $_.Name -like "DM Studio.new-*" -or
        ($env:DMS_TEST_CASE -ne "failed-rollback" -and $_.Name -like "DM Studio.previous-*")
    })
if ($leftovers.Count -ne 0) { throw "Temporary installation directories remain" }
`;

function runInstallerScenario(scenario) {
  const tmp = join(repo, "tmp");
  mkdirSync(tmp, { recursive: true });
  const root = mkdtempSync(join(tmp, "dms-windows-install-"));
  const temp = join(root, "temp");
  mkdirSync(temp);
  try {
    const result = spawnSync(
      "powershell.exe",
      [
        "-NoProfile",
        "-NonInteractive",
        "-EncodedCommand",
        Buffer.from(harness, "utf16le").toString("base64"),
      ],
      {
        encoding: "utf8",
        timeout: 60_000,
        env: {
          ...process.env,
          LOCALAPPDATA: join(root, "local"),
          TEMP: temp,
          TMP: temp,
          DMSTUDIO_REPO: "test/dmstudio",
          DMSTUDIO_VERSION: "latest",
          DMS_TEST_ROOT: root,
          DMS_TEST_SCRIPT: join(repo, "scripts", "install.ps1"),
          DMS_TEST_CASE: scenario,
        },
      },
    );
    assert.equal(
      result.status,
      0,
      `${scenario} failed:\n${result.stdout}\n${result.stderr}\n${result.error ?? ""}`,
    );
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
}

for (const scenario of [
  "fresh",
  "update",
  "missing-exe",
  "missing-runtime",
  "failed-promotion",
  "failed-rollback",
  "failed-cleanup",
]) {
  test(
    `Windows ZIP installation: ${scenario}`,
    { skip: process.platform !== "win32" },
    () => runInstallerScenario(scenario),
  );
}

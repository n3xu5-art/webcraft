<#
.SYNOPSIS
  Build and package WebCraft for Windows.

.DESCRIPTION
  Adapted from storytold/figcraft e01da4b (packaging/windows/package.ps1). Produces, in $env:DIST
  (default: dist/release):
    webcraft-<version>-windows-<arch>-portable.zip   webcraft.exe and webcraft-cli.exe, the licences, and the readme

  ArtCraft Launcher finds the zip by the end of that name, and installs it only when webcraft.exe's ProductVersion is the version.

  The alpha has no installer. The binaries link the C runtime statically (+crt-static), so the zip
  needs no Visual C++ redistributable. Signing is optional and off for the alpha: it happens only
  when the shared release workflow's signing script (CRAFT_SIGN_SCRIPT) is set and a signing
  certificate or Azure Trusted Signing secrets are present; otherwise the files ship unsigned, with a
  warning. README.md says how to open an unsigned app.

  Needs: Rust (MSVC toolchain + the target).

.EXAMPLE
  pwsh packaging/windows/package.ps1 -Arch x64
  pwsh packaging/windows/package.ps1 -Arch arm64 -SkipBuild
#>
param(
  [ValidateSet('x64', 'arm64')] [string] $Arch = 'x64',
  [switch] $SkipBuild
)
$ErrorActionPreference = 'Stop'
$Root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path

function Invoke-Native([string] $What, [scriptblock] $Block) {
  Write-Output "==> $What"
  & $Block
  if ($LASTEXITCODE -ne 0) { throw "$What failed with exit code $LASTEXITCODE" }
}

# The version lives in one place: [workspace.package] version in the root Cargo.toml.
$Version = $env:WEBCRAFT_VERSION
if (-not $Version) {
  $inPkg = $false
  foreach ($line in Get-Content (Join-Path $Root 'Cargo.toml')) {
    if ($line -match '^\s*\[') { $inPkg = ($line.Trim() -eq '[workspace.package]'); continue }
    if ($inPkg -and $line -match '^\s*version\s*=\s*"([^"]+)"') { $Version = $Matches[1]; break }
  }
}
if (-not $Version) { throw 'could not read [workspace.package] version from Cargo.toml' }

$Target = switch ($Arch) { 'x64' { 'x86_64-pc-windows-msvc' } 'arm64' { 'aarch64-pc-windows-msvc' } }
$Dist = if ($env:DIST) { $env:DIST } else { Join-Path $Root 'dist\release' }
$TargetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $Root 'target' }
New-Item -ItemType Directory -Force -Path $Dist | Out-Null

# One variable carries the commit: crates/export/build.rs reads WEBCRAFT_GIT_REV (and WEBCRAFT_BUILD_SHA).
if (-not $env:WEBCRAFT_BUILD_SHA) { $env:WEBCRAFT_BUILD_SHA = (git -C $Root rev-parse HEAD 2>$null) }
if ($env:WEBCRAFT_BUILD_SHA) { $env:WEBCRAFT_GIT_REV = $env:WEBCRAFT_BUILD_SHA }
if (-not $env:WEBCRAFT_BUILD_DATE) { $env:WEBCRAFT_BUILD_DATE = (Get-Date).ToUniversalTime().ToString('yyyy-MM-dd') }

$Bins = @('webcraft', 'webcraft-cli')
Write-Output "WebCraft $Version for Windows $Arch ($Target): $($Bins -join ', ')"

if (-not $SkipBuild) {
  # Static CRT: no VC++ redistributable needed. Scoped to the target so host build scripts and
  # proc-macros are unaffected.
  $flagVar = 'CARGO_TARGET_' + ($Target.ToUpper() -replace '-', '_') + '_RUSTFLAGS'
  [Environment]::SetEnvironmentVariable($flagVar, '-C target-feature=+crt-static')
  $pkgs = @(); foreach ($b in $Bins) { $pkgs += @('-p', $b) }
  Invoke-Native "cargo build ($Target)" { cargo build --release --locked @pkgs --target $Target }
}

$Bin = Join-Path $TargetDir "$Target\release"

# Check both binaries' PE headers before packaging. Machine (COFF header) must match -Arch, so an
# x64 build can never ship labelled arm64. Subsystem (optional header): 2 = Windows GUI, 3 = console.
# The editor must be GUI (no console window opens with it); the command line must stay console so its
# output reaches the terminal.
function Get-PeHeader([string] $Path) {
  $bytes = [System.IO.File]::ReadAllBytes($Path)
  $pe = [BitConverter]::ToInt32($bytes, 0x3C)
  return @{ Machine = [BitConverter]::ToUInt16($bytes, $pe + 4); Subsystem = [BitConverter]::ToUInt16($bytes, $pe + 0x5C) }
}
$Machine = switch ($Arch) { 'x64' { 0x8664 } 'arm64' { 0xAA64 } }
foreach ($check in @(@('webcraft.exe', 2), @('webcraft-cli.exe', 3))) {
  $h = Get-PeHeader (Join-Path $Bin $check[0])
  if ($h.Machine -ne $Machine) { throw "$($check[0]) is for machine 0x$('{0:X}' -f $h.Machine), expected 0x$('{0:X}' -f $Machine) ($Arch)" }
  if ($h.Subsystem -ne $check[1]) { throw "$($check[0]) has PE subsystem $($h.Subsystem), expected $($check[1])" }
  Write-Output "ok $($check[0]): $Arch, PE subsystem $($h.Subsystem)"
}
$Listed = (Get-Item (Join-Path $Bin 'webcraft.exe')).VersionInfo.ProductVersion
if ($Listed -ne $Version) { throw "webcraft.exe says ProductVersion '$Listed', expected '$Version'" }

$Name = "webcraft-$Version-windows-$Arch"
$Stage = Join-Path $TargetDir "windows-package\$Name"
Remove-Item -Recurse -Force $Stage -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $Stage | Out-Null
foreach ($b in $Bins) { Copy-Item (Join-Path $Bin "$b.exe") $Stage }

# ---- signing: optional, off for the alpha -------------------------------------------------------
# The shared workflow's script (set up by its `setup-windows-signing` step) signs with the
# certificate or the Azure Trusted Signing secrets in the environment. With neither, ship unsigned.
$CanSign = ($env:CRAFT_SIGN_SCRIPT) -and (
  ($env:WINDOWS_CERTIFICATE -and $env:WINDOWS_CERTIFICATE_PASSWORD) -or
  ($env:AZURE_TENANT_ID -and $env:AZURE_CLIENT_ID -and $env:AZURE_CLIENT_SECRET -and $env:AZURE_SIGNING_ENDPOINT -and $env:AZURE_SIGNING_ACCOUNT -and $env:AZURE_CERT_PROFILE))
if ($CanSign) {
  & $env:CRAFT_SIGN_SCRIPT @(Get-ChildItem -Path $Stage -Filter '*.exe' | ForEach-Object { $_.FullName })
  if ($LASTEXITCODE -ne 0) { throw "signing failed with exit code $LASTEXITCODE" }
} else {
  $msg = 'Windows: no signing certificate configured; the executables are unsigned'
  if ($env:GITHUB_ACTIONS) { Write-Output "::warning::$msg" } else { Write-Warning $msg }
}

# ---- zip ----------------------------------------------------------------------------------------
foreach ($f in 'README.md', 'LICENSE', 'LICENSE-MIT', 'LICENSE-APACHE', 'NOTICE', 'ATTRIBUTION.md') {
  $p = Join-Path $Root $f
  if (Test-Path $p) { Copy-Item $p $Stage }
}
$Zip = Join-Path $Dist "$Name-portable.zip"
Remove-Item -Force $Zip -ErrorAction SilentlyContinue
Compress-Archive -Path $Stage -DestinationPath $Zip

# Smoke-test when this machine can run the build. An ARM64 build made on an x64 runner can't run here.
$HostArch = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString().ToLowerInvariant()
if ($Arch -ne 'arm64' -or $HostArch -eq 'arm64') {
  # webcraft.exe is a GUI-subsystem exe: pipe it so PowerShell waits and shows its --version output.
  Invoke-Native 'webcraft-cli.exe --version' { & (Join-Path $Stage 'webcraft-cli.exe') --version | Out-Host }
  Invoke-Native 'webcraft.exe --version' { & (Join-Path $Stage 'webcraft.exe') --version | Out-Host }
} else {
  Write-Output "skipping --version: an $Arch build doesn't run on this $HostArch machine"
}
Get-Item $Zip | Format-Table Name, Length

#Requires -Version 7.0
<#
  Packages a Tauri release build as an MSIX for the Microsoft Store.
  The Store re-signs submissions, so the package is produced unsigned.
#>
param(
  [Parameter(Mandatory)][ValidateSet('x64', 'arm64')] [string] $Architecture,
  # Cargo target triple used for the Tauri build; empty for the host target.
  [string] $Target = '',
  [string] $Version = '',
  # Partner Center identity. Defaults are fine for a local package; the Store
  # rejects them, so set the MSIX_* variables (or pass the parameters) with the
  # values reserved for the product in Partner Center before submitting.
  [string] $IdentityName = $env:MSIX_IDENTITY_NAME,
  [string] $Publisher = $env:MSIX_PUBLISHER,
  [string] $PublisherDisplayName = $env:MSIX_PUBLISHER_DISPLAY_NAME,
  [string] $DisplayName = 'Chess'
)

$ErrorActionPreference = 'Stop'
if (-not $IsWindows) { throw 'MSIX packaging requires Windows and the Windows SDK.' }

function Escape([string] $value) { [System.Security.SecurityElement]::Escape($value) }

$root = Split-Path $PSScriptRoot -Parent
$tauriDir = Join-Path $root 'src-tauri'
$config = Get-Content (Join-Path $tauriDir 'tauri.conf.json') -Raw | ConvertFrom-Json
$binary = $config.mainBinaryName ?? 'chess'

if (-not $Version) { $Version = (Get-Content (Join-Path $root 'package.json') -Raw | ConvertFrom-Json).version }
if ($Version -notmatch '^(\d+)\.(\d+)\.(\d+)(?:\.(\d+))?') { throw "Cannot convert '$Version' to an MSIX version." }
$versionQuad = "$($Matches[1]).$($Matches[2]).$($Matches[3]).$(if ($Matches[4]) { $Matches[4] } else { '0' })"

if (-not $IdentityName) { $IdentityName = $config.identifier }
if (-not $Publisher) { $Publisher = 'CN=Aditya Sharma' }
if (-not $PublisherDisplayName) { $PublisherDisplayName = 'Aditya Sharma' }

$releaseDir = if ($Target) { Join-Path $tauriDir "target/$Target/release" } else { Join-Path $tauriDir 'target/release' }
$exe = Join-Path $releaseDir "$binary.exe"
if (-not (Test-Path $exe)) { throw "Missing $exe. Run the Windows Tauri build first." }

$outDir = Join-Path $tauriDir 'target/msix'
$stage = Join-Path $outDir 'stage'
Remove-Item -Recurse -Force $stage -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path (Join-Path $stage 'Assets'), $outDir | Out-Null

Copy-Item $exe $stage
Get-ChildItem $releaseDir -Filter '*.dll' -File | Copy-Item -Destination $stage
$runtimeDir = Join-Path $tauriDir "target/windows-runtime/$Architecture"
if (Test-Path $runtimeDir) {
  Get-ChildItem $runtimeDir -Filter '*.dll' -File | Copy-Item -Destination $stage
} else {
  Write-Warning "No VC++ runtime staged at $runtimeDir; the package will rely on the system runtime."
}

# Runtime resources, resolved next to the executable (see bundle.resources).
$resources = [ordered]@{
  'sound'                       = 'sound'
  'aixchess.duckdb_extension'    = 'aixchess.duckdb_extension'
  'src-tauri/resources/openings' = 'openings'
  'src-tauri/resources/vision'   = 'vision'
}
foreach ($entry in $resources.GetEnumerator()) {
  $source = Join-Path $root $entry.Key
  if (-not (Test-Path $source)) { throw "Missing runtime resource: $source" }
  Copy-Item -Recurse -Force $source (Join-Path $stage $entry.Value)
}

foreach ($asset in 'Square44x44Logo.png', 'Square150x150Logo.png', 'StoreLogo.png') {
  Copy-Item (Join-Path $tauriDir "icons/$asset") (Join-Path $stage "Assets/$asset")
}

$manifest = @"
<?xml version="1.0" encoding="utf-8"?>
<Package
  xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
  xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
  xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities"
  IgnorableNamespaces="uap rescap">
  <Identity Name="$(Escape $IdentityName)" Publisher="$(Escape $Publisher)" Version="$versionQuad" ProcessorArchitecture="$Architecture" />
  <Properties>
    <DisplayName>$(Escape $DisplayName)</DisplayName>
    <PublisherDisplayName>$(Escape $PublisherDisplayName)</PublisherDisplayName>
    <Logo>Assets\StoreLogo.png</Logo>
  </Properties>
  <Resources>
    <Resource Language="en-us" />
  </Resources>
  <Dependencies>
    <TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.17763.0" MaxVersionTested="10.0.26100.0" />
  </Dependencies>
  <Applications>
    <Application Id="Chess" Executable="$binary.exe" EntryPoint="Windows.FullTrustApplication">
      <uap:VisualElements
        DisplayName="$(Escape $DisplayName)"
        Description="Chess GUI"
        BackgroundColor="#1f1f1f"
        Square44x44Logo="Assets\Square44x44Logo.png"
        Square150x150Logo="Assets\Square150x150Logo.png" />
      <Extensions>
        <uap:Extension Category="windows.protocol">
          <uap:Protocol Name="chess" />
        </uap:Extension>
      </Extensions>
    </Application>
  </Applications>
  <Capabilities>
    <rescap:Capability Name="runFullTrust" />
  </Capabilities>
</Package>
"@
[System.IO.File]::WriteAllText(
  (Join-Path $stage 'AppxManifest.xml'),
  $manifest,
  [System.Text.UTF8Encoding]::new($false)
)

$makeAppx = (Get-Command makeappx.exe -ErrorAction SilentlyContinue)?.Source
if (-not $makeAppx) {
  $makeAppx = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin" -Filter makeappx.exe -Recurse -ErrorAction SilentlyContinue |
    Where-Object { $_.Directory.Name -eq 'x64' } |
    Sort-Object FullName -Descending |
    Select-Object -First 1 -ExpandProperty FullName
}
if (-not $makeAppx) { throw 'MakeAppx.exe not found. Install the Windows SDK MSIX packaging tools.' }

$package = Join-Path $outDir "Chess_${versionQuad}_${Architecture}.msix"
Remove-Item $package -Force -ErrorAction SilentlyContinue
& $makeAppx pack /o /d $stage /p $package
if ($LASTEXITCODE -ne 0) { throw "MakeAppx failed with exit code $LASTEXITCODE." }

Remove-Item -Recurse -Force $stage
Write-Host "MSIX package created: $package"

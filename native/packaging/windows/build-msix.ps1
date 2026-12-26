#Requires -Version 7.0
<#
  Packages a staged native Windows build as an MSIX for the Microsoft Store.
  The Store re-signs submissions, so the package is produced unsigned.
#>
param(
  [Parameter(Mandatory)][ValidateSet('x64', 'arm64')] [string] $Architecture,
  [string] $Dist = 'dist',
  [string] $Output = '',
  [string] $Version = '',
  [string] $IdentityName = $env:MSIX_IDENTITY_NAME,
  [string] $Publisher = $env:MSIX_PUBLISHER,
  [string] $PublisherDisplayName = $env:MSIX_PUBLISHER_DISPLAY_NAME,
  [string] $DisplayName = 'Chess'
)

$ErrorActionPreference = 'Stop'
if (-not $IsWindows) { throw 'MSIX packaging requires Windows and the Windows SDK.' }

function Escape([string] $value) { [System.Security.SecurityElement]::Escape($value) }

$root = (Resolve-Path (Join-Path $PSScriptRoot '../../..')).Path
$distDir = if ([System.IO.Path]::IsPathRooted($Dist)) { $Dist } else { Join-Path $root $Dist }
if (-not (Test-Path (Join-Path $distDir 'chess.exe'))) {
  throw "Missing $distDir\chess.exe. Run the Windows build and resource staging first."
}
if (-not $Version) { $Version = (Get-Content (Join-Path $root 'package.json') -Raw | ConvertFrom-Json).version }
if ($Version -notmatch '^(\d+)\.(\d+)\.(\d+)(?:\.(\d+))?') { throw "Cannot convert '$Version' to an MSIX version." }
$versionQuad = "$($Matches[1]).$($Matches[2]).$($Matches[3]).$(if ($Matches[4]) { $Matches[4] } else { '0' })"

if (-not $IdentityName) { $IdentityName = 'app.chess.desktop' }
if (-not $Publisher) { $Publisher = 'CN=Aditya Sharma' }
if (-not $PublisherDisplayName) { $PublisherDisplayName = 'Aditya Sharma' }

if (-not $Output) { $Output = Join-Path $root "msix-out/Chess_${Version}_${Architecture}.msix" }
$outputFull = if ([System.IO.Path]::IsPathRooted($Output)) { $Output } else { Join-Path $root $Output }
$outDir = Split-Path $outputFull -Parent
$stage = Join-Path $env:RUNNER_TEMP "chess-msix-stage-$Architecture"
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Force -Path (Join-Path $stage 'Assets'), $outDir | Out-Null

Copy-Item (Join-Path $distDir '*') $stage -Recurse -Force
foreach ($asset in 'Square44x44Logo.png', 'Square150x150Logo.png', 'StoreLogo.png') {
  $source = Join-Path $distDir "icons/$asset"
  if (-not (Test-Path $source)) { $source = Join-Path $root "src-tauri/icons/$asset" }
  if (-not (Test-Path $source)) { throw "Missing MSIX asset: $source" }
  Copy-Item $source (Join-Path $stage "Assets/$asset") -Force
}

$template = Get-Content (Join-Path $PSScriptRoot 'AppxManifest.xml.template') -Raw
$manifest = $template.Replace('@IDENTITY_NAME@', (Escape $IdentityName))
$manifest = $manifest.Replace('@PUBLISHER@', (Escape $Publisher))
$manifest = $manifest.Replace('@VERSION_QUAD@', $versionQuad)
$manifest = $manifest.Replace('@ARCH@', $Architecture)
$manifest = $manifest.Replace('@DISPLAY_NAME@', (Escape $DisplayName))
$manifest = $manifest.Replace('@PUBLISHER_DISPLAY_NAME@', (Escape $PublisherDisplayName))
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

Remove-Item $outputFull -Force -ErrorAction SilentlyContinue
& $makeAppx pack /o /d $stage /p $outputFull
if ($LASTEXITCODE -ne 0) { throw "MakeAppx failed with exit code $LASTEXITCODE." }
Remove-Item $stage -Recurse -Force
Write-Host "MSIX package created: $outputFull"

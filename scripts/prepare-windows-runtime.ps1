param(
  [ValidateSet('x64', 'arm64')]
  [string]$Architecture = 'x64'
)

$ErrorActionPreference = 'Stop'

$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$vs = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (!$vs) { throw 'Visual Studio C++ build tools not found' }

$version = (Get-Content "$vs\VC\Auxiliary\Build\Microsoft.VCRedistVersion.default.txt" -Raw).Trim()
$target = New-Item -ItemType Directory -Force -Path "$PSScriptRoot\..\src-tauri\target"
$runtimeDir = Join-Path $target "windows-runtime\$Architecture"
if (Test-Path $runtimeDir) { Remove-Item -Recurse -Force $runtimeDir }
New-Item -ItemType Directory -Force -Path $runtimeDir | Out-Null

$resources = @{}
$redistDir = "$vs\VC\Redist\MSVC\$version\$Architecture"
if (Test-Path $redistDir) {
    Get-ChildItem "$redistDir\Microsoft.VC*.CRT\*.dll" -File | ForEach-Object {
        Copy-Item -Path $_.FullName -Destination (Join-Path $runtimeDir $_.Name) -Force
        $resources.Add("target/windows-runtime/$Architecture/$($_.Name)", $_.Name)
    }
    foreach ($dll in 'msvcp140.dll', 'vcruntime140.dll') {
        if ($dll -notin $resources.Values) { throw "Missing $Architecture runtime DLL $dll in MSVC $version" }
    }
} else {
    Write-Warning "VC++ redist for $Architecture not found at $redistDir; skipping runtime bundling."
}

$json = @{ bundle = @{ resources = $resources } } | ConvertTo-Json -Depth 3
[System.IO.File]::WriteAllText(
    (Join-Path $target "windows-runtime-$Architecture.json"),
    $json,
    [System.Text.UTF8Encoding]::new($false)
)

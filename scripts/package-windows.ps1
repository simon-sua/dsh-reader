# Builds the portable Windows x64 zip for Reader desktop.
# Usage: pwsh scripts/package-windows.ps1 -Binary target/release/dsh-reader.exe -Version 2.3.0
param(
    [Parameter(Mandatory = $true)][string]$Binary,
    [string]$Version = "2.3.0",
    [string]$OutDir = "dist"
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
if (-not [System.IO.Path]::IsPathRooted($Binary)) { $Binary = Join-Path $root $Binary }
if (-not (Test-Path -LiteralPath $Binary)) { throw "Desktop binary not found: $Binary" }
if (-not [System.IO.Path]::IsPathRooted($OutDir)) { $OutDir = Join-Path $root $OutDir }
New-Item -ItemType Directory -Force $OutDir | Out-Null

$name = "Reader-$Version-windows-x64"
$stage = Join-Path ([System.IO.Path]::GetTempPath()) ("reader-package-" + [guid]::NewGuid().ToString("N"))
$folder = Join-Path $stage $name
New-Item -ItemType Directory -Force $folder | Out-Null
Copy-Item -LiteralPath $Binary -Destination (Join-Path $folder "Reader.exe")
Copy-Item -LiteralPath (Join-Path $root "assets\icon.ico") -Destination (Join-Path $folder "Reader.ico")
foreach ($doc in @("README.md", "CHANGELOG.md", "LICENSE", "THIRD_PARTY_NOTICES.md")) {
    Copy-Item -LiteralPath (Join-Path $root $doc) -Destination (Join-Path $folder $doc)
}
$zip = Join-Path $OutDir "$name.zip"
if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip -Force }
Compress-Archive -LiteralPath $folder -DestinationPath $zip -CompressionLevel Optimal
Remove-Item -Recurse -Force $stage
$item = Get-Item -LiteralPath $zip
Write-Output ("Packaged {0} ({1} bytes)" -f $item.FullName, $item.Length)

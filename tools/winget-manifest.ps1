param(
    [string]$DistDir = (Join-Path (Split-Path $PSScriptRoot -Parent) 'dist'),
    [ValidatePattern('^\d+\.\d+\.\d+$')][string]$Version,
    [string]$OutDir
)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$pattern = '^Halo-(\d+\.\d+\.\d+)-windows-x64\.zip$'
$zips = @(Get-ChildItem -LiteralPath $DistDir -File -Filter 'Halo-*-windows-x64.zip' | Where-Object {
    $_.Name -match $pattern -and (-not $Version -or $Matches[1] -eq $Version)
})
if ($zips.Count -ne 1) { throw 'Expected one Halo release ZIP. Use -Version to select a release if the directory has several.' }
$asset = $zips[0]
$release = [regex]::Match($asset.Name, $pattern).Groups[1].Value
$url = "https://github.com/JaivalJ/Halo/releases/download/v$release/$($asset.Name)"
$hash = (Get-FileHash -LiteralPath $asset.FullName -Algorithm SHA256).Hash
if (-not $OutDir) { $OutDir = Join-Path $DistDir "winget/JaivalJ.Halo/$release" }

$templates = Join-Path $root 'packaging/winget/JaivalJ.Halo'
New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
foreach ($file in Get-ChildItem -LiteralPath $templates -File -Filter '*.yaml') {
    $yaml = Get-Content -LiteralPath $file.FullName -Raw -Encoding utf8
    $yaml = $yaml -replace '(?m)^PackageVersion: .+$', "PackageVersion: $release"
    $yaml = $yaml -replace '(?m)^  - RelativeFilePath: .+$', "  - RelativeFilePath: $($asset.BaseName)/Halo.exe"
    $yaml = $yaml -replace '(?m)^    InstallerUrl: .+$', "    InstallerUrl: $url"
    $yaml = $yaml -replace '(?m)^    InstallerSha256: .+$', "    InstallerSha256: $hash"
    Set-Content -LiteralPath (Join-Path $OutDir $file.Name) -Value $yaml.TrimEnd() -Encoding ascii
}
Get-Item -LiteralPath $OutDir

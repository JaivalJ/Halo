param([string]$OutDir = (Join-Path (Split-Path $PSScriptRoot -Parent) 'dist'))

$ErrorActionPreference = 'Stop'
$extension = Join-Path (Split-Path $PSScriptRoot -Parent) 'extension'
New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
$packageRoot = (Resolve-Path -LiteralPath $OutDir).Path
$staging = Join-Path $packageRoot ('webstore-' + [guid]::NewGuid().ToString('N'))
Copy-Item -LiteralPath $extension -Destination $staging -Recurse
try {
    $manifestPath = Join-Path $staging 'manifest.json'
    $manifest = Get-Content -LiteralPath $manifestPath -Raw -Encoding utf8 | ConvertFrom-Json
    $manifest.PSObject.Properties.Remove('key')
    # The existing icon.png is 128 x 128. Declare that size for the store listing.
    if (-not $manifest.icons.'128') {
        $manifest.icons | Add-Member -MemberType NoteProperty -Name '128' -Value 'icon.png'
    }
    $json = $manifest | ConvertTo-Json -Depth 20
    [IO.File]::WriteAllText($manifestPath, $json, [Text.UTF8Encoding]::new($false))
    $zip = Join-Path $packageRoot "Halo-extension-$($manifest.version)-webstore.zip"
    Compress-Archive -Path (Join-Path $staging '*') -DestinationPath $zip -Force
    Get-Item -LiteralPath $zip
} finally {
    $resolved = (Resolve-Path -LiteralPath $staging).Path
    if ((Split-Path -Parent $resolved) -eq $packageRoot -and (Split-Path -Leaf $resolved) -match '^webstore-[0-9a-f]{32}$') {
        Remove-Item -LiteralPath $resolved -Recurse
    }
}

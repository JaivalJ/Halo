param(
    [string]$OutDir = (Join-Path (Split-Path $PSScriptRoot -Parent) 'dist'),
    [switch]$Offline
)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'target' }
if (-not [IO.Path]::IsPathRooted($target)) { $target = Join-Path $root $target }
$build = @('build', '--locked', '--release', '--manifest-path', (Join-Path $root 'Cargo.toml'), '--target-dir', $target)
if ($Offline) { $build += '--offline' }
$previousFlags = $env:CARGO_ENCODED_RUSTFLAGS
$separator = [string][char]31
$prefixes = @($root, $env:USERPROFILE)
$flags = foreach ($prefix in $prefixes) {
    if ($prefix) {
        "--remap-path-prefix=$prefix=/_halo_build"
        "--remap-path-prefix=$($prefix.Replace('\', '/'))=/_halo_build"
    }
}
try {
    $env:CARGO_ENCODED_RUSTFLAGS = (@($previousFlags) + $flags | Where-Object { $_ }) -join $separator
    & cargo @build
    if ($LASTEXITCODE -ne 0) { throw "Halo build failed ($LASTEXITCODE)" }
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $previousFlags
}

$rustTarget = (rustc -vV | Select-String '^host: ').Line.Substring(6)
$metadataArgs = @('metadata', '--locked', '--format-version', '1', '--filter-platform', $rustTarget,
    '--manifest-path', (Join-Path $root 'Cargo.toml'))
if ($Offline) { $metadataArgs += '--offline' }
$metadata = & cargo @metadataArgs | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) { throw "Cargo could not list packaged dependencies ($LASTEXITCODE)" }

$version = (Select-String -LiteralPath (Join-Path $root 'Cargo.toml') -Pattern '^version = "([^"]+)"').Matches[0].Groups[1].Value
$name = "Halo-$version-windows-x64"
New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
$zip = Join-Path $OutDir "$name.zip"
$packageRoot = (Resolve-Path -LiteralPath $OutDir).Path
$staging = Join-Path $packageRoot ("package-" + [guid]::NewGuid().ToString('N'))
$portable = Join-Path $staging $name
New-Item -ItemType Directory -Path $portable -Force | Out-Null
try {
    Copy-Item -LiteralPath (Join-Path $target 'release/halo.exe') -Destination (Join-Path $portable 'Halo.exe')
    Copy-Item -LiteralPath (Join-Path $root 'README.md') -Destination $portable
    Copy-Item -LiteralPath (Join-Path $root 'LICENSE') -Destination $portable
    Copy-Item -LiteralPath (Join-Path $root 'extension') -Destination $portable -Recurse
    $notices = Join-Path $portable 'licenses'
    New-Item -ItemType Directory -Path $notices | Out-Null
    Copy-Item -LiteralPath (Join-Path $root 'assets/brands/LICENSE-LobeHub.txt') -Destination $notices
    foreach ($crate in $metadata.packages | Where-Object name -ne 'halo') {
        $dir = Split-Path -Parent $crate.manifest_path
        $license = Join-Path $dir 'LICENSE-MIT'
        if (Test-Path -LiteralPath $license -PathType Leaf) {
            Copy-Item -LiteralPath $license -Destination (Join-Path $notices "$($crate.name)-$($crate.version)-MIT.txt")
        } else {
            throw "MIT notice is missing for $($crate.name)"
        }
    }
    Compress-Archive -LiteralPath $portable -DestinationPath $zip -Force
} finally {
    $resolved = (Resolve-Path -LiteralPath $staging).Path
    if ((Split-Path -Parent $resolved) -eq $packageRoot -and (Split-Path -Leaf $resolved) -match '^package-[0-9a-f]{32}$') {
        Remove-Item -LiteralPath $resolved -Recurse
    }
}
$hash = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLowerInvariant()
"$hash  $name.zip" | Set-Content -LiteralPath (Join-Path $OutDir 'SHA256SUMS.txt') -Encoding ascii
Get-Item -LiteralPath $zip

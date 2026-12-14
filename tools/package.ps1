param(
    [string]$OutDir = (Join-Path (Split-Path $PSScriptRoot -Parent) 'dist'),
    [switch]$Offline,
    [switch]$BuildOnly,
    [switch]$SkipBuild,
    [string]$PrebuiltExe
)

$ErrorActionPreference = 'Stop'
if ($BuildOnly -and ($SkipBuild -or $PrebuiltExe)) { throw '-BuildOnly cannot be combined with -SkipBuild or -PrebuiltExe.' }

function Sign-Halo([string]$File) {
    $template = $env:HALO_SIGN_COMMAND
    if (-not $template) { return }
    $filePath = (Resolve-Path -LiteralPath $File).Path
    $global:LASTEXITCODE = 0
    if (-not $template.Contains('{file}')) { throw 'HALO_SIGN_COMMAND needs a {file} placeholder.' }
    $quoted = "'" + $filePath.Replace("'", "''") + "'"
    . ([scriptblock]::Create($template.Replace('{file}', $quoted)))
    if ($global:LASTEXITCODE -ne 0) { throw "Halo signing failed ($global:LASTEXITCODE)." }
}

$root = Split-Path $PSScriptRoot -Parent
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'target' }
if (-not [IO.Path]::IsPathRooted($target)) { $target = Join-Path $root $target }
$rustTarget = if ($env:CARGO_BUILD_TARGET) { $env:CARGO_BUILD_TARGET } else {
    (rustc -vV | Select-String '^host: ').Line.Substring(6)
}
$release = if ($env:CARGO_BUILD_TARGET) { Join-Path $target "$rustTarget/release" } else {
    Join-Path $target 'release'
}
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
if (-not ($SkipBuild -or $PrebuiltExe)) {
    try {
        $env:CARGO_ENCODED_RUSTFLAGS = (@($previousFlags) + $flags | Where-Object { $_ }) -join $separator
        & cargo @build
        if ($LASTEXITCODE -ne 0) { throw "Halo build failed ($LASTEXITCODE)" }
    } finally {
        $env:CARGO_ENCODED_RUSTFLAGS = $previousFlags
    }
}
if ($BuildOnly) { return }
if ($PrebuiltExe) {
    if (-not (Test-Path -LiteralPath $PrebuiltExe -PathType Leaf)) { throw "Prebuilt executable not found: $PrebuiltExe" }
    $sourceExe = (Resolve-Path -LiteralPath $PrebuiltExe).Path
} else {
    $sourceExe = Join-Path $release 'halo.exe'
}

$metadataArgs = @('metadata', '--locked', '--format-version', '1', '--filter-platform', $rustTarget,
    '--manifest-path', (Join-Path $root 'Cargo.toml'))
if ($Offline) { $metadataArgs += '--offline' }
$metadata = & cargo @metadataArgs | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) { throw "Cargo could not list packaged dependencies ($LASTEXITCODE)" }

$loader = $null
if ($rustTarget -eq 'x86_64-pc-windows-gnu') {
    $sdk = $metadata.packages | Where-Object name -eq 'webview2-com-sys'
    $pinnedLoader = Join-Path (Split-Path -Parent $sdk.manifest_path) 'x64/WebView2Loader.dll'
    $expectedHash = (Get-FileHash -LiteralPath $pinnedLoader -Algorithm SHA256).Hash
    $candidates = @(
        Join-Path (Split-Path -Parent $sourceExe) 'WebView2Loader.dll'
        $buildOutput = Join-Path $release 'build'
        if (Test-Path -LiteralPath $buildOutput -PathType Container) {
            Get-ChildItem -LiteralPath $buildOutput -Filter 'webview2-com-sys*' -Directory |
                ForEach-Object { Get-ChildItem -LiteralPath $_.FullName -Recurse -Filter 'WebView2Loader.dll' -File } |
                Where-Object { $_.FullName -match '[\\/]out[\\/]x64[\\/]WebView2Loader\.dll$' } |
                Select-Object -ExpandProperty FullName
        }
    )
    $loader = $candidates | Where-Object {
        (Test-Path -LiteralPath $_ -PathType Leaf) -and
        (Get-FileHash -LiteralPath $_ -Algorithm SHA256).Hash -eq $expectedHash
    } | Select-Object -First 1
    if (-not $loader) {
        throw 'Matching x64 WebView2Loader.dll missing. Build Halo or place the pinned SDK loader beside the prebuilt exe.'
    }
}

$version = (Select-String -LiteralPath (Join-Path $root 'Cargo.toml') -Pattern '^version = "([^"]+)"').Matches[0].Groups[1].Value
$name = "Halo-$version-windows-x64"
New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
$zip = Join-Path $OutDir "$name.zip"
$packageRoot = (Resolve-Path -LiteralPath $OutDir).Path
$staging = Join-Path $packageRoot ("package-" + [guid]::NewGuid().ToString('N'))
$portable = Join-Path $staging $name
New-Item -ItemType Directory -Path $portable -Force | Out-Null
try {
    $exe = Join-Path $portable 'Halo.exe'
    Copy-Item -LiteralPath $sourceExe -Destination $exe
    if ($loader) { Copy-Item -LiteralPath $loader -Destination $portable }
    Copy-Item -LiteralPath (Join-Path $root 'README.md') -Destination $portable
    Copy-Item -LiteralPath (Join-Path $root 'LICENSE') -Destination $portable
    Copy-Item -LiteralPath (Join-Path $root 'extension') -Destination $portable -Recurse
    $notices = Join-Path $portable 'licenses'
    New-Item -ItemType Directory -Path $notices | Out-Null
    Copy-Item -LiteralPath (Join-Path $root 'assets/brands/LICENSE-LobeHub.txt') -Destination $notices
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'notices/Microsoft.Web.WebView2.txt') -Destination $notices
    foreach ($crate in $metadata.packages | Where-Object name -ne 'halo') {
        $dir = Split-Path -Parent $crate.manifest_path
        $license = Join-Path $dir 'LICENSE-MIT'
        if (-not (Test-Path -LiteralPath $license -PathType Leaf)) {
            $license = Join-Path $dir 'license-mit'
        }
        # These published crates declare MIT but omit the root license file from their packages.
        if ($crate.name -in @('webview2-com', 'webview2-com-sys', 'webview2-com-macros')) {
            $license = Join-Path $PSScriptRoot 'notices/webview2-rs-MIT.txt'
        }
        if (Test-Path -LiteralPath $license -PathType Leaf) {
            Copy-Item -LiteralPath $license -Destination (Join-Path $notices "$($crate.name)-$($crate.version)-MIT.txt")
        } else {
            throw "MIT notice is missing for $($crate.name)"
        }
    }
    if (-not $PrebuiltExe) { Sign-Halo $exe }
    # Some Cargo registry files carry Unix epoch timestamps, earlier than ZIP supports.
    $zipEpoch = [datetime]'1980-01-01'
    Get-ChildItem -LiteralPath $portable -Recurse -File |
        Where-Object LastWriteTime -lt $zipEpoch |
        ForEach-Object { $_.LastWriteTime = $zipEpoch }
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

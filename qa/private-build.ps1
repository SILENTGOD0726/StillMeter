# Dot-source inside the packaging try/finally. Encoded arguments preserve spaces in paths.
$separator = [char]31
$flags = @()
if ($env:CARGO_ENCODED_RUSTFLAGS) {
    $flags += $env:CARGO_ENCODED_RUSTFLAGS.Split($separator)
} elseif ($env:RUSTFLAGS) {
    $flags += $env:RUSTFLAGS.Trim() -split '\s+'
}
$sysroot = rustc --print sysroot
if ($LASTEXITCODE) { throw "Cannot resolve rustc sysroot" }
$cargoRoot = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
# rustc uses the last matching prefix. Keep the more specific roots last.
foreach ($mapping in @(
    @{ root = $env:USERPROFILE; alias = '/local' }
    @{ root = (Split-Path -Parent $PSScriptRoot); alias = '/src' }
    @{ root = $cargoRoot; alias = '/cargo' }
    @{ root = $sysroot; alias = '/rust' }
)) {
    if (!$mapping.root) { continue }
    $root = [IO.Path]::GetFullPath($mapping.root)
    foreach ($prefix in @($root, $root.Replace('\','/'))) {
        $flags += "--remap-path-prefix=$prefix=$($mapping.alias)"
    }
}
$env:CARGO_ENCODED_RUSTFLAGS = $flags -join $separator

param([Parameter(Mandatory=$true)][string[]]$Files)
$ErrorActionPreference = 'Stop'
$roots = @($env:USERPROFILE, $env:CARGO_HOME, $env:RUSTUP_HOME,
    (Split-Path -Parent $PSScriptRoot)) | Where-Object {
    $_ -and [IO.Path]::IsPathRooted($_) -and $_.Length -gt 3
}
$paths = @('[A-Za-z]:[\\/]+(?:Users|Documents and Settings)[\\/]+', '/(?:home|Users)/[^/]+/')
foreach ($root in $roots) {
    $paths += [regex]::Escape($root)
    $paths += [regex]::Escape($root.Replace('\','/'))
}
$pattern = $paths -join '|'
foreach ($file in $Files) {
    $bytes = [IO.File]::ReadAllBytes((Resolve-Path -LiteralPath $file).Path)
    # UTF-16 resource strings can start on either byte boundary.
    if ([Text.Encoding]::UTF8.GetString($bytes) -match $pattern -or
        [Text.Encoding]::Unicode.GetString($bytes) -match $pattern -or
        ($bytes.Length -gt 1 -and [Text.Encoding]::Unicode.GetString($bytes,1,$bytes.Length-1) -match $pattern)) {
        throw "Private build path detected in $([IO.Path]::GetFileName($file)). Packaging stopped."
    }
}

param([string]$MakeNSIS="makensis.exe")
$ErrorActionPreference="Stop"
Push-Location $PSScriptRoot
try {
    $null=Get-Command $MakeNSIS -ErrorAction Stop
    $version=[regex]::Match((Get-Content -Raw Cargo.toml),'(?m)^version = "([0-9]+\.[0-9]+\.[0-9]+(?:-dev\.[0-9]+)?)"\r?$').Groups[1].Value
    if(!$version){throw "Cannot read package version"}
    $out=Join-Path dist $version
    $null=New-Item -Type Directory -Force $out
    $exe=Join-Path $out "StillMeter.exe"
    $setup=Join-Path $out "StillMeter-$version-Setup.exe"
    $sha=Join-Path $out "SHA256SUMS.txt"
    cargo test --locked
    if($LASTEXITCODE){throw "cargo test failed"}
    cargo build --locked --release
    if($LASTEXITCODE){throw "release build failed"}
    $target=if($env:CARGO_TARGET_DIR){$env:CARGO_TARGET_DIR}else{"target"}
    Copy-Item -LiteralPath (Join-Path $target "release\StillMeter.exe") -Destination $exe -Force
    & $MakeNSIS /INPUTCHARSET UTF8 /V2 "/DVERSION=$version" "/DOUTPUT_DIR=$out" setup.nsi
    if($LASTEXITCODE){throw "makensis failed"}
    $zip=Join-Path $out "StillMeter-$version-Windows-x64.zip"
    Compress-Archive -LiteralPath $exe,"LICENSE","QUICKSTART.txt","THIRD-PARTY-NOTICES.txt","SBOM.cdx.json" -DestinationPath $zip -Force
    $hashes=Get-FileHash -LiteralPath $exe,$setup,$zip
    $hashes | ForEach-Object {$_.Hash.ToLower()+"  "+[IO.Path]::GetFileName($_.Path)} | Set-Content -Encoding ascii $sha
    Get-Content $sha
} finally {Pop-Location}

param([string]$MakeNSIS="makensis.exe")
$ErrorActionPreference="Stop"
Push-Location $PSScriptRoot
try {
    $null=Get-Command $MakeNSIS -ErrorAction Stop
    $null=New-Item -Type Directory -Force dist
    cargo test --locked
    if($LASTEXITCODE){throw "cargo test failed"}
    cargo build --locked --release
    if($LASTEXITCODE){throw "release build failed"}
    $target=if($env:CARGO_TARGET_DIR){$env:CARGO_TARGET_DIR}else{"target"}
    Copy-Item -LiteralPath (Join-Path $target "release\StillMeter.exe") -Destination "dist\StillMeter.exe" -Force
    & $MakeNSIS /INPUTCHARSET UTF8 /V2 setup.nsi
    if($LASTEXITCODE){throw "makensis failed"}
    $zip="dist\StillMeter-1.1.0-Windows-x64.zip"
    Compress-Archive -LiteralPath "dist\StillMeter.exe","LICENSE","QUICKSTART.txt" -DestinationPath $zip -Force
    $hashes=Get-FileHash -LiteralPath "dist\StillMeter.exe","dist\StillMeter-1.1.0-Setup.exe",$zip
    $hashes | ForEach-Object {$_.Hash.ToLower()+"  "+[IO.Path]::GetFileName($_.Path)} | Set-Content -Encoding ascii "dist\SHA256SUMS.txt"
    Get-Content "dist\SHA256SUMS.txt"
} finally {Pop-Location}

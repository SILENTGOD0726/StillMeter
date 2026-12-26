param([string]$MakeNSIS="makensis.exe", [switch]$PrepareRelease,
    [string]$SigningThumbprint, [switch]$RequireSignature,
    [string]$SignTool="signtool.exe", [string]$TimestampUrl="https://timestamp.digicert.com")
$ErrorActionPreference="Stop"
if($RequireSignature -and !$SigningThumbprint){throw "A trusted code signing certificate is required for this build."}
if($SigningThumbprint) {
    if($SigningThumbprint -notmatch '^[a-fA-F0-9]{40}$' -or $TimestampUrl -notmatch '^https://'){throw "Invalid signing configuration"}
    $null=Get-Command $SignTool -ErrorAction Stop
}
function Set-StillMeterSignature([string]$File) {
    if(!$SigningThumbprint){return}
    & $SignTool sign /sha1 $SigningThumbprint /fd SHA256 /tr $TimestampUrl /td SHA256 $File
    if($LASTEXITCODE){throw "Signing failed"}
    & $SignTool verify /pa /all /tw $File
    if($LASTEXITCODE){throw "Signature verification failed"}
    $sig=Get-AuthenticodeSignature -LiteralPath $File
    if($sig.Status -ne 'Valid' -or !$sig.TimeStamperCertificate -or $sig.SignerCertificate.Thumbprint -ne $SigningThumbprint){throw "Invalid publisher or timestamp"}
}
$originalFlags=$env:CARGO_ENCODED_RUSTFLAGS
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
    . "$PSScriptRoot/qa/private-build.ps1"
    cargo test --locked
    if($LASTEXITCODE){throw "cargo test failed"}
    cargo build --locked --release
    if($LASTEXITCODE){throw "release build failed"}
    $target=if($env:CARGO_TARGET_DIR){$env:CARGO_TARGET_DIR}else{"target"}
    $built=Join-Path $target "release\StillMeter.exe"
    & "$PSScriptRoot/qa/check-build-paths.ps1" -Files $built,"LICENSE","QUICKSTART.txt","THIRD-PARTY-NOTICES.txt","SBOM.cdx.json"
    Copy-Item -LiteralPath $built -Destination $exe -Force
    Set-StillMeterSignature $exe
    & $MakeNSIS /INPUTCHARSET UTF8 /V2 "/DVERSION=$version" "/DOUTPUT_DIR=$out" setup.nsi
    if($LASTEXITCODE){throw "makensis failed"}
    Set-StillMeterSignature $setup
    $zip=Join-Path $out "StillMeter-$version-Windows-x64.zip"
    Compress-Archive -LiteralPath $exe,"LICENSE","QUICKSTART.txt","THIRD-PARTY-NOTICES.txt","SBOM.cdx.json" -DestinationPath $zip -Force
    $hashes=Get-FileHash -LiteralPath $exe,$setup,$zip
    $hashes | ForEach-Object {$_.Hash.ToLower()+"  "+[IO.Path]::GetFileName($_.Path)} | Set-Content -Encoding ascii $sha
    if($PrepareRelease) {
        if($version -notmatch '^\d+\.\d+\.\d+$'){throw "Expected a public x.y.z version"}
        $readme=Join-Path $PSScriptRoot 'README.md'
        $text=[IO.File]::ReadAllText($readme)
        $base='https://github.com/SILENTGOD0726/StillMeter/releases/download/'
        $pattern=[regex]::Escape($base)+'v[0-9.]+(?:-preview\.\d+)?/StillMeter-[0-9.]+-Setup\.exe'
        if([regex]::Matches($text,$pattern).Count -ne 1){throw "Expected a single installer link"}
        $link=$base+"v$version/"+[IO.Path]::GetFileName($setup)
        [IO.File]::WriteAllText($readme,($text -replace $pattern,$link),[Text.UTF8Encoding]::new($false))
    }
    Get-Content $sha
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS=$originalFlags
    Pop-Location
}

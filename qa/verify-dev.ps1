param([string]$Version='3.1.0')
$ErrorActionPreference='Stop'
$dist=Join-Path $PWD "dist\$Version"
$stage=Join-Path $PWD ("build\verify-"+[guid]::NewGuid().ToString('N'))
foreach($line in Get-Content "$dist\SHA256SUMS.txt"){
 $hash,$name=$line -split '  ',2
 if((Get-FileHash -LiteralPath "$dist\$name").Hash -ne $hash){throw "Hash mismatch $name"}
}
Expand-Archive -LiteralPath "$dist\StillMeter-$Version-Windows-x64.zip" -DestinationPath $stage
$exe=Join-Path $stage 'StillMeter.exe'
if((Get-FileHash $exe).Hash -ne (Get-FileHash "$dist\StillMeter.exe").Hash){throw 'Portable mismatch'}
if((Get-Item $exe).VersionInfo.ProductVersion -ne $Version){throw 'Version mismatch'}
"ZipVerified=$Version EXE=$((Get-FileHash $exe).Hash) Authenticode=$((Get-AuthenticodeSignature $exe).Status) SetupSignature=$((Get-AuthenticodeSignature "$dist\StillMeter-$Version-Setup.exe").Status)"
$blob=[Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($exe))
if($blob.Contains('NtSetSystemInformation') -or $blob.Contains('SetSystemFileCacheSize')){throw 'Unexpected privileged import'}
# Old versions validate only the first argument. Put this obsolete option second and pass no valid scope.
$p=Start-Process -WindowStyle Hidden -FilePath $exe -ArgumentList '--temporary --system-memory-cleanup=invalid --duration=2' -PassThru -Wait
if($p.ExitCode -ne 87){throw 'Legacy argument not rejected'}
"obsolete argument exit=$($p.ExitCode)"
foreach($interval in 1000,250,100){
 $p=Start-Process -WindowStyle Hidden -FilePath $exe -ArgumentList "--temporary --duration=32 --interval-ms=$interval" -PassThru
 Start-Sleep -Seconds 5
 $p.Refresh()
 if(!$p.Responding -or !$p.MainWindowHandle -or $p.HasExited){throw 'Startup failed'}
 $timer=[Diagnostics.Stopwatch]::StartNew()
 $last=0.0
 $before=$p.TotalProcessorTime.TotalSeconds
 $rows=foreach($i in 1..15){
  Start-Sleep -Milliseconds 950
  $mem=Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "IDProcess=$($p.Id)"
  $p.Refresh()
  if(!$mem -or $p.HasExited){throw "Sample lost at $i after $($timer.Elapsed.TotalSeconds)s. Exited=$($p.HasExited) code=$($p.ExitCode)"}
  $now=$timer.Elapsed.TotalSeconds
  $after=$p.TotalProcessorTime.TotalSeconds
  [pscustomobject]@{s=$now;cpu=($after-$before)/($now-$last)/[Environment]::ProcessorCount*100;privateMiB=$mem.WorkingSetPrivate/1MB;totalMiB=$mem.WorkingSet/1MB;handles=$p.HandleCount}
  $last=$now
  $before=$after
 }
 if(!$p.WaitForExit(24000) -or $p.ExitCode){throw 'Exit failed'}
 $rows|ConvertTo-Json|Set-Content "build/dev-perf-$interval.json"
 "ms=$interval count=$($rows.Count) meanCPU=$(($rows|Measure-Object cpu -Average).Average) privateMiB=$(($rows|Measure-Object privateMiB -Average).Average) exit=$($p.ExitCode)"
}

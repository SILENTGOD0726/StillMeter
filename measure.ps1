param([string]$Exe = "$PSScriptRoot\StillMeter.exe", [int]$Seconds=30)
$ErrorActionPreference='Stop'
if($Seconds -lt 10 -or $Seconds -gt 3600){ throw 'Specify 10 to 3600 seconds.' }
foreach($interval in 1000,100){
    $options=@("--duration=$($Seconds+15)")
    if($interval -ne 1000){$options+="--interval-ms=$interval"}
    $p=Start-Process -FilePath $Exe -ArgumentList $options -PassThru
    Start-Sleep -Seconds 5
    $p.Refresh()
    $start=$p.TotalProcessorTime.TotalSeconds
    $timer=[Diagnostics.Stopwatch]::StartNew()
    $samples=while($timer.Elapsed.TotalSeconds -lt $Seconds){
        $p.Refresh()
        if($p.HasExited){throw 'Test instance exited early'}
        $mem=Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "IDProcess=$($p.Id)"
        if ($null -ne $mem) {
            [pscustomobject]@{PrivateWS=$mem.WorkingSetPrivate/1MB;WorkingSet=$mem.WorkingSet/1MB;Commit=$mem.PrivateBytes/1MB}
        }
        Start-Sleep -Milliseconds 900
    }
    $p.Refresh()
    $cpu=($p.TotalProcessorTime.TotalSeconds-$start)/$timer.Elapsed.TotalSeconds/[Environment]::ProcessorCount*100
    [pscustomobject]@{
        IntervalMs=$interval; Seconds=[Math]::Round($timer.Elapsed.TotalSeconds,1)
        Samples=$samples.Count; CPUPercent=[Math]::Round($cpu,3)
        PrivateWorkingSetMiB=[Math]::Round(($samples|Measure-Object PrivateWS -Average).Average,2)
        TotalWorkingSetMiB=[Math]::Round(($samples|Measure-Object WorkingSet -Average).Average,2)
        PrivateCommitMiB=[Math]::Round(($samples|Measure-Object Commit -Average).Average,2)
    }
    if(-not $p.WaitForExit(20000) -or $p.ExitCode -ne 0){throw 'Unexpected application exit'}
}


# Start from the project root alongside live_tools. Read only MAHM v2 and compare
# exported channels against the independent .NET view of each matching poll.
param([int]$Seconds=20)
$ErrorActionPreference='Stop'
$null=New-Item -ItemType Directory -Force build/qa122
$mm=[IO.MemoryMappedFiles.MemoryMappedFile]::OpenExisting('MAHMSharedMemory',[IO.MemoryMappedFiles.MemoryMappedFileRights]::Read)
$v=$mm.CreateViewAccessor(0,0,[IO.MemoryMappedFiles.MemoryMappedFileAccess]::Read)
$frames=@{}
$end=[datetime]::UtcNow.AddSeconds($Seconds)
$buffer=New-Object byte[] 32
try{
while([datetime]::UtcNow -lt $end){
  $stamp=$v.ReadUInt32(20)
  if($v.ReadUInt32(0) -ne 0x4d41484d -or $v.ReadUInt32(4) -ne 0x20000 -or $v.ReadUInt32(12) -gt 2048 -or $v.ReadUInt32(16) -lt 1324){throw 'Expected live MAHM v2 telemetry'}
  $snapshot=@{}
  for($i=0;$i -lt $v.ReadUInt32(12);$i++){
    $off=$v.ReadUInt32(8)+$i*$v.ReadUInt32(16)
    $null=$v.ReadArray($off,$buffer,0,32)
    $name=[Text.Encoding]::ASCII.GetString($buffer).Split([char]0)[0]
    if($name -match '^CPU([0-9]+) (clock|temperature)$'){
      $suffix=if($Matches[2] -eq "clock"){"mhz"}else{"C"}
      $snapshot["cpu$($Matches[1])_$suffix"]=$v.ReadSingle($off+1300)
    }
  }
  if($stamp -eq $v.ReadUInt32(20)){$frames["$stamp"]=$snapshot}
  Start-Sleep -Milliseconds 60
}
}finally{$v.Dispose();$mm.Dispose()}
$n=0;$ticks=@{};$maxDiff=0
foreach($row in Import-Csv build/qa122/live.csv){
  $time=$row.mahm_unix_s
  if(!$time -or !$frames.ContainsKey($time)){continue}
  $ticks[$time]=1
  foreach($key in $frames[$time].Keys){
    if([string]::IsNullOrWhiteSpace($row.$key)){throw "Missing $key"}
    $delta=[Math]::Abs([double]$frames[$time][$key]-[double]$row.$key)
    $maxDiff=[Math]::Max($maxDiff,$delta)
    if([single]$row.$key -ne $frames[$time][$key]){throw "$key different $time"}
    $n++
  }
}
[pscustomobject]@{MatchingTimestamps=$ticks.Count;MatchedValues=$n;MaxDecimalRoundoff=$maxDiff;ChannelsPerFrame=@($frames.Values)[0].Count/2;Source='MSI Afterburner MAHM v2';Comparison='live StillMeter CSV versus independent .NET mapping, float32 exact'}|ConvertTo-Json|Tee-Object -FilePath build/qa122/cross-check.json
if($ticks.Count -lt 2 -or $n -lt 2){throw 'Insufficient matching frames'}

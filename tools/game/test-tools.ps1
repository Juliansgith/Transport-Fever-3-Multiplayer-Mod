# Read-only helper checks: no game or Steam process is started or controlled.
$ErrorActionPreference = 'Stop'
foreach ($file in Get-ChildItem $PSScriptRoot -Filter '*.ps1') {
  $tokens = $null; $errors = $null
  [void][System.Management.Automation.Language.Parser]::ParseFile($file.FullName, [ref]$tokens, [ref]$errors)
  if ($errors.Count) { throw "$($file.Name): $errors" }
}
# Inspect the room parameters without evaluating any setup or launching a game.
$room = Get-Command -Name "$PSScriptRoot\room.ps1"
$range = $room.Parameters['StepRate'].Attributes | Where-Object { $_ -is [System.Management.Automation.ValidateRangeAttribute] }
if ($range.MinRange -ne 1 -or $range.MaxRange -ne 240) { throw 'Rig step rate must match RoomSettings::is_valid' }
$batches = $room.Parameters['BatchLimits'].Attributes | Where-Object { $_ -is [System.Management.Automation.ValidatePatternAttribute] }
foreach ($valid in '4','5','8','16','16,4','4,5,8,16') {
  if ($valid -cnotmatch $batches.RegexPattern) { throw "Batch limit unexpectedly rejected: $valid" }
}
foreach ($invalid in '0','24','25','26','125','16,','25,26','25x',',25') {
  if ($invalid -cmatch $batches.RegexPattern) { throw "Invalid batch limit accepted: $invalid" }
}
$root = Join-Path ([IO.Path]::GetTempPath()) ('tpf3mp-probe-tests-' + [guid]::NewGuid())
$saved = @{}
foreach ($name in @('TPF3MP_GAME_WORK','TPF3MP_GAME_LOCAL','TPF3MP_GAME_EXE')) {
  $saved[$name] = [Environment]::GetEnvironmentVariable($name)
}
try {
  $env:TPF3MP_GAME_WORK = $root
  $env:TPF3MP_GAME_LOCAL = $root
  $env:TPF3MP_GAME_EXE = Join-Path $root 'unused.exe'
  foreach ($player in @('p1','p2')) { New-Item -ItemType Directory -Force "$root\fixture\$player" | Out-Null }
  # A console stand-in appends marked rows to a private fixture.
  # Use the real flattening and log reader without touching a game.
  $mock = Join-Path $root 'tools\game'
  New-Item -ItemType Directory -Force $mock, "$root\crash_dump" | Out-Null
  foreach ($file in 'env.ps1','console.ps1','company-lines.lua','company-value.lua','companies.ps1') {
    Copy-Item -LiteralPath "$PSScriptRoot\$file" -Destination $mock
  }
  $stdout = Join-Path $root 'crash_dump\stdout.txt'
  Set-Content -LiteralPath $stdout -Value '@@issue from before the command'
  Set-Content -LiteralPath "$mock\gamewin.ps1" -Value @'
param($cmd, $a, $GamePid, [switch]$Open, [switch]$ReportInput)
if ($cmd -eq 'console' -and $GamePid -eq 11 -and $a -eq 'print("@@visit")' -and !$ReportInput) {
  $sample = @('unmarked') + @(1..315 | ForEach-Object { "@@visit $_" })
  Add-Content -LiteralPath "$env:TPF3MP_GAME_LOCAL\crash_dump\stdout.txt" -Value $sample
  return
}
if ($cmd -ne 'console' -or $GamePid -ne 11 -or -not $Open -or -not $ReportInput -or
    $a -match "[\r\n]" -or $a -notmatch '@@clock.*@@operations.*@@lines.*@@time.*@@complete') { throw 'Malformed report command' }
Add-Content -LiteralPath "$env:TPF3MP_GAME_LOCAL\crash_dump\stdout.txt" -Value (Get-Content -LiteralPath "$PSScriptRoot\reply.txt")
'@
  $reply = @("@@clock 100 50 1960","@@firm 1 local 0 0 0 0 33","@@operations 1 0 0 0 0 0")
  foreach ($n in 1..33) {
    $reply += "@@line 1 $n line 1 0 0 0 0 0 0", "@@calls 1 $n passengers 4,5"
  }
  $reply += '@@lines 33','@@time 100 50 1960','@@reference 1 0 0 0','@@assets 1 0 0 33 0 0 0 0','@@complete 1'
  $reply = $reply -replace ' ', "`t"
  $reportArgs = @{GamePid=11;Open=$true;CompanyReport=$true;Wait=0}
  Set-Content -LiteralPath "$mock\reply.txt" -Value $reply
  $answer = @(& "$mock\console.ps1" @reportArgs)
  if (($answer -join '|') -ne ($reply -join '|')) { throw 'Incomplete company report' }
  foreach ($bad in 'clock','count','partial','issue','duplicate','line','calls','company','assets','journal','balance') {
    $sample = switch ($bad) {
      'clock' { $reply -replace "@@time`t100","@@time`t200" }
      'count' { $reply -replace "@@lines`t33","@@lines`t34" }
      'line' { $reply -replace "@@line`t1`t33`t","@@line`t1`t32`t" }
      'calls' { $reply -replace "@@calls`t1`t3`t","@@calls`t1`t37`t" }
      'company' { $reply -replace "@@operations`t1","@@operations`t2" }
      'assets' { $reply -replace "@@assets`t1`t0","@@assets`t1`t3" }
      'journal' { $reply -replace "@@operations`t1`t0","@@operations`t1`t7" }
      'balance' { $reply -replace "@@reference`t1`t0","@@reference`t1`t13" }
      'partial' { $reply[0..($reply.Length-2)] }
      'issue' { $reply + '@@issue missing data' }
      'duplicate' { $reply + $reply }
    }
    Set-Content -LiteralPath "$mock\reply.txt" -Value $sample
    $failed = $false
    try { & "$mock\console.ps1" @reportArgs | Out-Null } catch { $failed = $true }
    if (-not $failed) { throw "Accepted an invalid $bad report" }
  }
  'PASS complete company reports, large networks and inconsistent results'
  $query = @{GamePid=11;Lua='print("@@visit")';Wait=0}
  $tail = @(& "$mock\console.ps1" @query)
  $all = @(& "$mock\console.ps1" @query -AllRows)
  if ($tail.Count -ne 60 -or $tail[0].TrimEnd() -ne '@@visit 256' -or
      $all.Count -ne 315 -or $all[0] -ne '@@visit 1' -or $all[-1] -ne '@@visit 315') {
    throw 'The latest survey must contain every marked row and no earlier output'
  }
  'PASS full console survey and default tail'
  # With no issues the first three passenger lines are linked only
  # transitively. Neither the truck nor the broken line connects the
  # separate fourth passenger service. A parked vehicle still counts
  # towards assets, and the company's net includes facility costs.
  $network = @(
    '@@clock 30000 100 1985', '@@firm 7 Test 800 200 200 30 6',
    '@@operations 7 110 -200 -30 370 -30'
  )
  $groups = '1,2','4,5','2,4,2','10,11','5,10','1,11'
  foreach ($n in 1..6) {
    $mode = if ($n -eq 5) { 'cargo' } else { 'passengers' }
    $issues = [int]($n -eq 6)
    $net = if ($n -eq 3) { -30 } else { 40 }
    $network += "@@line 7 $n route 1 $net 60 3 12 199.5 $issues", "@@calls 7 $n $mode $($groups[$n-1])"
  }
  $network += '@@lines 6','@@time 30000 100 1985','@@reference 7 340 800 200','@@assets 7 800 200 7 140 1 200 940','@@complete 1'
  $sample = "$root\network.txt"
  $network -replace ' ', "`t" -replace 'Test', 'Test Lines' | Set-Content -LiteralPath $sample -Encoding UTF8
  $score = & "$PSScriptRoot\companies.ps1" -Report $sample -AfterYears 25
  if ($score.Company -ne 'Test Lines' -or $score.Years -ne 25 -or $score.Value -ne 940 -or
      $score.Operating -ne 110 -or $score.Vehicles -ne 7 -or $score.Assigned -ne 6 -or
      $score.Active -ne 5 -or $score.Paying -ne 4 -or $score.SharedStops -ne 2 -or
      $score.ConnectedLines -ne 3 -or $score.ConnectedStops -ne 4) {
    throw "Incorrect company results: $score"
  }
  $failed = $false
  try { & "$PSScriptRoot\companies.ps1" -Report $sample -AfterYears 26 | Out-Null } catch { $failed = $true }
  if (-not $failed) { throw 'Counted an early snapshot' }
  'PASS operating result, company value and passenger connections'
  function Sample([int]$step, [string]$lane = 'ok') {
    "[tpf3mp-probe det] step=$step time=0 v=$lane p=ok e=ok c=ok t=ok m=ok n=ok"
  }
  function Check([string]$name, [string[]]$one, [string[]]$two, [bool]$passes, [switch]$Native) {
    Set-Content "$root\fixture\p1\hook.log" $one
    Set-Content "$root\fixture\p2\hook.log" $two
    # Child process isolates probes.ps1's exit code and terminating errors.
    $probeArgs = @(
      '-NoProfile','-ExecutionPolicy','Bypass','-File',"`"$PSScriptRoot\probes.ps1`"",'-Run','fixture'
    )
    if ($Native) { $probeArgs += '-Native' }
    $process = Start-Process powershell.exe -WindowStyle Hidden -Wait -PassThru -ArgumentList $probeArgs -RedirectStandardOutput "$root\out.txt" -RedirectStandardError "$root\err.txt"
    if (($process.ExitCode -eq 0) -ne $passes) {
      throw "$name gave exit $($process.ExitCode): $(Get-Content $root\out.txt,$root\err.txt -Raw)"
    }
    "PASS $name"
  }
  $rows = @((Sample 100),(Sample 200),(Sample 300))
  Check 'matching samples' $rows $rows $true
  Check 'different lane' $rows @((Sample 100),(Sample 200 'different'),(Sample 300)) $false
  Check 'missing sample inside overlap' $rows @((Sample 100),(Sample 300)) $false
  Check 'unreadable in both games' @((Sample 100 'err')) @((Sample 100 'err')) $false
  Check 'conflicting duplicate' @((Sample 100),(Sample 100 'changed')) @((Sample 100)) $false
  Check 'identical duplicate' @((Sample 100),(Sample 100)) @((Sample 100)) $true
  Check 'no samples' @('unrelated log line') $rows $false
  Check 'no overlapping steps' @((Sample 100)) @((Sample 300)) $false
  Check 'reported partial overlap' @((Sample 100),(Sample 200)) @((Sample 200),(Sample 300)) $true
  function Window([int]$start, [int]$end, [string]$hash = '1234567890-0098765432') {
    "[123] mod: rolling world check: steps=$start-$end tile=6/132 pending=5 last_ms=1.000 signature=$hash"
  }
  $pace = "$PSScriptRoot\pace.ps1"
  $log = "$root\fixture\p1\hook.log"
  Set-Content $log @(
    '[100] the room says: Speed(Speed(400))',
    ((Window 1 50) -replace '123\]', '101]'), ((Window 51 450) -replace '123\]', '111]'),
    '[112] the room says: Speed(Speed(200))',
    ((Window 451 500) -replace '123\]', '114]'), ((Window 501 700) -replace '123\]', '124]'),
    "[125] playing the room's world from its save, from step 1",
    ((Window 1 50) -replace '123\]', '130]')
  )
  Set-Content "$root\fixture\step-rate.txt" '30'
  $rates = @(& $pace -Run fixture)
  if ($rates.Count -ne 2 -or $rates[0].EffectiveX -ne 8 -or $rates[0].SpeedPercent -ne 400 -or
      $rates[1].EffectiveX -ne 4 -or $rates[1].SimSeconds -ne 40) { throw 'Incorrect pace after speed change or load' }
  if ($rates[0].RequestedX -ne 24 -or $rates[1].RequestedX -ne 12) { throw 'Requested speed must include the local step rate' }
  Remove-Item -LiteralPath "$root\fixture\step-rate.txt"
  $progress = @(& $pace -Run fixture -Target4xMinutes 1)
  if ($null -ne $progress[0].RequestedX -or $progress.Count -ne 2 -or $progress[0].RemainingSteps -ne 800 -or $progress[0].MinutesAt4x -ne 0.333 -or
      $progress[0].EstimatedMinutesLeft -ne 0.33 -or $progress[1].RemainingSteps -ne 1000) {
    throw 'The target mixed separate speed intervals'
  }
  Add-Content $log ((Window 51 1250) -replace '123\]', '145]')
  $finished = @(& $pace -Run fixture -Target4xMinutes 1)[-1]
  if ($finished.RemainingSteps -ne 0 -or $finished.MinutesAt4x -ne 1 -or $finished.EstimatedMinutesLeft -ne 0) {
    throw 'A one-minute 4x run is exactly 1200 updates after the initial sample'
  }
  # Reading a longer log later should still time the first completed target.
  Add-Content $log ((Window 1251 1300) -replace '123\]', '147]')
  $later = @(& $pace -Run fixture -Target4xMinutes 1)
  if ($null -ne $later[0].TargetAtStep -or $later[2].TargetAtStep -ne 1250 -or
      $later[2].TargetWallSeconds -ne 15 -or $later[2].WallSeconds -ne 17) {
    throw 'The target time must survive later windows and stay within its speed interval'
  }
  # The host can still be draining queued releases after a pause.
  Add-Content $log @(
    '[148] the room says: Speed(Speed(0))',
    ((Window 1301 1350) -replace '123\]', '149]'), ((Window 1351 1400) -replace '123\]', '150]')
  )
  if (@(& $pace -Run fixture).Count -ne 3) { throw 'Queued updates after pause counted as a speed sample' }
  'PASS independent progress and completed simulation target'
  Add-Content $log ((Window 101 150) -replace '123\]', '135]')
  $failed = $false
  try { $null = & $pace -Run fixture } catch { $failed = $_ -match 'Nonconsecutive' }
  if (!$failed) { throw 'An incomplete pace interval went unreported' }
  'PASS speed change, load and incomplete pace interval'
  # Growing worlds can settle well below their original speed. The
  # latest window begins at the last check at least five minutes ago.
  Set-Content -LiteralPath $log -Value @(
    '[99] the room says: Speed(Speed(400))',
    ((Window 1 50) -replace '123\]', '100]'),
    ((Window 51 48050) -replace '123\]', '700]'),
    ((Window 48051 48150) -replace '123\]', '700]'),
    ((Window 48151 54250) -replace '123\]', '850]'),
    ((Window 54251 60150) -replace '123\]', '1000]'),
    '[1001] the room says: Speed(Speed(100))',
    ((Window 60151 60200) -replace '123\]', '1002]'),
    ((Window 60201 60400) -replace '123\]', '1012]')
  )
  $slower = @(& $pace -Run fixture -Target4xMinutes 120)
  if ($slower.Count -ne 2 -or $slower[0].RecentSeconds -ne 300 -or $slower[0].RecentX -ne 8 -or
      $slower[0].RecentMinutesLeft -ne 34.96 -or $slower[0].RemainingSteps -ne 83900 -or
      $slower[0].EffectiveX -ne 13.356 -or $slower[0].EstimatedMinutesLeft -ne 20.94 -or
      $slower[1].RecentSeconds -ne 10 -or $slower[1].RecentX -ne 4) {
    throw 'Recent pace must include stalls, use the last boundary check and reset with the HUD'
  }
  Add-Content -LiteralPath $log -Value ((Window 60401 60600) -replace '123\]', '1412]')
  $stalled = @(& $pace -Run fixture -Target4xMinutes 120)[-1]
  if ($stalled.RecentSeconds -ne 400 -or $stalled.RecentX -ne 0.1) { throw 'A long stall fell out of the pace estimate' }
  'PASS independent recent pace, save stall and speed reset'
  $a = Window 1 50
  $b = Window 51 100
  $c = Window 101 150
  $bad = Window 1 50 '1234567890-0098765431'
  $queue = 'free ids: step 50: queued=28 front=60899 hash=f519f89ec13dcf6d; updates: 1177 modification(s)'
  $road = 'road-entry: step 50: in-step appends=3863 persons=397 vehicles=3466 reordered=1194 set=0bb040a4af9e4429 sequence=84e526380fef48c6'
  $nativeA = @($queue,$road,$a)
  Check 'native timers and no-ops ignored' $nativeA @(($queue -replace '1177','1179'),$road,$a) $true -Native
  Check 'native allocator split before lane alarm' $nativeA @(($queue -replace 'f519','a519'),$road,$a) $false -Native
  Check 'native road order split before lane alarm' $nativeA @($queue,($road -replace '84e5','94e5'),$a) $false -Native
  Check 'native duplicate cannot mask a split' @($queue,($queue -replace '60899','12345'),$road,$a) $nativeA $false -Native
  Check 'native missing in both' @($queue,$a) @($queue,$a) $false -Native
  Check 'native only on request' $nativeA @($a) $true
  Check 'rolling checks ignore timings' @($a,$b) @(($a -replace '1.000','9.500'),$b) $true
  Check 'rolling signature differs' @($a,$b) @($bad,$b) $false
  Check 'rolling shared hole' @($a,$c) @($a,$c) $false
  Check 'same end but different start' @($a) @((Window 2 50)) $false
  Check 'bad signature in both' @($a,(Window 51 100 'nil')) @($a,(Window 51 100 'nil')) $false
  Check 'different duplicate window' @($a,$bad) @($a) $false
  Check 'late start' @($a,$b,$c) @($b,$c) $true
  Check 'no common window' @($a) @($b) $false
  $save = "[123] loading the room's world from received\$('a' * 64).sav to run step 1 next"
  $play = "[124] playing the room's world from its save, from step 1"
  $first = @($a,$b,$save,$play,$bad,$b)
  Check 'shared save starts a new comparison' $first $first $true
  Check 'different save at same step' $first @($a,$b,($save.Replace(('a' * 64),('b' * 64))),$play,$bad,$b) $false
  Check 'wrong restart step' $first @($a,$b,$save,($play -replace 'step 1','step 51'),$bad,$b) $false
  Check 'mismatch before common reload' $first @($bad,$b,$save,$play,$bad,$b) $false
  Check 'mismatch during replay' $first @($a,$b,$save,$play,$a,$b) $false
  Check 'incomplete replay' $first @($a,$b,$save,$play) $false
  Check 'read failed within world' @($a,'the rolling world check failed: x',$b) @($a,$b) $false
  Check 'same save cannot hide a conflict' $first @($first + @($save,$play,$a)) $false
  New-Item -ItemType Directory "$root\fixture\p3" | Out-Null
  Set-Content "$root\fixture\p3\hook.log" $c
  Check 'third player joins after a mismatch' @($a,$b,$c) @($bad,$b,$c) $false
  Check 'third player joins a matching room' @($a,$b,$c) @($a,$b,$c) $true
  Set-Content "$root\fixture\p3\hook.log" @($save,$play,$bad,$b)
  Check 'late join through shared save' $first $first $true
  Check 'earlier mismatch despite matching third game' $first @($bad,$b,$save,$play,$bad,$b) $false
} finally {
  foreach ($name in $saved.Keys) { [Environment]::SetEnvironmentVariable($name, $saved[$name]) }
  $resolved = [IO.Path]::GetFullPath($root)
  $temp = [IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\') + '\'
  if (-not $resolved.StartsWith($temp, [StringComparison]::OrdinalIgnoreCase)) { throw 'Unexpected test folder' }
  if (Test-Path -LiteralPath $resolved) { Remove-Item -LiteralPath $resolved -Recurse -Force }
}

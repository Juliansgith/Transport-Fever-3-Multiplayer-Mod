# Compare every overlapping check, including the time before a late join.
# -Participants 1,2 selects players in a larger rig. -Last n limits the
# comparison after checking for missing windows and malformed samples.
param([string]$Run, [int]$Last = 0, [ValidatePattern('^[1-8](,[1-8])*$')][string]$Participants, [switch]$Native)
. "$PSScriptRoot\env.ps1"
$logs = @(Get-ChildItem "$Work\$Run\p*\hook.log" -ErrorAction SilentlyContinue | Sort-Object FullName)
if ($Participants) {
  $names = @($Participants.Split(',') | ForEach-Object { "p$_" })
  $logs = @($logs | Where-Object { $_.Directory.Name -in $names })
  if ($logs.Count -ne $names.Count) { throw 'Missing or repeated participant' }
}
if ($logs.Count -lt 2) { throw "fewer than two hook logs in $Work\$Run" }
# A late join can make everyone play earlier turns again from a common
# native save. Entity numbers can change across that load (PROTOCOL.md).
# Compare only within the same save, including its whole replay and any
# earlier history shared by a subset. Don't collapse duplicates within it.
$histories = [ordered]@{}
$lastWorld = @{}
$starts = @{}
$markers = @('rolling world check:', 'the rolling world check failed', "loading the room's world from ", "playing the room's world from its save, from step ")
# Optional diagnostics for active traffic trials. A player's local GUI
# can consume IDs long before a vehicle moves far enough to change a lane.
if ($Native) { $markers += @('free ids: step ', 'road-entry: step ') }
foreach ($log in $logs) {
  $player = $log.Directory.Name
  $world = 'initial'
  $pending = $null
  $previous = @{}
  $details = @{}
  $replayed = 0
  $changed = 0
  foreach ($hit in (Select-String -LiteralPath $log.FullName -SimpleMatch $markers)) {
    if ($hit.Line -match "loading the room's world from .*[\\/]([a-f0-9]{64})\.sav .*to run step (\d+) next") {
      $details = @{}
      $pending = $Matches[1]
      $expected = [long]$Matches[2]
      continue
    }
    if ($hit.Line -match "playing the room's world from its save, from step (\d+)") {
      if (!$pending -or $expected -ne [long]$Matches[1]) { throw "Unverified save load for $player at line $($hit.LineNumber)" }
      if ($starts.ContainsKey($expected) -and $starts[$expected] -ne $pending) { throw "Different saves at step $expected" }
      $starts[$expected] = $pending
      $world = "$expected/$($pending.Substring(0,12))"
      $pending = $null
      $lastWorld[$player] = $world
      continue
    }
    if ($Native -and $hit.Line -match '(free ids|road-entry): step ') {
      if ($hit.Line -match 'free ids: step (\d+): (queued=\d+ front=(?:-|\d+) hash=[0-9a-f]{16});') {
        $key = "queue/$($Matches[1])"
        $value = $Matches[2]
      } elseif ($hit.Line -match 'road-entry: step (\d+): (in-step appends=\d+ persons=\d+ vehicles=\d+) reordered=\d+ (set=[0-9a-f]{16} sequence=[0-9a-f]{16})(?:\s|$)') {
        $key = "road/$($Matches[1])"
        $value = "$($Matches[2]) $($Matches[3])"
      } else {
        throw "Invalid native sample for $player on log line $($hit.LineNumber)"
      }
      if ($details.ContainsKey($key) -and $details[$key] -ne $value) {
        throw "Conflicting native samples for $player at $key"
      }
      $details[$key] = $value
      continue
    }
    if ($hit.Line -notmatch 'rolling world check: steps=(\d+)-(\d+) .*?signature=(\d{10}-\d{10})(?:[;\s]|$)') {
      throw "Invalid rolling check for $player on log line $($hit.LineNumber)"
    }
    $start = [long]$Matches[1]; $end = [long]$Matches[2]; $sig = $Matches[3]
    if ($start -lt 1 -or $end -lt $start) { throw "Invalid interval for $player at $end" }
    $lastWorld[$player] = $world
    if (!$histories.Contains($world)) { $histories[$world] = @{} }
    if (!$histories[$world].ContainsKey($player)) { $histories[$world][$player] = @{} }
    $windows = $histories[$world][$player]
    $value = "$start-$end $sig"
    if ($Native) {
      foreach ($kind in 'queue','road') {
        $key = "$kind/$end"
        if (!$details.ContainsKey($key)) { throw "Missing $kind sample for $player at $end" }
        $value += " $($details[$key])"
      }
    }
    if ($windows.ContainsKey($end) -and $windows[$end] -ne $value) {
      throw "Conflicting rolling checks for $player at $end in $world"
    }
    if (!$windows.ContainsKey($end) -and $previous.ContainsKey($end)) {
      $replayed++
      if ($previous[$end] -ne $value) { $changed++ }
    }
    $previous[$end] = $value
    $windows[$end] = $value
  }
  if ($pending) { throw "Pending save load for $player" }
  if ($replayed) { "$player replayed $replayed windows across loads, $changed changed since live play" }
}
if ($histories.Count) {
  $latest = @($lastWorld.Values | Sort-Object -Unique)
  if ($lastWorld.Count -ne $logs.Count -or $latest.Count -ne 1 -or $histories[$latest[0]].Count -ne $logs.Count) {
    throw 'Missing rolling checks or different final saves'
  }
  $differ = 0
  foreach ($world in $histories.Keys) {
    $rolling = $histories[$world]
    $players = @($rolling.Keys | Sort-Object)
    "$world"
    $bounds = @{}
    $ends = [Collections.Generic.SortedSet[long]]::new()
    foreach ($player in $players) {
      $steps = @($rolling[$player].Keys | Sort-Object)
      $prev = $null
      foreach ($step in $steps) {
        $first = [long]($rolling[$player][$step].Split('-')[0])
        if ($null -ne $prev -and $first -ne $prev + 1) { throw "Discontinuous checks for $player after $prev" }
        $prev = $step
        [void]$ends.Add($step)
      }
      $bounds[$player] = @($steps[0],$steps[-1])
      "$player from $($rolling[$player][$steps[0]].Split(' ')[0]) through $($steps[-1])"
    }
    if ($players.Count -lt 2) { continue }
    $all = 0
    $shared = foreach ($step in $ends) {
      $present = foreach ($player in $players) {
        if ($bounds[$player][0] -le $step -and $step -le $bounds[$player][1]) {
          if (!$rolling[$player].ContainsKey($step)) { throw "Missing window for $player at $step" }
          $player
        }
      }
      if (@($present).Count -lt 2) { continue }
      if ($present.Count -eq $players.Count) { $all++ }
      [pscustomobject]@{End=$step; Members=$present}
    }
    if (!$all) { throw "No rolling window sampled by every participant in $world" }
    $shared = @($shared)
    if ($Last -gt 0) { $shared = @($shared | Select-Object -Last $Last) }
    $mismatches = 0
    if ($Native) { 'Including native free-ID queues and road-entry digests' }
    foreach ($row in $shared) {
      $expected = $rolling[$row.Members[0]][$row.End]
      foreach ($player in $row.Members) {
        if ($rolling[$player][$row.End] -ne $expected) {
          $mismatches++
          "step $($row.End) differs: " + (($row.Members | ForEach-Object { "$_=$($rolling[$_][$row.End])" }) -join '  ')
          break
        }
      }
    }
    "$($shared.Count) rolling windows compared through step $($shared[-1].End), $mismatches differ; $all available to all participants in this world"
    $differ += $mismatches
  }
  if ($differ) { exit 1 }
  if (-not (Select-String -LiteralPath $logs.FullName -SimpleMatch '[tpf3mp-probe det]' -Quiet)) { exit 0 }
}
if ($Native -and !$histories.Count) { throw 'No rolling checks with native samples' }
# Earlier game builds emit a list of individual lanes.
$samples = @{}
foreach ($log in $logs) {
  $byStep = @{}
  foreach ($m in (Select-String -Path $log.FullName -Pattern "\[tpf3mp-probe det\] step=(\d+) time=\S+ (.*)$")) {
    $step = [long]$m.Matches[0].Groups[1].Value
    $row = $m.Matches[0].Groups[2].Value.Trim()
    if ($row -match '=(err|error|nil)(\s|$)') { throw "Unreadable probe lane in $($log.Directory.Name) at step $step" }
    if ($byStep.ContainsKey($step) -and $byStep[$step] -ne $row) { throw "Different duplicate probe samples in $($log.Directory.Name) at step $step" }
    $byStep[$step] = $row
  }
  $samples[$log.Directory.Name] = $byStep
}
$players = @($samples.Keys | Sort-Object)
# Within the overlap every sampled step must exist in every game.
$starts = @(); $ends = @()
foreach ($player in $players) {
  $range = @($samples[$player].Keys | Sort-Object)
  if (-not $range.Count) { throw "No samples for $player" }
  "${player}: $($range[0])..$($range[-1])"
  $starts += $range[0]; $ends += $range[-1]
}
$lo = ($starts | Measure-Object -Maximum).Maximum
$hi = ($ends | Measure-Object -Minimum).Minimum
$union = @($samples.Values | ForEach-Object { $_.Keys } | Where-Object { $_ -ge $lo -and $_ -le $hi } | Sort-Object -Unique)
foreach ($step in $union) {
  foreach ($player in $players) {
    if (-not $samples[$player].ContainsKey($step)) { throw "Missing sample for $player at step $step" }
  }
}
$common = @($samples[$players[0]].Keys | Where-Object { $s = $_; @($players | Where-Object { $samples[$_].ContainsKey($s) }).Count -eq $players.Count } | Sort-Object)
if ($Last -gt 0) { $common = @($common | Select-Object -Last $Last) }
if ($common.Count -eq 0) { "no step sampled by every player"; exit 1 }
$differ = 0
foreach ($step in $common) {
  $lines = @($players | ForEach-Object { $samples[$_][$step] })
  if (@($lines | Select-Object -Unique).Count -le 1) { continue }
  $differ++
  "step $step differs:"
  $lanes = @{}
  foreach ($p in $players) {
    foreach ($pair in ($samples[$p][$step] -split " ")) {
      $k, $v = $pair -split "=", 2
      if (-not $lanes.ContainsKey($k)) { $lanes[$k] = @{} }
      $lanes[$k][$p] = $v
    }
  }
  foreach ($k in $lanes.Keys) {
    if (@($lanes[$k].Values | Select-Object -Unique).Count -gt 1) {
      "  ${k}: " + (($players | ForEach-Object { "$_=$($lanes[$k][$_])" }) -join "  ")
    }
  }
}
"$($common.Count) steps compared ($($common[0])..$($common[-1])), $differ differ"
if ($differ -gt 0) { exit 1 }

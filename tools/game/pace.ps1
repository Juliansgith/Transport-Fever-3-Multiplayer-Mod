# Wall time between completed rolling world checks, including saves and
# stalls. An update advances 200 ms at every speed. A speed change or a
# world load starts a new sample. Use probes.ps1 separately for agreement.
#   .\tools\game\pace.ps1 -Run <run> [-Player 2] [-Target4xMinutes 120]
param(
  [Parameter(Mandatory)][ValidatePattern('^[A-Za-z0-9_-]+$')][string]$Run,
  [ValidateRange(1,8)][int]$Player = 1,
  [ValidateRange(0,525600)][int]$Target4xMinutes = 0
)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\env.ps1"

$stepRate = $null
$rateFile = Join-Path "$Work\$Run" 'step-rate.txt'
if (Test-Path -LiteralPath $rateFile) {
  $rate = (Get-Content -Raw -LiteralPath $rateFile).Trim()
  if ($rate -notmatch '^[1-9][0-9]{0,2}$' -or [int]$rate -gt 240) { throw 'Invalid rig step rate' }
  $stepRate = [int]$rate
}

function Write-PaceSample {
  # A few queued updates can finish after the pause arrives.
  if ($speed -eq 0 -or $null -eq $first -or $last.when -le $first.when) { return }
  $seconds = $last.when - $first.when
  $updates = $last.step - $first.step
  $recentSeconds = $last.when - $recent.when
  $recentUpdates = $last.step - $recent.step
  $sample = [ordered]@{
    Player = $Player
    SpeedPercent = $speed
    RequestedX = $(if ($null -ne $stepRate -and $null -ne $speed) { $stepRate * $speed / 500.0 })
    FromStep = $first.step
    ToStep = $last.step
    WallSeconds = $seconds
    SimSeconds = $updates / 5.0
    EffectiveX = [Math]::Round($updates / 5.0 / $seconds, 3)
    MinutesAt4x = [Math]::Round($updates / 1200.0, 3)
    RecentSeconds = $recentSeconds
    RecentX = [Math]::Round($recentUpdates / 5.0 / $recentSeconds, 3)
  }
  if ($Target4xMinutes -gt 0) {
    $left = [Math]::Max([long]0, [long]$Target4xMinutes * 1200 - $updates)
    if ($null -ne $target) {
      $sample.TargetAtStep = $target.step
      $sample.TargetWallSeconds = $target.when - $first.when
    }
    $sample.RemainingSteps = $left
    $sample.RecentMinutesLeft = [Math]::Round($left * ($recentSeconds / $recentUpdates) / 60.0, 2)
    $sample.EstimatedMinutesLeft = [Math]::Round($left * ($seconds / $updates) / 60.0, 2)
  }
  [pscustomobject]$sample
}
$window = [System.Collections.Generic.Queue[object]]::new()
$recent = $first = $last = $target = $speed = $null
$markers = @('the room says: Speed(', "playing the room's world from ", "loading the room's world from ",
  'rolling world check:', 'the rolling world check failed')
foreach ($hit in (Select-String -LiteralPath "$Work\$Run\p$Player\hook.log" -SimpleMatch $markers)) {
  if ($hit.Line -match 'the rolling world check failed') { throw "World check failed at line $($hit.LineNumber)" }
  if ($hit.Line -match 'rolling world check:') {
    if ($hit.Line -notmatch '^\[(\d+)\].*rolling world check: steps=(\d+)-(\d+) ') {
      throw "Unreadable check at line $($hit.LineNumber)"
    }
    $when = [long]$Matches[1]; $start = [long]$Matches[2]; $end = [long]$Matches[3]
    if ($end -lt $start -or ($null -ne $last -and ($start -ne $last.step + 1 -or $when -lt $last.when))) {
      throw "Nonconsecutive checks or clock going backwards at line $($hit.LineNumber)"
    }
    $last = @{ when = $when; step = $end }
    if ($null -eq $first) { $first = $recent = $last }
    # Keep the last complete check at least five minutes old. A
    # stall across the boundary must stay in the measured interval.
    $window.Enqueue($last)
    while ($window.Count -gt 0 -and $window.Peek().when -le ($when - 300)) {
      $recent = $window.Dequeue()
    }
    if ($Target4xMinutes -gt 0 -and $null -eq $target -and
        $end - $first.step -ge [long]$Target4xMinutes * 1200) {
      $target = $last
    }
  } else {
    Write-PaceSample
    $window.Clear()
    $recent = $first = $last = $target = $null
    if ($hit.Line -match 'the room says: Speed\(Speed\((\d+)\)\)') { $speed = [int]$Matches[1] }
  }
}
Write-PaceSample

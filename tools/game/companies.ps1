# Read a complete paused console.ps1 -CompanyReport. This needs no
# running game. Count possible transfers only at actual shared groups.
#   .\tools\game\companies.ps1 -Report .\accounts.txt -AfterYears 25
[CmdletBinding(DefaultParameterSetName='Saved')]
param(
  [Parameter(Mandatory, ParameterSetName='Saved')][string]$Report,
  [Parameter(Mandatory, ParameterSetName='Live')][string[]]$Rows,
  [ValidateRange(0,10000)][int]$AfterYears = 0
)
$ErrorActionPreference = 'Stop'
if ($PSCmdlet.ParameterSetName -eq 'Saved') { $Rows = Get-Content -LiteralPath $Report -Encoding UTF8 }

# All amounts, counts, ids and times except for the line period are
# integers. Split on tabs so company and line names may include spaces.
$widths = @{clock=3; time=3; reference=4; complete=1; lines=1; firm=7;
            assets=8; operations=6; line=10; calls=4}
$tables = @{}
foreach ($name in $widths.Keys) { $tables[$name] = @{} }
foreach ($row in $Rows) {
  $tag, $fields = $row -split "`t"
  if ($tag -eq '@@issue') { throw $row }
  if ($tag -cnotmatch '^@@([a-z]+)$' -or !$widths.ContainsKey($Matches[1])) { throw "Unknown row: $tag" }
  $name = $Matches[1]
  $fields = @($fields)
  if ($name -eq 'calls' -and $fields.Count -eq 3) { $fields += '' }
  if ($fields.Count -ne $widths[$name]) { throw "Incomplete $tag" }
  for ($i=0; $i -lt $fields.Count; $i++) {
    if (($name -eq 'firm' -and $i -eq 1) -or ($name -eq 'line' -and $i -eq 2) -or
        ($name -eq 'calls' -and $i -ge 2)) { continue }
    if ($name -eq 'line' -and $i -eq 8) {
      if ($fields[$i] -notmatch '^[0-9]+(\.[0-9]+)?(e[+-]?[0-9]+)?$') { throw 'Invalid period' }
    } else {
      if ($fields[$i] -notmatch '^-?[0-9]+$') { throw "Invalid number in $tag" }
      $fields[$i] = [long]$fields[$i]
    }
  }
  $key = if ($name -in 'calls','line') { "$($fields[0])/$($fields[1])" }
    elseif ($name -in 'firm','operations','assets') { [string]$fields[0] } else { 'total' }
  if ($tables[$name].ContainsKey($key)) { throw "Duplicate $tag $key" }
  $tables[$name][$key] = $fields
}
foreach ($name in 'clock','time','reference','lines','complete') {
  if (!$tables[$name].Count) { throw "Missing @@$name" }
}
$t, $month, $year = $tables.clock.total
if (($tables.clock.total -join '/') -ne ($tables.time.total -join '/') -or $month -le 0 -or
    $t -lt $AfterYears * 12 * $month) { throw 'Inconsistent or early game clock' }
$activeId, $totalAssets, $balance, $loan = $tables.reference.total
if (!$tables.firm.ContainsKey([string]$activeId)) { throw 'Missing active company' }
foreach ($name in 'firm','operations','assets','line','calls') {
  $entry = if ($name -in 'line','calls') { 'lines' } else { 'complete' }
  if ($tables[$name].Count -ne $tables[$entry].total[0]) { throw "Wrong number of @@$name rows" }
}

# Build results before printing any of them. A report that mixes
# players, snapshots or incomplete ledgers must fail as a whole.
$results = foreach ($key in $tables.firm.Keys) {
  $id, $company, $cash, $account, $debt, $payment, $count = $tables.firm[$key]
  $assets = $tables.assets[$key]
  $journal = $tables.operations[$key]
  if (!$assets -or !$journal -or $assets[1] -ne $cash -or $assets[2] -ne $account -or $account -ne $debt -or
      $assets[7] -ne ($cash + $assets[4] + $assets[6] - $debt) -or
      $journal[1] -ne ($journal[2] + $journal[3] + $journal[4] + $journal[5])) {
    throw "Accounts disagree for company $id"
  }
  if ($id -eq $activeId -and ($balance -ne $cash -or $loan -ne $debt -or
      $totalAssets -ne ($assets[4] + $assets[6]))) { throw 'Headquarters differs' }
  $active = $paying = $assigned = $lines = 0
  $groups = @{}
  $networks = @()
  foreach ($index in $tables.line.Keys) {
    $line = $tables.line[$index]
    if ($line[0] -ne $id) { continue }
    $lines++
    $calls = $tables.calls[$index]
    if (!$calls -or $calls[2] -cnotin 'passengers','cargo','empty' -or
        ($line[3] -eq 0) -ne ($calls[2] -eq 'empty') -or $line[3] -lt 0 -or $line[9] -lt 0) {
      throw "Inconsistent service $index"
    }
    $assigned += $line[3]
    if (!$line[3] -or $line[9]) { continue }
    $active++
    if ($line[4] -gt 0) { $paying++ }
    if ($calls[2] -ne 'passengers') { continue }
    $stops = [Collections.Generic.HashSet[long]]::new()
    if ($calls[3]) {
      foreach ($stop in ($calls[3] -split ',')) {
        if ($stop -notmatch '^-?[0-9]+$') { throw "Invalid stop on $index" }
        if ([long]$stop -ge 0) { [void]$stops.Add([long]$stop) }
      }
    }
    if ($stops.Count -lt 2) { continue }
    foreach ($stop in $stops) { $groups[[string]$stop]++ }
    # Components are disjoint. This route can join several of them.
    $size = 1
    $networks = @(foreach ($net in $networks) {
      if ($net.Stops.Overlaps($stops)) { $stops.UnionWith($net.Stops); $size += $net.Lines }
      else { $net }
    })
    $networks += @{Stops=$stops; Lines=$size}
  }
  if ($count -ne $lines -or $assigned -gt $assets[3]) { throw "Wrong fleet for company $id" }
  $best = $networks | Sort-Object -Descending -Property { $_.Lines }, { $_.Stops.Count } | Select-Object -First 1
  [pscustomobject]@{
    Id=$id; Company=$company; Year=$year; Years=($t / $month / 12)
    Value=$assets[7]; Cash=$cash; Debt=$debt; Payment=$payment; Operating=$journal[1]
    Lines=$lines; Active=$active; Paying=$paying; Vehicles=$assets[3]; Assigned=$assigned
    ConnectedLines=[int]$best.Lines; ConnectedStops=[int]$best.Stops.Count
    SharedStops=@($groups.Values | Where-Object { $_ -gt 1 }).Count
  }
}
if (($results | Measure-Object Lines -Sum).Sum -ne $tables.line.Count) { throw 'Unknown line owner' }
$results | Sort-Object Id

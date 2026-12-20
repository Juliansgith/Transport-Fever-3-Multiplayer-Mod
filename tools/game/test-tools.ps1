# Read-only helper checks: no game or Steam process is started or controlled.
$ErrorActionPreference = 'Stop'
foreach ($file in Get-ChildItem $PSScriptRoot -Filter '*.ps1') {
  $tokens = $null; $errors = $null
  [void][System.Management.Automation.Language.Parser]::ParseFile($file.FullName, [ref]$tokens, [ref]$errors)
  if ($errors.Count) { throw "$($file.Name): $errors" }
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

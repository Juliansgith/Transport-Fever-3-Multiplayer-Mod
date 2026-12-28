# Runs one line of Lua in a game's developer console and prints what the
# game wrote for it (docs/GAME_TESTING.md, "The console").
#
#   console.ps1 -GamePid <pid> -Lua 'print("@@n", #api.engine.system.lineSystem.getLines())' [-Open]
#   console.ps1 -GamePid <pid> -File query.lua [-Open] [-Wait 4]
#
#   console.ps1 -GamePid <pid> -CompanyReport [-Open]
#
# -CompanyReport reads lines and assets in the same GUI call. Keep
# the whole report, even when the network exceeds 60 rows.
# -Open first opens the console: once, when it is closed. The line runs in
# the GUI's Lua state. Every game on the PC writes to one stdout.txt, so
# print a marker ("@@" by default, -Tag to change it) and only lines with
# it, or with a Lua error, are shown. -File keeps quotes intact, which a
# -Lua argument passed through `powershell -File` does not.
# -AllRows returns all matching lines from this invocation instead
# of the last 60. A company report always checks the complete result.
param([int]$GamePid, [string]$Lua, [string]$File, [switch]$Open, [double]$Wait = 2, [string]$Tag = "@@", [switch]$CompanyReport, [switch]$AllRows)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\env.ps1"
if ($CompanyReport) {
  if ($File -or $Lua -or $Tag -ne '@@') { throw 'Use -CompanyReport on its own with -GamePid, -Open and -Wait' }
  $Lua = (Get-Content -LiteralPath "$PSScriptRoot\company-lines.lua" -Raw) + "`n" +
    (Get-Content -LiteralPath "$PSScriptRoot\company-value.lua" -Raw)
} elseif ($File) { $Lua = (Get-Content $File -Raw) }
# One line: the console runs what is typed when Enter is pressed.
$Lua = (($Lua -split "`r?`n") | ForEach-Object { $_.Trim() } | Where-Object { $_ -and -not $_.StartsWith("--") }) -join " "
if (-not $Lua) { throw "no Lua to run" }
if (-not (Test-Path $GameStdout)) { throw "no game log at $GameStdout" }
$before = (Get-Item $GameStdout).Length
& "$PSScriptRoot\gamewin.ps1" console $Lua -GamePid $GamePid -Open:$Open -ReportInput:$CompanyReport | Out-Null
Start-Sleep -Milliseconds ([int]($Wait * 1000))
# The game keeps the file open: read it shared, from where it was.
$fs = [System.IO.File]::Open($GameStdout, 'Open', 'Read', 'ReadWrite')
try {
  [void]$fs.Seek($before, 'Begin')
  $text = (New-Object System.IO.StreamReader($fs)).ReadToEnd()
} finally { $fs.Close() }
$lines = $text -split "`n" | Where-Object { $_.Trim() }
if ($Tag) { $lines = $lines | Where-Object { $_.Contains($Tag) -or $_ -match "rror|attempt to" } }
if (-not $CompanyReport) {
  if ($AllRows) { $lines | ForEach-Object { $_.TrimEnd() } }
  else { $lines | Select-Object -Last 60 }
  return
}

$report = @($lines | Where-Object { $_ -cmatch '^@@\w+\s' } | ForEach-Object { $_.TrimEnd() })
& "$PSScriptRoot\companies.ps1" -Rows $report | Out-Null
$report

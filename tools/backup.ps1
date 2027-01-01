# Copies a running server to this computer: the database and the files people sent.
#   backup.ps1 -From <ssh name> -To <folder> [-Keys <folder>] [-Keep 14] [-Daily 04:30] [-Check]
# -Keys: the settings of the server with its main key go there, apart from the rest. Without them what is encrypted in the database
# cannot be opened again.
# Nothing is left on the server. -Daily only sets up a task of Windows that does the same every day. -Check restores the newest
# copy into an empty database of the local PostgreSQL, counts, and removes it again.
# ASCII only: Windows PowerShell would read anything else as GBK. Needs PowerShell 7.4, which passes bytes on as they are.
#Requires -Version 7.4
param([Parameter(Mandatory)][string]$From, [Parameter(Mandatory)][string]$To, [string]$Keys, [int]$Keep = 14, [string]$Daily, [switch]$Check,
  [string]$Folder = '/opt/fan', [string]$Database = 'fan')
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
if ($Folder -notmatch '^/[\w./-]+$' -or $Database -notmatch '^\w+$') { throw 'a folder or a database with such a name is not taken' }
# A new folder is for this user and the administrators alone: there are private messages in it.
function New-Private([string]$path) {
  if (-not (Test-Path $path)) {
    New-Item -ItemType Directory $path | Out-Null
    icacls $path /inheritance:r /grant:r "$($env:USERNAME):(OI)(CI)F" '*S-1-5-18:(OI)(CI)F' '*S-1-5-32-544:(OI)(CI)F' | Out-Null
  }
  (Get-Item $path).FullName
}
$To = New-Private $To
if ($Keys) { $Keys = New-Private $Keys }
$ssh = @('-o', 'BatchMode=yes', '-o', 'ConnectTimeout=20', '-o', 'ServerAliveInterval=15', '-o', 'ServerAliveCountMax=4', $From)
$pg = Join-Path ($env:FAN_PG ? $env:FAN_PG : (Join-Path $PSScriptRoot '..\..\runtime\fan-pg')) 'pgsql\bin'

if ($Daily) {
  $words = "-NoProfile -WindowStyle Hidden -File `"$PSCommandPath`" -From $From -To `"$To`" -Keep $Keep -Folder $Folder -Database $Database"
  if ($Keys) { $words += " -Keys `"$Keys`"" }
  $task = @{
    TaskName = "fan backup $From"
    Action = New-ScheduledTaskAction -Execute (Get-Process -Id $PID).Path -Argument $words
    Trigger = New-ScheduledTaskTrigger -Daily -At $Daily
    # A computer that was off or away does it as soon as it can.
    Settings = New-ScheduledTaskSettingsSet -StartWhenAvailable -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -RunOnlyIfNetworkAvailable -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 20) -ExecutionTimeLimit (New-TimeSpan -Hours 1)
  }
  Register-ScheduledTask @task -Force | Out-Null
  "every day at $Daily into $To"
  exit 0
}

if ($Check) {
  $newest = Get-ChildItem $To -Directory | Where-Object Name -Match '^\d{8}-\d{6}$' | Sort-Object Name | Select-Object -Last 1
  if (-not $newest) { throw 'there is no copy yet' }
  $line = Get-Content (Join-Path $PSScriptRoot '..\.env') | Where-Object { $_ -match '^\W?FAN_DATABASE_URL=' } | Select-Object -First 1
  $base = ($line -replace '^\W?FAN_DATABASE_URL=', '').Trim().Trim('"') -replace '/[^/]*$', ''
  $try = "fan_check_$PID"
  & "$pg\psql.exe" -w -q "$base/postgres" -c "create database $try"
  try {
    & "$pg\pg_restore.exe" -w --no-owner --no-privileges --exit-on-error -d "$base/$try" (Join-Path $newest 'fan.dump')
    $counts = & "$pg\psql.exe" -w -At "$base/$try" -c "select (select count(*) from users) || ' users, ' || (select count(*) from messages) || ' messages'"
    $files = (& tar -tf (Join-Path $newest 'files.tar') | Where-Object { $_ -notmatch '/$' }).Count
    "$($newest.Name): $counts, $files files"
  }
  finally { & "$pg\psql.exe" -w -q "$base/postgres" -c "drop database if exists $try" }
  exit 0
}

$name = Get-Date -Format 'yyyyMMdd-HHmmss'
$part = Join-Path $To "$name.part"
$log = Join-Path $To 'log.txt'
New-Item -ItemType Directory $part | Out-Null
try {
  # The database first: a file that comes later is only one too many, never one missing.
  ssh @ssh "cd /tmp && sudo -u postgres pg_dump -Fc $Database" > "$part\fan.dump"
  ssh @ssh "tar -C $Folder/data -cf - files" > "$part\files.tar"
  & "$pg\pg_restore.exe" --list "$part\fan.dump" | Out-Null
  & tar -tf "$part\files.tar" | Out-Null
  Get-ChildItem $part -File | Get-FileHash -Algorithm SHA256 | ForEach-Object { "$($_.Hash.ToLower())  $(Split-Path $_.Path -Leaf)" } | Set-Content "$part\sums.txt"
  if ($Keys) {
    $new = Join-Path $Keys "$From.env.part"
    ssh @ssh "cat $Folder/.env" > $new
    if ((Get-Item $new).Length -eq 0) { throw 'the settings are empty' }
    icacls $new /inheritance:r /grant:r "$($env:USERNAME):F" | Out-Null
    $kept = Join-Path $Keys "$From.env"
    if ((Test-Path $kept) -and (Get-FileHash $kept).Hash -eq (Get-FileHash $new).Hash) { Remove-Item $new }
    else {
      # An older key may still be needed for older copies.
      if (Test-Path $kept) { Rename-Item $kept "$From.env.$name" }
      Rename-Item $new "$From.env"
    }
  }
  Rename-Item $part $name
  Get-ChildItem $To -Directory | Where-Object Name -Match '^\d{8}-\d{6}$' | Sort-Object Name -Descending | Select-Object -Skip ([Math]::Max($Keep, 1)) | Remove-Item -Recurse -Force
  $size = (Get-ChildItem (Join-Path $To $name) -File | Measure-Object Length -Sum).Sum
  "$name ok $([Math]::Round($size / 1MB)) MB" | Tee-Object -Append $log
}
catch {
  if (Test-Path $part) { Remove-Item -Recurse -Force $part }
  "$name FAILED $($_.Exception.Message)" | Tee-Object -Append $log
  exit 1
}

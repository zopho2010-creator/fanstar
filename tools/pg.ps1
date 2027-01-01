# Local development database: pg.ps1 start | stop | status. Unpacked files only, 127.0.0.1:5433, no Windows service. (ASCII only: Windows PowerShell reads this as GBK.)
param([ValidateSet('start', 'stop', 'status')][string]$Do = 'start')
$root = if ($env:FAN_PG) { $env:FAN_PG } else { Join-Path $PSScriptRoot '..\..\runtime\fan-pg' }
$ctl = Join-Path $root 'pgsql\bin\pg_ctl.exe'
$data = Join-Path $root 'data'
if ($Do -eq 'start') {
  & $ctl status -D $data | Out-Null
  if ($LASTEXITCODE -eq 0) { 'already running'; exit 0 }
  Start-Process -FilePath $ctl -ArgumentList @('start', '-w', '-D', "`"$data`"", '-l', "`"$(Join-Path $root 'log.txt')`"") -WindowStyle Hidden -Wait
}
elseif ($Do -eq 'stop') { & $ctl stop -D $data -m fast }
& $ctl status -D $data

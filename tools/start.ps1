# Starts fan on this computer: database, page and gateway. (ASCII only.)
#   tools\start.ps1            the first time it builds everything and asks for the name and password of the administrator
#   tools\start.ps1 -Build     builds again after a change of the code
#   tools\start.ps1 -Computer  in a second window: this computer joins without the installer; it shows a code to type into the page
param([switch]$Build, [switch]$Computer, [int]$Port = 8800)
$ErrorActionPreference = 'Stop'
$project = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $project
function Test-Failed([string]$What) { if ($LASTEXITCODE -ne 0) { throw "$What failed" } }

$release = Join-Path $project 'target\release'
$gateway = Join-Path $release 'fan-gateway.exe'
$fanHost = Join-Path $project 'host\dist\fan-host.exe'
$adapters = Join-Path $project 'host\adapters'

if ($Computer) {
  if ($Build -or -not (Test-Path -LiteralPath $fanHost)) { & (Join-Path $PSScriptRoot 'pack.ps1') }
  if (-not (Test-Path -LiteralPath (Join-Path $adapters 'node_modules'))) { npm ci --prefix $adapters --no-audit --no-fund; Test-Failed 'npm ci' }
  $env:FAN_ADAPTERS = $adapters
  & $fanHost pair --server "http://127.0.0.1:$Port"
  Test-Failed 'pairing'
  'This computer is connected. Close the window to disconnect it.'
  & $fanHost --server "http://127.0.0.1:$Port"
  exit $LASTEXITCODE
}

if (-not (Test-Path -LiteralPath '.env')) { throw 'Copy .env.example to .env and fill it in first.' }
$settings = @{}
foreach ($line in Get-Content -LiteralPath '.env' -Encoding UTF8) { if ($line -match '^\s*([A-Z_]+)\s*=\s*(.*?)\s*$') { $settings[$Matches[1]] = $Matches[2] } }
$url = [string]$settings['FAN_DATABASE_URL']
if ($url -notmatch '^(postgres(?:ql)?://.+)/([a-z][a-z0-9_]*)$') { throw 'FAN_DATABASE_URL in .env is not a database address.' }
$server, $name = $Matches[1], $Matches[2]

if ($server -match '@127\.0\.0\.1:5433$') {
  & (Join-Path $PSScriptRoot 'pg.ps1') start
  $root = if ($env:FAN_PG) { $env:FAN_PG } else { Join-Path $project '..\runtime\fan-pg' }
  $psql = Join-Path $root 'pgsql\bin\psql.exe'
  $there = & $psql "$server/postgres" -At -c "SELECT 1 FROM pg_database WHERE datname = '$name'"
  Test-Failed 'the database'
  if ($there -ne '1') { & $psql "$server/postgres" -q -c "CREATE DATABASE $name"; Test-Failed 'creating the database' }
}

if ($Build -or -not (Test-Path -LiteralPath $gateway)) {
  . (Join-Path $PSScriptRoot 'rust.ps1')
  cargo build --release -p fan-gateway
  Test-Failed 'cargo'
}
if ($Build -or -not (Test-Path -LiteralPath 'web\dist\index.html')) {
  if (-not (Test-Path -LiteralPath 'web\node_modules')) { npm ci --prefix web --no-audit --no-fund; Test-Failed 'npm ci' }
  npm run build --prefix web
  Test-Failed 'the page'
}
if ($Build -or -not (Test-Path -LiteralPath $fanHost)) { & (Join-Path $PSScriptRoot 'pack.ps1') }

# A new database has no users yet.
if ($psql) {
  $users = & $psql $url -At -c "SELECT to_regclass('users') IS NOT NULL"
  if ($users -eq 't') { $users = & $psql $url -At -c 'SELECT EXISTS (SELECT 1 FROM users)' }
  if ($users -ne 't') {
    $admin = Read-Host 'User name of the administrator (letters and digits)'
    $secret = Read-Host 'Password (at least 6 characters)' -AsSecureString
    $env:FAN_ADMIN_PASSWORD = [Runtime.InteropServices.Marshal]::PtrToStringBSTR([Runtime.InteropServices.Marshal]::SecureStringToBSTR($secret))
    try { & $gateway admin $admin; Test-Failed 'making the administrator' } finally { Remove-Item Env:\FAN_ADMIN_PASSWORD }
  }
}
"Open http://127.0.0.1:$Port in the browser. Ctrl+C stops the gateway; the database goes on until tools\pg.ps1 stop."
& $gateway serve --port $Port

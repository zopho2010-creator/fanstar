# Builds the programs for computers and puts what the server hands out into host\dist. (ASCII only.)
#   tools\pack.ps1             fan-host, fan-watch, the client for Windows and its installer
#   tools\pack.ps1 -NoClient   without the client
#   tools\pack.ps1 -Linux      also the program for Linux (x86_64, one static file). Its own tools are fetched into target\linux once.
#   tools\pack.ps1 -Zip       also all for Windows in one file to be published, target\fanstar-windows-x64.zip: unpacked into deploy\clients
#   tools\pack.ps1 -Server     also what makes a computer with Windows the server, into server\dist: one packed file and server.json.
#                              Both are published together, or put beside the installer. PostgreSQL comes from FAN_PG or runtime\fan-pg.
param([switch]$NoClient, [switch]$Server, [switch]$Linux, [switch]$Zip)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$project = Split-Path -Parent $PSScriptRoot
. (Join-Path $PSScriptRoot 'rust.ps1')
$manifest = Join-Path $project 'Cargo.toml'
$dist = Join-Path $project 'host\dist'
$built = Join-Path $project 'target\release'
function Test-Failed([string]$What) { if ($LASTEXITCODE -ne 0) { throw "$What failed" } }

# What is handed out does not tell in which folders it was made.
$hidden = [ordered]@{ $project = 'fanstar'; $env:CARGO_HOME = 'cargo'; $env:RUSTUP_HOME = 'rustup' }
$remap = @($hidden.Keys | ForEach-Object { "--remap-path-prefix=$_=$($hidden[$_])" })
$env:CARGO_ENCODED_RUSTFLAGS = $remap -join [char]0x1f

# Whoever gets these must not read from them whose computer they were made on.
function Test-Private([string]$Folder) {
  $latin = [Text.Encoding]::GetEncoding(28591)
  foreach ($file in Get-ChildItem -LiteralPath $Folder -File -Recurse) {
    $text = $latin.GetString([IO.File]::ReadAllBytes($file.FullName)).Replace([string][char]0, '')
    foreach ($word in @($hidden.Keys) + $env:USERPROFILE) {
      foreach ($written in $word, $word.Replace('\', '/')) {
        if ($text.IndexOf($written, [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw "$($file.Name) tells $written" }
      }
    }
  }
}

$version = [regex]::Match((Get-Content -LiteralPath $manifest -Raw), '(?m)^version = "([\d.]+)"').Groups[1].Value
$parts = @('-p', 'fan-host')
if (-not $NoClient) { $parts += @('-p', 'fan-desktop', '-p', 'fan-server') }
if ($Server) { $parts += @('-p', 'fan-gateway') }
cargo build --release --manifest-path $manifest @parts
Test-Failed 'cargo'
New-Item -ItemType Directory -Force -Path $dist | Out-Null
foreach ($name in 'fan-host.exe', 'fan-watch.exe') { Copy-Item -LiteralPath (Join-Path $built $name) -Destination $dist -Force }
foreach ($name in 'package.json', 'package-lock.json') { Copy-Item -LiteralPath (Join-Path $project "host\adapters\$name") -Destination $dist -Force }

# The program for Linux, made on Windows: rustc links it by itself, zig only reads the headers of OpenSSL, which come from Alpine as in the
# Dockerfile. Alpine keeps only its newest package: when one is gone, raise the version and the sums here.
if ($Linux) {
  $kit = Join-Path $project 'target\linux'
  $openssl = '3.5.10-r0'
  New-Item -ItemType Directory -Force -Path $kit | Out-Null
  function Get-Part([string]$Uri, [string]$Sum) {
    $file = Join-Path $kit ([IO.Path]::GetFileName($Uri))
    if (-not (Test-Path -LiteralPath $file)) { Invoke-WebRequest -UseBasicParsing -Uri $Uri -OutFile $file }
    if ((Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -ne $Sum) { Remove-Item -LiteralPath $file; throw "$Uri is not what it should be" }
    $file
  }
  if (-not (Test-Path -LiteralPath (Join-Path $kit 'ready'))) {
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor 3072
    $zip = Get-Part 'https://ziglang.org/download/0.17.1/zig-x86_64-windows-0.17.1.zip' 'B03F477A1943673E02ACA0F570E8030DFFD536CE1F45CBC4D3326EC31159562E'
    Expand-Archive -LiteralPath $zip -DestinationPath $kit -Force
    $alpine = 'https://dl-cdn.alpinelinux.org/alpine/v3.23/main/x86_64'
    $headers = Get-Part "$alpine/openssl-dev-$openssl.apk" 'AD2E54646AB989797D787F2FC768FC41D1DDDB6C54127B55BE0085FAE5D4971D'
    $static = Get-Part "$alpine/openssl-libs-static-$openssl.apk" '0058D3593C1AC1DBE3461F401EC21DB5BE3D4090E7357C852F4F56153BBDFAFC'
    & "$env:SystemRoot\System32\tar.exe" -xzf $headers -C $kit usr/include
    Test-Failed 'unpacking the headers of OpenSSL'
    & "$env:SystemRoot\System32\tar.exe" -xzf $static -C $kit usr/lib
    Test-Failed 'unpacking OpenSSL'
    # rust-lld cannot read the packed debug sections in there.
    $strip = Join-Path (rustc --print sysroot) 'lib\rustlib\x86_64-pc-windows-gnu\bin\rust-objcopy.exe'
    foreach ($name in 'libssl.a', 'libcrypto.a') { & $strip --strip-debug (Join-Path $kit "usr\lib\$name"); Test-Failed $name }
    rustup target add x86_64-unknown-linux-musl
    Test-Failed 'the Linux target'
    Set-Content -LiteralPath (Join-Path $kit 'cc.cmd') -Encoding ascii -Value '@echo off', '"%~dp0zig-x86_64-windows-0.17.1\zig.exe" cc -target x86_64-linux-musl %*'
    New-Item -ItemType File -Path (Join-Path $kit 'ready') | Out-Null
  }
  $env:CC_x86_64_unknown_linux_musl = Join-Path $kit 'cc.cmd'
  $env:CRATE_CC_NO_DEFAULTS = '1'
  $env:OPENSSL_STATIC = '1'
  $env:OPENSSL_INCLUDE_DIR = Join-Path $kit 'usr\include'
  $env:OPENSSL_LIB_DIR = Join-Path $kit 'usr\lib'
  $env:CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER = 'rust-lld'
  $env:CARGO_ENCODED_RUSTFLAGS = ($remap + '-Clink-self-contained=yes') -join [char]0x1f
  cargo build --release --locked --manifest-path $manifest --target x86_64-unknown-linux-musl -p fan-host
  Test-Failed 'cargo for Linux'
  foreach ($name in 'fan-host', 'fan-watch') { Copy-Item -LiteralPath (Join-Path $project "target\x86_64-unknown-linux-musl\release\$name") -Destination $dist -Force }
  # What follows is for Windows again.
  $env:CARGO_ENCODED_RUSTFLAGS = $remap -join [char]0x1f
  'CRATE_CC_NO_DEFAULTS', 'OPENSSL_STATIC', 'OPENSSL_INCLUDE_DIR', 'OPENSSL_LIB_DIR' | ForEach-Object { Remove-Item -LiteralPath "Env:\$_" }
}

# Whose work is inside, with the texts of their licences. Handed on together with the programs.
$licenses = Join-Path $dist 'licenses'
if (Test-Path -LiteralPath $licenses) { Remove-Item -LiteralPath $licenses -Recurse -Force }
New-Item -ItemType Directory -Force -Path $licenses | Out-Null
Copy-Item -Path (Join-Path $project 'server\licenses\*') -Destination $licenses
Copy-Item -LiteralPath (Join-Path $project 'LICENSE') -Destination (Join-Path $licenses 'fanstar.txt')
cargo run -q --release --manifest-path $manifest -p fan-protocol --example notices -- (Join-Path $licenses 'rust.txt')
Test-Failed 'the licences'

if (-not $NoClient) {
  Copy-Item -LiteralPath (Join-Path $built 'fan-server.exe') -Destination $dist -Force
  # Drawn by Microsoft's own library, which lies beside the program.
  $lock = Get-Content -LiteralPath (Join-Path $project 'Cargo.lock') -Raw
  if ($lock -notmatch 'name = "webview2-com-sys"\s+version = "([^"]+)"') { throw 'webview2-com-sys is not in Cargo.lock' }
  $loader = Get-Item -Path (Join-Path $env:CARGO_HOME "registry\src\*\webview2-com-sys-$($Matches[1])\x64\WebView2Loader.dll") | Select-Object -First 1
  if (-not $loader) { throw 'WebView2Loader.dll is not there' }
  Copy-Item -LiteralPath $loader.FullName -Destination $dist -Force

  # Icon and name are put into a copy, so that cargo does not build it again.
  $client = Join-Path $built 'dressed.exe'
  Copy-Item -LiteralPath (Join-Path $built 'fanstar.exe') -Destination $client -Force
  cargo run -q --release --manifest-path $manifest -p fan-desktop --example dress -- $client (Join-Path $project 'desktop\icon\fanstar.ico')
  Test-Failed 'the icon'
  Move-Item -LiteralPath $client -Destination (Join-Path $dist 'fanstar.exe') -Force

  Test-Private $dist

  # NSIS makes the installer: from NSIS_HOME, or fetched once, the version and the sum Tauri uses.
  $nsis = $env:NSIS_HOME
  if (-not $nsis) {
    $nsis = Join-Path $project 'target\nsis-3.11'
    if (-not (Test-Path -LiteralPath (Join-Path $nsis 'makensis.exe'))) {
      $zip = Join-Path $project 'target\nsis-3.11.zip'
      [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor 3072
      Invoke-WebRequest -UseBasicParsing -Uri 'https://github.com/tauri-apps/binary-releases/releases/download/nsis-3.11/nsis-3.11.zip' -OutFile $zip
      if ((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ne 'C7D27F780DDB6CFFB4730138CD1591E841F4B7EDB155856901CDF5F214394FA1') { throw 'NSIS is not what it should be' }
      Expand-Archive -LiteralPath $zip -DestinationPath (Join-Path $project 'target') -Force
    }
  }
  Push-Location -LiteralPath (Join-Path $project 'desktop')
  try { & (Join-Path $nsis 'makensis.exe') /V2 /INPUTCHARSET UTF8 "/DDIST=$dist" "/DVERSION=$version" 'setup.nsi'; Test-Failed 'the installer' } finally { Pop-Location }
}

if ($Zip) {
  if ($NoClient) { throw '-Zip needs the client' }
  $names = 'fanstar-setup.exe', 'fanstar.exe', 'fan-host.exe', 'fan-watch.exe', 'fan-server.exe', 'WebView2Loader.dll', 'package.json', 'package-lock.json', 'licenses'
  Compress-Archive -LiteralPath ($names | ForEach-Object { Join-Path $dist $_ }) -DestinationPath (Join-Path $project 'target\fanstar-windows-x64.zip') -Force
}

if ($Server) {
  Push-Location -LiteralPath (Join-Path $project 'web')
  try { npm run -s build; Test-Failed 'the pages' } finally { Pop-Location }
  $out = Join-Path $project 'server\dist'
  $all = Join-Path $project 'target\server-pack'
  foreach ($folder in $out, $all) { if (Test-Path -LiteralPath $folder) { Remove-Item -LiteralPath $folder -Recurse -Force } }
  New-Item -ItemType Directory -Force -Path $out, "$all\pgsql\bin", "$all\pgsql\lib", "$all\pgsql\share\extension" | Out-Null

  # Of PostgreSQL only what one server needs.
  $root = if ($env:FAN_PG) { $env:FAN_PG } else { Join-Path $project '..\runtime\fan-pg' }
  if (-not (Test-Path -LiteralPath $root)) { $root = Join-Path $project '..\..\runtime\fan-pg' }
  $pg = Join-Path $root 'pgsql'
  foreach ($name in 'postgres', 'initdb', 'pg_ctl', 'pg_dump', 'pg_restore', 'pg_isready', 'psql', 'createdb', 'dropdb') { Copy-Item -LiteralPath "$pg\bin\$name.exe" -Destination "$all\pgsql\bin" }
  Get-ChildItem -LiteralPath "$pg\bin" -Filter *.dll | Where-Object Name -NotMatch '^(wx|testplug|libecpg|libpgtypes)' | Copy-Item -Destination "$all\pgsql\bin"
  # Microsoft lets its runtime be handed on beside a program; not every computer has it.
  foreach ($name in 'vcruntime140', 'vcruntime140_1', 'msvcp140') { Copy-Item -LiteralPath "$env:SystemRoot\System32\$name.dll" -Destination "$all\pgsql\bin" }
  Get-ChildItem -LiteralPath "$pg\lib" -Filter *.dll | Where-Object Name -Match '^(dict_snowball|plpgsql|libpqwalreceiver|.*_and_.*|euc.*|utf8.*|cyrillic.*|latin.*)' | Copy-Item -Destination "$all\pgsql\lib"
  Get-ChildItem -LiteralPath "$pg\share" | Where-Object Name -NotIn 'doc', 'locale', 'extension' | Copy-Item -Destination "$all\pgsql\share" -Recurse
  Copy-Item -Path "$pg\share\extension\plpgsql*" -Destination "$all\pgsql\share\extension"

  Copy-Item -LiteralPath (Join-Path $built 'fan-gateway.exe') -Destination $all
  Copy-Item -LiteralPath (Join-Path $project 'web\dist') -Destination "$all\web" -Recurse
  Copy-Item -LiteralPath $dist -Destination "$all\clients" -Recurse
  Test-Private $all
  $file = "fan-server-$version-windows-x64.zip"
  Add-Type -AssemblyName System.IO.Compression.FileSystem
  [IO.Compression.ZipFile]::CreateFromDirectory($all, (Join-Path $out $file), 'Optimal', $false)
  $sum = (Get-FileHash -LiteralPath (Join-Path $out $file) -Algorithm SHA256).Hash.ToLower()
  $size = (Get-Item -LiteralPath (Join-Path $out $file)).Length
  [IO.File]::WriteAllText((Join-Path $out 'server.json'), (@{ version = $version; file = $file; sha256 = $sum; size = $size } | ConvertTo-Json))
  Remove-Item -LiteralPath $all -Recurse -Force
  Copy-Item -LiteralPath (Join-Path $dist 'fanstar-setup.exe') -Destination $out
  Get-ChildItem -LiteralPath $out | Select-Object Name, Length
}
Get-ChildItem -LiteralPath $dist | Select-Object Name, Length

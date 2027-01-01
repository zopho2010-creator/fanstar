# The Rust toolchain of this project, for this window only: . tools\rust.ps1   (ASCII only: Windows PowerShell reads this as GBK.)
# It lies unpacked in ..\..\runtime\rust or where FAN_RUST says; nothing is installed into Windows.
# The GNU toolchain needs dlltool, which it does not bring along: tools\dlltool is our own, built once and copied into cargo\bin.
$root = if ($env:FAN_RUST) { $env:FAN_RUST } else { Join-Path $PSScriptRoot '..\..\runtime\rust' }
$root = (Resolve-Path $root).Path
$env:RUSTUP_HOME = Join-Path $root 'rustup'
$env:CARGO_HOME = Join-Path $root 'cargo'
$env:PATH = (Join-Path $root 'cargo\bin') + ';' + $env:PATH

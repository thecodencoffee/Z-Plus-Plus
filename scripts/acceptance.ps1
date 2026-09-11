param([string]$Clang=$env:ZPP_CLANG)
$ErrorActionPreference='Stop'
if (!$Clang) { throw 'Set ZPP_CLANG to run mandatory native acceptance tests.' }
$env:ZPP_CLANG=$Clang
cargo build --workspace --locked
if ($LASTEXITCODE -ne 0) { throw 'Runtime build failed' }
cargo test --workspace --locked -- --ignored
if ($LASTEXITCODE -ne 0) { throw 'Native acceptance failed' }

param([string]$Clang=$env:HYDROGEN_CLANG)
$ErrorActionPreference='Stop'
if (!$Clang) { throw 'Set HYDROGEN_CLANG to run mandatory native acceptance tests.' }
$env:HYDROGEN_CLANG=$Clang
cargo build --workspace --locked --features hydrogen-runtime/sqlite
if ($LASTEXITCODE -ne 0) { throw 'Runtime build failed' }
cargo test --workspace --locked --features hydrogen-runtime/sqlite -- --ignored
if ($LASTEXITCODE -ne 0) { throw 'Native acceptance failed' }

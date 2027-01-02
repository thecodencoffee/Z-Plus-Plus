param([string]$Clang=$env:HYDRO_CLANG)
$ErrorActionPreference='Stop'
if (!$Clang) { throw 'Set HYDRO_CLANG to run mandatory native acceptance tests.' }
$env:HYDRO_CLANG=$Clang
cargo build --workspace --locked --features hydro-runtime/sqlite
if ($LASTEXITCODE -ne 0) { throw 'Runtime build failed' }
cargo test --workspace --locked --features hydro-runtime/sqlite -- --ignored
if ($LASTEXITCODE -ne 0) { throw 'Native acceptance failed' }

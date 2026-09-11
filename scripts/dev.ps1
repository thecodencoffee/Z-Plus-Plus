param([ValidateSet('test','build','lint','fmt','release')][string]$Action='test', [string]$MsvcRoot, [string]$SdkRoot)
$ErrorActionPreference='Stop'
if (!$MsvcRoot) {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (Test-Path $vswhere) {
        $vs = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
        if ($vs) { $MsvcRoot = (Get-ChildItem (Join-Path $vs 'VC\Tools\MSVC') -Directory | Sort-Object Name -Descending | Select-Object -First 1).FullName }
    }
}
if ($MsvcRoot) { $env:PATH=(Join-Path $MsvcRoot 'bin\Hostx64\x64')+';'+$env:PATH; $env:LIB=(Join-Path $MsvcRoot 'lib\x64')+';'+$env:LIB }
if ($SdkRoot) {
    $version=(Get-ChildItem (Join-Path $SdkRoot 'Lib') -Directory | Sort-Object Name -Descending | Select-Object -First 1).FullName
    $env:LIB=(Join-Path $version 'ucrt\x64')+';'+(Join-Path $version 'um\x64')+';'+$env:LIB
}
switch ($Action) {
    test { cargo test --locked }
    build { cargo build --locked }
    lint { cargo clippy --locked --all-targets -- -D warnings }
    fmt { cargo fmt }
    release { cargo build --locked --release }
}
if ($LASTEXITCODE -ne 0) { throw "cargo $Action failed with exit $LASTEXITCODE" }

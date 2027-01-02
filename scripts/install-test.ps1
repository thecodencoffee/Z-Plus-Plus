param([string]$Package=(Join-Path (Split-Path $PSScriptRoot -Parent) 'dist\hydro'))
$ErrorActionPreference='Stop'
$testPath=Join-Path ([IO.Path]::GetTempPath()) ('hydro-install-'+[guid]::NewGuid().ToString('N'))
$priorPath=[Environment]::GetEnvironmentVariable('Path','User')
$priorDefault=if (Test-Path 'HKCU:\Software\Classes\.hydro') {(Get-Item 'HKCU:\Software\Classes\.hydro').GetValue('')} else {$null}
try {
    # Test package ownership in isolation; do not overwrite the user's active registration.
    & (Join-Path $Package 'install.ps1') -InstallPath $testPath
    $output=& (Join-Path $testPath 'hydro.exe') (Join-Path $testPath 'main.hydro')
    if ($LASTEXITCODE -ne 0 -or $output -ne '153') {throw 'Installed compiler failed'}
    [IO.File]::WriteAllText((Join-Path $testPath 'user-project.hydro'),'# Preserve this user file')
    [IO.File]::WriteAllText((Join-Path $testPath 'main.hydro'),'Print "user edited".')
    # Simulate a previous build with a distinct hash while keeping a valid PE image.
    $serverImage=Join-Path $testPath 'hydro-lsp.exe'
    $stream=[IO.File]::OpenWrite($serverImage)
    try {$stream.Position=$stream.Length;$stream.WriteByte(0)} finally {$stream.Dispose()}
    $oldManifest=Get-Content (Join-Path $testPath 'checksums.json') -Raw | ConvertFrom-Json
    foreach ($entry in $oldManifest) {if ($entry.path -eq 'hydro-lsp.exe') {$entry.sha256=(Get-FileHash $serverImage -Algorithm SHA256).Hash}}
    $oldManifest | ConvertTo-Json | Set-Content (Join-Path $testPath 'checksums.json') -Encoding UTF8
    $start=New-Object System.Diagnostics.ProcessStartInfo
    $start.FileName=$serverImage;$start.UseShellExecute=$false;$start.CreateNoWindow=$true;$start.RedirectStandardInput=$true
    $server=New-Object System.Diagnostics.Process
    $server.StartInfo=$start
    if (!$server.Start()) {throw 'Cannot start upgrade-lock test server'}
    & (Join-Path $Package 'upgrade.ps1') -InstallPath $testPath
    if ($server.HasExited) {throw 'Upgrade interrupted the running server'}
    if ((Get-FileHash $serverImage).Hash -ne (Get-FileHash (Join-Path $Package 'hydro-lsp.exe')).Hash) {throw 'Running executable replacement failed'}
    if ((Get-Content (Join-Path $testPath 'main.hydro') -Raw) -ne 'Print "user edited".') {throw 'Upgrade changed edited source'}
} finally {
    if ($server) {$server.StandardInput.Close();if (!$server.WaitForExit(5000)) {$server.Kill()};$server.Dispose()}
    if (Test-Path (Join-Path $testPath 'install-state.json')) { & (Join-Path $testPath 'uninstall.ps1') }
}
if ([Environment]::GetEnvironmentVariable('Path','User') -ne $priorPath) {throw 'PATH was not restored'}
$afterDefault=if (Test-Path 'HKCU:\Software\Classes\.hydro') {(Get-Item 'HKCU:\Software\Classes\.hydro').GetValue('')} else {$null}
if ($afterDefault -ne $priorDefault) {throw 'Previous association was not restored'}
if (!(Test-Path (Join-Path $testPath 'user-project.hydro')) -or !(Test-Path (Join-Path $testPath 'main.hydro'))) {throw 'Uninstaller deleted a .hydro source file'}
if (Test-Path (Join-Path $testPath 'hydro.exe')) {throw 'Uninstaller left managed compiler'}
Write-Output "Installer acceptance passed; source-preservation evidence: $testPath"

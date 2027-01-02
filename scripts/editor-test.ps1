param([string]$Code=(Join-Path $env:LOCALAPPDATA 'Programs\Microsoft VS Code\Code.exe'),[string]$Compiler=(Join-Path (Split-Path $PSScriptRoot -Parent) 'target\release\hydrogen.exe'),[string]$Lsp=(Join-Path (Split-Path $PSScriptRoot -Parent) 'target\release\hydrogen-lsp.exe'))
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
$testDir=Join-Path ([IO.Path]::GetTempPath()) ('hydrogen-editor-'+[guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $testDir | Out-Null
$env:HYDROGEN_EDITOR_TEST_DIR=$testDir
$env:HYDROGEN_EDITOR_LSP=$Lsp
$env:HYDROGEN_EDITOR_COMPILER=$Compiler
$arguments=@('--new-window','--disable-gpu','--skip-welcome','--skip-release-notes','--disable-workspace-trust',('--user-data-dir="'+(Join-Path $testDir 'profile')+'"'),('--extensions-dir="'+(Join-Path $testDir 'extensions')+'"'),('--extensionDevelopmentPath="'+(Join-Path $root 'editor\vscode')+'"'),('--extensionTestsPath="'+(Join-Path $root 'editor\vscode\test')+'"'),('"'+$testDir+'"'))
$savedElectron=$env:ELECTRON_RUN_AS_NODE
Remove-Item Env:ELECTRON_RUN_AS_NODE -ErrorAction SilentlyContinue
try { $process=Start-Process -FilePath $Code -ArgumentList $arguments -WindowStyle Hidden -PassThru } finally { $env:ELECTRON_RUN_AS_NODE=$savedElectron }
if (!$process.WaitForExit(90000)) { $process.Kill(); throw 'Editor-host test timed out' }
if ($process.ExitCode -ne 0 -or !(Test-Path (Join-Path $testDir 'result.json'))) { throw "Editor-host test failed; logs under $testDir" }
Get-Content (Join-Path $testDir 'result.json')
Write-Output "Editor verification artifacts: $testDir"

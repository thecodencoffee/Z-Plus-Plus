param([string]$Clang=$env:HYDROGEN_CLANG,[string]$Output=(Join-Path (Split-Path $PSScriptRoot -Parent) 'dist\hydrogen'))
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
foreach ($path in @($Clang,(Join-Path $root 'target\release\hydrogen.exe'),(Join-Path $root 'target\release\hydrogen-lsp.exe'),(Join-Path $root 'target\release\hydrogen_runtime.dll'),(Join-Path $root 'target\release\hydrogen_runtime.dll.lib'))) {
    if (!$path -or !(Test-Path -LiteralPath $path -PathType Leaf)) { throw "Missing required release input: $path" }
}
if (Test-Path -LiteralPath $Output) { throw 'Output directory already exists; choose a fresh -Output directory.' }
$llvm=Split-Path $Clang -Parent
if (!(Test-Path (Join-Path $llvm 'lld-link.exe'))) { throw 'LLVM directory must include lld-link.exe' }
New-Item -ItemType Directory -Path $Output | Out-Null
Copy-Item (Join-Path $root 'target\release\hydrogen.exe') (Join-Path $Output 'hydrogen.exe')
Copy-Item (Join-Path $root 'target\release\hydrogen-lsp.exe') $Output
New-Item -ItemType Directory (Join-Path $Output 'toolchain') | Out-Null
Copy-Item -LiteralPath $Clang -Destination (Join-Path $Output 'toolchain\clang.exe')
Copy-Item (Join-Path $llvm 'lld-link.exe') (Join-Path $Output 'toolchain')
# The pinned official LLVM 20.1.8 clang/LLD binaries depend only on Windows system DLLs.
# Do not bundle unrelated libclang/LLDB/OpenMP libraries.
Get-ChildItem $llvm -Filter 'LICENSE*' | Copy-Item -Destination (Join-Path $Output 'toolchain')
Copy-Item (Join-Path $root 'target\release\hydrogen_runtime.dll') $Output
Copy-Item (Join-Path $root 'target\release\hydrogen_runtime.dll.lib') $Output
Copy-Item (Join-Path $root 'branding\red-h.ico') $Output
Copy-Item (Join-Path $root 'main.z') $Output
Copy-Item (Join-Path $root 'examples') $Output -Recurse
Copy-Item (Join-Path $root 'docs') $Output -Recurse
Copy-Item (Join-Path $root 'spec') $Output -Recurse
Copy-Item (Join-Path $root 'installer\windows\install.ps1') $Output
Copy-Item (Join-Path $root 'installer\windows\uninstall.ps1') $Output
Copy-Item (Join-Path $root 'installer\windows\upgrade.ps1') $Output
Copy-Item (Join-Path $root 'LICENSE') $Output
$metadata = cargo metadata --locked --offline --filter-platform x86_64-pc-windows-msvc --format-version 1 | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) {throw 'Cannot collect dependency license metadata'}
$licenses=Join-Path $Output 'third-party-licenses'
New-Item -ItemType Directory -Path $licenses | Out-Null
foreach ($dependency in $metadata.packages | Where-Object {$_.source}) {
    $destination=Join-Path $licenses ($dependency.name+'-'+$dependency.version)
    New-Item -ItemType Directory -Path $destination | Out-Null
    Get-ChildItem -LiteralPath (Split-Path $dependency.manifest_path -Parent) -File | Where-Object {$_.Name -match '^(LICENSE|LICENCE|COPYING|NOTICE)'} | Copy-Item -Destination $destination
}
$metadata.packages | Select-Object name,version,license | ConvertTo-Json | Set-Content (Join-Path $licenses 'packages.json') -Encoding UTF8
$rustRoot=rustc --print sysroot
$rustNotices=Join-Path $rustRoot 'share\doc\rust'
if (Test-Path -LiteralPath $rustNotices) {
    New-Item -ItemType Directory -Path (Join-Path $licenses 'rust') | Out-Null
    Get-ChildItem -LiteralPath $rustNotices -File | Where-Object {$_.Name -match '^(LICENSE|COPYRIGHT)'} | Copy-Item -Destination (Join-Path $licenses 'rust')
    if (Test-Path (Join-Path $rustNotices 'licenses')) {Copy-Item (Join-Path $rustNotices 'licenses') (Join-Path $licenses 'rust') -Recurse}
}
$manifest=Get-ChildItem -LiteralPath $Output -Recurse -File | ForEach-Object {
    [pscustomobject]@{path=$_.FullName.Substring($Output.Length+1);sha256=(Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash}
}
$manifest | ConvertTo-Json | Set-Content (Join-Path $Output 'checksums.json') -Encoding UTF8
Write-Output "Packaged Hydrogen at $Output"

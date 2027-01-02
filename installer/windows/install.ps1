param([string]$InstallPath=(Join-Path $env:LOCALAPPDATA 'Programs\Hydrogen'),[switch]$AddToPath,[switch]$RegisterFiles,[switch]$MakeDefault)
$ErrorActionPreference='Stop'
$InstallPath=[IO.Path]::GetFullPath($InstallPath).TrimEnd('\')
if (Test-Path -LiteralPath $InstallPath) { throw 'Install destination already exists. Uninstall the prior managed installation or choose an empty path.' }
$manifest=Get-Content (Join-Path $PSScriptRoot 'checksums.json') -Raw | ConvertFrom-Json
foreach ($entry in $manifest) {
    $source=[IO.Path]::GetFullPath((Join-Path $PSScriptRoot $entry.path))
    if (!$source.StartsWith($PSScriptRoot.TrimEnd('\')+'\',[StringComparison]::OrdinalIgnoreCase)) {throw 'Invalid manifest path'}
    if ((Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash -ne $entry.sha256) {throw "Checksum mismatch: $($entry.path)"}
}
$classes='HKCU:\Software\Classes'
$progid='Hydrogen.Source.Alpha'
if ($RegisterFiles -and (Test-Path "$classes\$progid")) { throw 'Hydrogen file registration already exists; refusing to overwrite it.' }
New-Item -ItemType Directory -Path $InstallPath | Out-Null
foreach ($entry in $manifest) {
    $target=Join-Path $InstallPath $entry.path
    New-Item -ItemType Directory -Force -Path (Split-Path $target -Parent) | Out-Null
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot $entry.path) -Destination $target
}
Copy-Item (Join-Path $PSScriptRoot 'checksums.json') $InstallPath
$state=[ordered]@{installPath=$InstallPath;addedPath=$false;registered=$false;setDefault=$false;hadExtension=$false;previousDefault=$null;progid=$progid}
if ($AddToPath) {
    $prior=[Environment]::GetEnvironmentVariable('Path','User')
    if (($prior -split ';') -notcontains $InstallPath) {
        [Environment]::SetEnvironmentVariable('Path',(([string]$prior).TrimEnd(';')+';'+$InstallPath).TrimStart(';'),'User')
        $state.addedPath=$true
    }
}
if ($RegisterFiles) {
    $state.hadExtension=Test-Path "$classes\.hydro"
    New-Item "$classes\$progid\DefaultIcon" -Force | Out-Null
    Set-Item "$classes\$progid" -Value 'Hydrogen Source File'
    Set-Item "$classes\$progid\DefaultIcon" -Value ('"'+(Join-Path $InstallPath 'red-h.ico')+'",0')
    New-Item "$classes\$progid\shell\open\command" -Force | Out-Null
    Set-Item "$classes\$progid\shell\open\command" -Value ('"'+(Join-Path $env:WINDIR 'System32\notepad.exe')+'" "%1"')
    New-Item "$classes\.hydro\OpenWithProgids" -Force | Out-Null
    New-ItemProperty "$classes\.hydro\OpenWithProgids" -Name $progid -Value '' -PropertyType String -Force | Out-Null
    $current=(Get-Item "$classes\.hydro").GetValue('')
    $state.previousDefault=$current
    $machineDefault=if (Test-Path 'Registry::HKEY_LOCAL_MACHINE\Software\Classes\.hydro') {(Get-Item 'Registry::HKEY_LOCAL_MACHINE\Software\Classes\.hydro').GetValue('')} else {$null}
    if ($MakeDefault -or (!$current -and !$machineDefault)) { Set-Item "$classes\.hydro" -Value $progid; $state.setDefault=$true }
    $state.registered=$true
}
$state | ConvertTo-Json | Set-Content (Join-Path $InstallPath 'install-state.json') -Encoding UTF8
Write-Output "Installed Hydrogen at $InstallPath. Open a new terminal for PATH changes."

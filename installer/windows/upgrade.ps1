param([string]$InstallPath=(Join-Path $env:LOCALAPPDATA 'Programs\Hydrogen'))
$ErrorActionPreference='Stop'
$InstallPath=[IO.Path]::GetFullPath($InstallPath).TrimEnd('\')
$statePath=Join-Path $InstallPath 'install-state.json'
$state=Get-Content -LiteralPath $statePath -Raw | ConvertFrom-Json
if ([IO.Path]::GetFullPath($state.installPath).TrimEnd('\') -ne $InstallPath) {throw 'Installation ownership mismatch'}
$old=Get-Content (Join-Path $InstallPath 'checksums.json') -Raw | ConvertFrom-Json
$manifest=Get-Content (Join-Path $PSScriptRoot 'checksums.json') -Raw | ConvertFrom-Json
$known=@{}; foreach ($entry in $old) {$known[$entry.path]=$entry.sha256}
$changes=@()
foreach ($entry in $manifest) {
    $source=[IO.Path]::GetFullPath((Join-Path $PSScriptRoot $entry.path))
    $target=[IO.Path]::GetFullPath((Join-Path $InstallPath $entry.path))
    if (!$source.StartsWith($PSScriptRoot.TrimEnd('\')+'\',[StringComparison]::OrdinalIgnoreCase) -or !$target.StartsWith($InstallPath+'\',[StringComparison]::OrdinalIgnoreCase)) {throw 'Invalid manifest path'}
    if ((Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash -ne $entry.sha256) {throw "Package checksum mismatch: $($entry.path)"}
    $exists=Test-Path -LiteralPath $target
    if ($exists) {
        $hash=(Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash
        if ($hash -eq $entry.sha256) {continue}
        if (!$known.ContainsKey($entry.path) -or $hash -ne $known[$entry.path]) {
            if ([IO.Path]::GetExtension($target) -eq '.hydro') {Write-Output "Preserving edited source: $($entry.path)";continue}
            throw "Existing file has local changes: $($entry.path). No files have been replaced."
        }
    }
    $changes+= [pscustomobject]@{path=$entry.path;source=$source;target=$target;existed=$exists;sha256=$entry.sha256;moved=$false;live=$null;created=$false}
}
$backup=Join-Path $InstallPath ('.upgrade-backups\'+[guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $backup -Force | Out-Null
Copy-Item (Join-Path $InstallPath 'checksums.json') $backup
Copy-Item $statePath $backup
# Back up every replacement before mutating installed files. Backups remain reviewable.
foreach ($change in $changes) {
    if ($change.existed) {
        $saved=Join-Path $backup $change.path
        New-Item -ItemType Directory -Path (Split-Path $saved -Parent) -Force | Out-Null
        Copy-Item -LiteralPath $change.target -Destination $saved
    }
}
$applied=@()
try {
    foreach ($change in $changes) {
        New-Item -ItemType Directory -Path (Split-Path $change.target -Parent) -Force | Out-Null
        $applied+=$change
        if ($change.existed) {
            # Windows permits renaming a loaded image; copying over it is forbidden.
            $change.live=Join-Path $backup ('.loaded-images\'+$change.path)
            New-Item -ItemType Directory -Path (Split-Path $change.live -Parent) -Force | Out-Null
            Move-Item -LiteralPath $change.target -Destination $change.live
            $change.moved=$true
        }
        $change.created=$true
        Copy-Item -LiteralPath $change.source -Destination $change.target -Force
        if ((Get-FileHash -LiteralPath $change.target -Algorithm SHA256).Hash -ne $change.sha256) {throw "Installed checksum mismatch: $($change.path)"}
    }
    Copy-Item (Join-Path $PSScriptRoot 'checksums.json') $InstallPath -Force
} catch {
    $originalError=$_
    $restoreErrors=@()
    foreach ($change in $applied) {
        try {
            if ($change.created -and (Test-Path -LiteralPath $change.target)) {
                $failed=Join-Path $backup ('.failed-update\'+$change.path)
                New-Item -ItemType Directory -Path (Split-Path $failed -Parent) -Force | Out-Null
                Move-Item -LiteralPath $change.target -Destination $failed
            }
            if ($change.moved) {Move-Item -LiteralPath $change.live -Destination $change.target}
        } catch {$restoreErrors+=$_.Exception.Message}
    }
    Copy-Item (Join-Path $backup 'checksums.json') $InstallPath -Force
    if ($restoreErrors.Count) {throw ($originalError.Exception.Message+'; rollback errors: '+($restoreErrors -join '; '))}
    throw $originalError
}
Write-Output "Upgraded Hydrogen at $InstallPath. Prior files retained at $backup. Reload VS Code to load the updated language server."

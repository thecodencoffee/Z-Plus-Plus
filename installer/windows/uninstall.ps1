$ErrorActionPreference='Stop'
$state=Get-Content (Join-Path $PSScriptRoot 'install-state.json') -Raw | ConvertFrom-Json
$target=[IO.Path]::GetFullPath($state.installPath).TrimEnd('\')
if ($target -ne [IO.Path]::GetFullPath($PSScriptRoot).TrimEnd('\')) { throw 'Installation ownership check failed.' }
$manifest=Get-Content (Join-Path $target 'checksums.json') -Raw | ConvertFrom-Json
# Validate every resolved target before removing any files. Never recursively delete the install directory.
foreach ($entry in $manifest) {
    $file=[IO.Path]::GetFullPath((Join-Path $target $entry.path))
    if (!$file.StartsWith($target+'\',[StringComparison]::OrdinalIgnoreCase)) {throw 'Invalid manifest path'}
}
if ($state.addedPath) {
    $prior=[Environment]::GetEnvironmentVariable('Path','User')
    [Environment]::SetEnvironmentVariable('Path',(($prior -split ';' | Where-Object { $_ -ne $target }) -join ';'),'User')
}
if ($state.registered) {
    $classes='HKCU:\Software\Classes';$progid=$state.progid
    if ($progid -ne 'Hydrogen.Source.Alpha') {throw 'Unexpected registry ownership'}
    $icon="$classes\$progid\DefaultIcon"
    if ((Test-Path $icon) -and (Get-Item $icon).GetValue('').Contains($target)) {
        Remove-Item "$classes\$progid" -Recurse
        if (Test-Path "$classes\.hydro\OpenWithProgids") {Remove-ItemProperty "$classes\.hydro\OpenWithProgids" -Name $progid -ErrorAction SilentlyContinue}
    }
    if ($state.setDefault -and (Test-Path "$classes\.hydro") -and (Get-Item "$classes\.hydro").GetValue('') -eq $progid) {
        if ($null -eq $state.previousDefault) {
            $key=[Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Software\Classes\.hydro',$true)
            try { $key.DeleteValue('',$false) } finally { $key.Dispose() }
        } else { Set-Item "$classes\.hydro" -Value $state.previousDefault }
    }
}
foreach ($entry in $manifest) {
    $file=Join-Path $target $entry.path
    if ([IO.Path]::GetExtension($file) -eq '.hydro') { continue }
    if ((Test-Path -LiteralPath $file -PathType Leaf) -and (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -eq $entry.sha256) { Remove-Item -LiteralPath $file }
}
Remove-Item -LiteralPath (Join-Path $target 'checksums.json'),(Join-Path $target 'install-state.json')
Write-Output 'Removed managed Hydrogen files and registrations. Modified files and user projects were retained; empty directories may remain.'

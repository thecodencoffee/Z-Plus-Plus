param([string]$Output=(Join-Path (Split-Path $PSScriptRoot -Parent) 'dist\Hydrogen-0.2-source-review.zip'))
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
if (Test-Path -LiteralPath $Output) {throw 'Choose a fresh archive output path'}
$paths=@('.cargo','.github','compiler','runtime','cli','lsp','tests','scripts','spec','docs','examples','editor/vscode','branding','installer','benchmarks','Cargo.toml','Cargo.lock','main.hydro','README.md','AGENTS.md','LICENSE','.gitignore')
Push-Location $root
try {
    $files=rg --files --hidden -g '!node_modules' -g '!*.vsix' -g '!*.exe' -g '!*.pdb' -g '!*.dll' -g '!*.lib' @paths
    if ($LASTEXITCODE -ne 0) {throw 'Source enumeration failed'}
    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive=[IO.Compression.ZipFile]::Open($Output,[IO.Compression.ZipArchiveMode]::Create)
    try {
        foreach ($relative in $files) {
            $source=[IO.Path]::GetFullPath((Join-Path $root $relative))
            if (!$source.StartsWith($root.TrimEnd('\')+'\',[StringComparison]::OrdinalIgnoreCase)) {throw 'Source path escaped workspace'}
            [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive,$source,$relative.Replace('\','/')) | Out-Null
        }
    } finally {$archive.Dispose()}
    Write-Output "Source review archive: $Output ($($files.Count) files)"
} finally {Pop-Location}

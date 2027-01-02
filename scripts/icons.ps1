$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Drawing
$root=Split-Path $PSScriptRoot -Parent
$svg=Join-Path $root 'branding\red-h.svg'
[xml]$master=Get-Content -LiteralPath $svg
# Rasterize the canonical polygon path, not a platform font or Unicode character.
$values=[regex]::Matches($master.svg.path.d,'\d+') | ForEach-Object { [float]$_.Value }
$points=for ($i=0; $i -lt $values.Length; $i+=2) {
    [Drawing.PointF]::new($values[$i],$values[$i+1])
}
$bitmap=[Drawing.Bitmap]::new(256,256)
$g=[Drawing.Graphics]::FromImage($bitmap)
$g.SmoothingMode=[Drawing.Drawing2D.SmoothingMode]::AntiAlias
$brush=[Drawing.SolidBrush]::new([Drawing.ColorTranslator]::FromHtml($master.svg.path.fill))
$g.FillPolygon($brush,[Drawing.PointF[]]$points)
$png=Join-Path $root 'branding\red-h.png'
$bitmap.Save($png,[Drawing.Imaging.ImageFormat]::Png)
$g.Dispose(); $brush.Dispose(); $bitmap.Dispose()
# Windows supports PNG-compressed 256px ICO entries.
$bytes=[IO.File]::ReadAllBytes($png)
$stream=[IO.File]::Create((Join-Path $root 'branding\red-h.ico'))
$writer=[IO.BinaryWriter]::new($stream)
$writer.Write([uint16]0); $writer.Write([uint16]1); $writer.Write([uint16]1)
$writer.Write([byte]0); $writer.Write([byte]0); $writer.Write([byte]0); $writer.Write([byte]0)
$writer.Write([uint16]1); $writer.Write([uint16]32); $writer.Write([uint32]$bytes.Length); $writer.Write([uint32]22); $writer.Write($bytes)
$writer.Dispose()
Copy-Item -LiteralPath $svg -Destination (Join-Path $root 'editor\vscode\icons\red-h.svg')

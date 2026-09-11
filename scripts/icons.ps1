$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Drawing
$root=Split-Path $PSScriptRoot -Parent
$svg=Join-Path $root 'branding\red-z.svg'
[xml]$master=Get-Content -LiteralPath $svg
# Rasterize the canonical polygon path, not a platform font or Unicode character.
$values=[regex]::Matches($master.svg.path.d,'\d+') | ForEach-Object { [float]$_.Value }
$points=@(
    [Drawing.PointF]::new($values[0],$values[1]), [Drawing.PointF]::new($values[2],$values[1]),
    [Drawing.PointF]::new($values[2],$values[3]), [Drawing.PointF]::new($values[4],$values[5]),
    [Drawing.PointF]::new($values[6],$values[5]), [Drawing.PointF]::new($values[6],$values[7]),
    [Drawing.PointF]::new($values[8],$values[7]), [Drawing.PointF]::new($values[8],$values[9]),
    [Drawing.PointF]::new($values[10],$values[11]), [Drawing.PointF]::new($values[12],$values[11])
)
$bitmap=[Drawing.Bitmap]::new(256,256)
$g=[Drawing.Graphics]::FromImage($bitmap)
$g.SmoothingMode=[Drawing.Drawing2D.SmoothingMode]::AntiAlias
$brush=[Drawing.SolidBrush]::new([Drawing.ColorTranslator]::FromHtml($master.svg.path.fill))
$g.FillPolygon($brush,[Drawing.PointF[]]$points)
$png=Join-Path $root 'branding\red-z.png'
$bitmap.Save($png,[Drawing.Imaging.ImageFormat]::Png)
$g.Dispose(); $brush.Dispose(); $bitmap.Dispose()
# Windows supports PNG-compressed 256px ICO entries.
$bytes=[IO.File]::ReadAllBytes($png)
$stream=[IO.File]::Create((Join-Path $root 'branding\red-z.ico'))
$writer=[IO.BinaryWriter]::new($stream)
$writer.Write([uint16]0); $writer.Write([uint16]1); $writer.Write([uint16]1)
$writer.Write([byte]0); $writer.Write([byte]0); $writer.Write([byte]0); $writer.Write([byte]0)
$writer.Write([uint16]1); $writer.Write([uint16]32); $writer.Write([uint32]$bytes.Length); $writer.Write([uint32]22); $writer.Write($bytes)
$writer.Dispose()
Copy-Item -LiteralPath $svg -Destination (Join-Path $root 'editor\vscode\icons\red-z.svg')

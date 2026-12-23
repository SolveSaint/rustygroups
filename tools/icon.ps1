# Draws assets\rustygroups-256.png and assets\rustygroups.ico. Run it again only when the drawing changes; both files are kept in git.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$out = "$PSScriptRoot\..\assets"
New-Item -ItemType Directory -Force $out | Out-Null
$out = (Resolve-Path $out).Path

function New-Round([single]$x, [single]$y, [single]$w, [single]$h, [single]$r) {
    $p = New-Object Drawing.Drawing2D.GraphicsPath
    $d = 2 * $r
    $p.AddArc($x, $y, $d, $d, 180, 90); $p.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
    $p.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90); $p.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
    $p.CloseFigure()
    $p
}

# A panel with a title and four things in it, on a 256 grid.
function New-Picture([int]$size) {
    $b = New-Object Drawing.Bitmap $size, $size
    $g = [Drawing.Graphics]::FromImage($b)
    $g.SmoothingMode = 'AntiAlias'; $g.PixelOffsetMode = 'HighQuality'
    $g.ScaleTransform($size / 256, $size / 256)
    $back = New-Object Drawing.Drawing2D.LinearGradientBrush (New-Object Drawing.PointF 0, 0), (New-Object Drawing.PointF 0, 256), ([Drawing.Color]::FromArgb(255, 45, 58, 84)), ([Drawing.Color]::FromArgb(255, 24, 31, 48))
    $g.FillPath($back, (New-Round 8 8 240 240 48))
    $g.FillPath((New-Object Drawing.SolidBrush ([Drawing.Color]::FromArgb(255, 236, 240, 248))), (New-Round 48 40 160 22 11))
    $colors = @(@(247, 129, 62), @(84, 160, 255), @(72, 199, 142), @(250, 196, 72))
    foreach ($i in 0..3) {
        $c = [Drawing.Color]::FromArgb(255, $colors[$i][0], $colors[$i][1], $colors[$i][2])
        $g.FillPath((New-Object Drawing.SolidBrush $c), (New-Round (48 + 86 * ($i % 2)) (84 + 68 * [Math]::Floor($i / 2)) 74 56 16))
    }
    $g.Dispose()
    $m = New-Object IO.MemoryStream
    $b.Save($m, [Drawing.Imaging.ImageFormat]::Png)
    $b.Dispose()
    , $m.ToArray()
}

[IO.File]::WriteAllBytes("$out\rustygroups-256.png", (New-Picture 256))
$sizes = 16, 20, 24, 32, 48, 64, 256
$pictures = @($sizes | ForEach-Object { , (New-Picture $_) })
$m = New-Object IO.MemoryStream
$w = New-Object IO.BinaryWriter $m
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$sizes.Count)
$at = 6 + 16 * $sizes.Count
foreach ($i in 0..($sizes.Count - 1)) {
    $side = [byte]($sizes[$i] % 256)
    $w.Write($side); $w.Write($side); $w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]32)
    $w.Write([uint32]$pictures[$i].Length); $w.Write([uint32]$at)
    $at += $pictures[$i].Length
}
$pictures | ForEach-Object { $w.Write([byte[]]$_) }
[IO.File]::WriteAllBytes("$out\rustygroups.ico", $m.ToArray())

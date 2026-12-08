# Draws the Halo logo: a glowing ring of three arcs (Claude orange, Codex green, Muse blue)
# on a dark rounded tile. Each size is drawn separately so small icons stay crisp.
# Writes assets\halo.ico (Start menu / shortcut), assets\halo.png (512) and extension\icon.png (128).
#   powershell -File tools\make-logo.ps1

$root = Split-Path $PSScriptRoot -Parent
Add-Type -AssemblyName System.Drawing

function New-Logo([int]$size) {
    $bmp = New-Object Drawing.Bitmap $size, $size, ([Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'; $g.PixelOffsetMode = 'HighQuality'; $g.Clear([Drawing.Color]::Transparent)
    $s = $size / 256.0

    # Tile: rounded square with a subtle top-to-bottom gradient.
    $r = 56 * $s; $d = $r * 2; $m = [Math]::Max(0.5, 4 * $s); $w = $size - 2 * $m
    $tile = New-Object Drawing.Drawing2D.GraphicsPath
    $tile.AddArc($m, $m, $d, $d, 180, 90); $tile.AddArc($m + $w - $d, $m, $d, $d, 270, 90)
    $tile.AddArc($m + $w - $d, $m + $w - $d, $d, $d, 0, 90); $tile.AddArc($m, $m + $w - $d, $d, $d, 90, 90); $tile.CloseFigure()
    $grad = New-Object Drawing.Drawing2D.LinearGradientBrush ([Drawing.PointF]::new(0, 0)), ([Drawing.PointF]::new(0, $size)), ([Drawing.Color]::FromArgb(255, 30, 31, 38)), ([Drawing.Color]::FromArgb(255, 10, 10, 13))
    $g.FillPath($grad, $tile)
    if ($size -ge 32) { $g.DrawPath((New-Object Drawing.Pen ([Drawing.Color]::FromArgb(60, 255, 255, 255)), ([Math]::Max(1, 2 * $s))), $tile) }

    # Ring: three arcs with small gaps, starting at 12 o'clock.
    $rr = 74 * $s; $cx = $size / 2; $cy = $size / 2
    $thick = if ($size -le 24) { 40 * $s } elseif ($size -le 48) { 32 * $s } else { 24 * $s }
    $gap = if ($size -le 24) { 18 } else { 14 }
    $colors = @([Drawing.Color]::FromArgb(217, 119, 87), [Drawing.Color]::FromArgb(25, 195, 125), [Drawing.Color]::FromArgb(59, 139, 255))
    $rect = [Drawing.RectangleF]::new($cx - $rr, $cy - $rr, 2 * $rr, 2 * $rr)
    for ($i = 0; $i -lt 3; $i++) {
        $start = -90 + $i * 120 + $gap / 2; $sweep = 120 - $gap
        if ($size -ge 48) {
            # Soft glow behind each arc.
            foreach ($k in 2, 1) {
                $glow = New-Object Drawing.Pen ([Drawing.Color]::FromArgb(16, $colors[$i])), ($thick + $k * 9 * $s)
                $glow.StartCap = 'Round'; $glow.EndCap = 'Round'
                $g.DrawArc($glow, $rect, $start, $sweep)
            }
        }
        $pen = New-Object Drawing.Pen $colors[$i], $thick
        $pen.StartCap = 'Round'; $pen.EndCap = 'Round'
        $g.DrawArc($pen, $rect, $start, $sweep)
    }
    $g.Dispose()
    return $bmp
}

function Get-PngBytes($bmp) { $ms = New-Object IO.MemoryStream; $bmp.Save($ms, [Drawing.Imaging.ImageFormat]::Png); return , $ms.ToArray() }

New-Item -ItemType Directory -Force (Join-Path $root 'assets'), (Join-Path $root 'extension') | Out-Null
(New-Logo 512).Save((Join-Path $root 'assets\halo.png'), [Drawing.Imaging.ImageFormat]::Png)
(New-Logo 128).Save((Join-Path $root 'extension\icon.png'), [Drawing.Imaging.ImageFormat]::Png)

# .ico with PNG-compressed entries (supported since Windows Vista).
$sizes = 16, 20, 24, 32, 40, 48, 64, 128, 256
$pngs = $sizes | ForEach-Object { , (Get-PngBytes (New-Logo $_)) }
$ico = New-Object IO.MemoryStream; $bw = New-Object IO.BinaryWriter $ico
$bw.Write([uint16]0); $bw.Write([uint16]1); $bw.Write([uint16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
    $dim = if ($sizes[$i] -ge 256) { 0 } else { $sizes[$i] }
    $bw.Write([byte]$dim); $bw.Write([byte]$dim); $bw.Write([byte]0); $bw.Write([byte]0)
    $bw.Write([uint16]1); $bw.Write([uint16]32); $bw.Write([uint32]$pngs[$i].Length); $bw.Write([uint32]$offset)
    $offset += $pngs[$i].Length
}
foreach ($p in $pngs) { $bw.Write([byte[]]$p) }
[IO.File]::WriteAllBytes((Join-Path $root 'assets\halo.ico'), $ico.ToArray())
"wrote assets\halo.ico, assets\halo.png, extension\icon.png"

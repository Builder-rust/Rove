#Requires -Version 7.2
using namespace System.Drawing
using namespace System.Drawing.Drawing2D
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Drawing
$logo=[Image]::FromFile("$PSScriptRoot/Rove.png")
$cover=[Bitmap]::new(492,942)
$g=[Graphics]::FromImage($cover)
$g.SmoothingMode=[SmoothingMode]::AntiAlias
$g.InterpolationMode=[InterpolationMode]::HighQualityBicubic
$g.TextRenderingHint=[Text.TextRenderingHint]::AntiAliasGridFit
function Get-RoveColor([string]$hex){[ColorTranslator]::FromHtml($hex)}
$gradient=[LinearGradientBrush]::new([Point]::new(0,0),[Point]::new(0,944),(Get-RoveColor '#151026'),(Get-RoveColor '#39276d'))
$g.FillRectangle($gradient,0,0,492,942)
$gradient.Dispose()
$pen=[Pen]::new([Color]::FromArgb(36,202,178,255),2)
for($i=0;$i -lt 5;$i++){
    $d=$i*36
    $g.DrawLines($pen,[Point[]]@([Point]::new(0,156-$d),[Point]::new(156-$d,156-$d),[Point]::new(336-$d,-24)))
}
$pen.Dispose()
$g.DrawImage($logo,135,246,222,222)
$font=[Font]::new('Segoe UI Semibold',76,[GraphicsUnit]::Pixel)
$format=[StringFormat]::new()
$format.Alignment=[StringAlignment]::Center
$g.DrawString('Rove',$font,[Brushes]::White,[PointF]::new(246,482),$format)
$format.Dispose();$font.Dispose()
function Add-RoveRibbon($shift,$left,$right) {
    $y=630+$shift
    $points=[Point[]]@([Point]::new(-30,($y+134)),[Point]::new(143,($y+134)),[Point]::new(277,$y),[Point]::new(335,$y),
        [Point]::new(522,($y+187)),[Point]::new(522,980),[Point]::new(-30,980))
    $brush=[LinearGradientBrush]::new([Point]::new(-32,0),[Point]::new(537,0),(Get-RoveColor $left),(Get-RoveColor $right))
    $g.FillPolygon($brush,$points)
    $brush.Dispose()
}
Add-RoveRibbon 0 '#44307e' '#9973e8'
Add-RoveRibbon 41 '#7450d1' '#6940ba'
Add-RoveRibbon 86 '#c5a8ff' '#936fe2'
Add-RoveRibbon 132 '#8e66de' '#4e3492'
Add-RoveRibbon 179 '#3e2579' '#30135d'
$g.Dispose()
$cover.Save("$PSScriptRoot/Setup.png",[Imaging.ImageFormat]::Png)
$cover.Dispose();$logo.Dispose()

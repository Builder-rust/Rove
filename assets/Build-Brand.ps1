#Requires -Version 7.2
# Draw Rove's geometric icon at every Windows icon size without external tools.
using namespace System.Drawing
using namespace System.Drawing.Drawing2D
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Drawing
function New-RoveColor([string]$hex) {
    [ColorTranslator]::FromHtml($hex)
}
function New-RovePoints([int[]]$coords) {
    for($i=0;$i -lt $coords.Count;$i+=2) {
        [Point]::new($coords[$i],$coords[$i+1])
    }
}
function New-RoveBitmap([int]$size) {
    $large=[Bitmap]::new(1024,1024)
    $g=[Graphics]::FromImage($large)
    $g.ScaleTransform(4,4)
    $g.SmoothingMode=[SmoothingMode]::AntiAlias
    $panel=[GraphicsPath]::new()
    $panel.AddArc(5,5,110,110,180,90)
    $panel.AddArc(141,5,110,110,270,90)
    $panel.AddArc(141,141,110,110,0,90)
    $panel.AddArc(5,141,110,110,90,90)
    $panel.CloseFigure()
    $ink=[LinearGradientBrush]::new([Point]::new(5,5),[Point]::new(210,265),(New-RoveColor '#342858'),(New-RoveColor '#161226'))
    $g.FillPath($ink,$panel)
    $letter=[GraphicsPath]::new([FillMode]::Alternate)
    $letter.AddPolygon([Point[]](New-RovePoints @(55,48,155,48,206,99,160,145,222,208,168,208,112,151,93,151,93,208,55,208)))
    $letter.AddPolygon([Point[]](New-RovePoints @(93,83,93,117,141,117,159,99,143,83)))
    $ribbon=[LinearGradientBrush]::new([Point]::new(48,40),[Point]::new(193,246),(New-RoveColor '#e5d9ff'),(New-RoveColor '#946aff'))
    $g.FillPath($ribbon,$letter)
    $fold=[SolidBrush]::new((New-RoveColor '#8158e9'))
    $highlight=[SolidBrush]::new((New-RoveColor '#a988ff'))
    $g.FillPolygon($fold,[Point[]](New-RovePoints @(112,151,141,117,160,145,136,175)))
    $g.FillPolygon($highlight,[Point[]](New-RovePoints @(141,117,159,99,206,99,160,145)))
    foreach($item in $g,$panel,$ink,$letter,$ribbon,$fold,$highlight){$item.Dispose()}
    $image=[Bitmap]::new($size,$size)
    $g=[Graphics]::FromImage($image)
    $g.InterpolationMode=[InterpolationMode]::HighQualityBicubic
    $g.PixelOffsetMode=[PixelOffsetMode]::HighQuality
    $g.DrawImage($large,0,0,$size,$size)
    $g.Dispose()
    $large.Dispose()
    return $image
}
$sizes=16,20,24,32,40,48,64,96,128,256
$ico=[IO.BinaryWriter]::new([IO.File]::Create("$PSScriptRoot/Rove.ico"))
$ico.Write([uint16]0);$ico.Write([uint16]1);$ico.Write([uint16]$sizes.Count)
$offset=6+$sizes.Count*16
$chunks=[Collections.Generic.List[byte[]]]::new()
foreach($size in $sizes){
    $image=New-RoveBitmap $size
    $png=[IO.MemoryStream]::new()
    $image.Save($png,[Imaging.ImageFormat]::Png)
    $data=$png.ToArray()
    $chunks.Add($data)
    $png.Dispose()
    if($size -eq 256){[IO.File]::WriteAllBytes("$PSScriptRoot/Rove.png",$data)}
    if($size -eq 128){
        $raw=[IO.BinaryWriter]::new([IO.File]::Create("$PSScriptRoot/Rove-128.rgba"))
        for($y=0;$y -lt $size;$y++){for($x=0;$x -lt $size;$x++){
            $pixel=$image.GetPixel($x,$y)
            $raw.Write([byte]$pixel.R);$raw.Write([byte]$pixel.G)
            $raw.Write([byte]$pixel.B);$raw.Write([byte]$pixel.A)
        }}
        $raw.Dispose()
    }
    $ico.Write([byte]($size%256));$ico.Write([byte]($size%256))
    $ico.Write([uint16]0);$ico.Write([uint16]1);$ico.Write([uint16]32)
    $ico.Write([uint32]$data.Length);$ico.Write([uint32]$offset)
    $offset+=$data.Length
    $image.Dispose()
}
foreach($chunk in $chunks){$ico.Write($chunk)}
$ico.Dispose()


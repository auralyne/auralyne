Add-Type -AssemblyName System.Drawing

$sizes = @(32, 128)
$squareSizes = @(30, 44, 71, 89, 107, 142, 150, 284, 310)
$repoRoot = Split-Path -Parent $PSScriptRoot
$sourcePath = Join-Path $repoRoot "assets\branding\logo.png"
$iconsDir = Join-Path $repoRoot "src-tauri\icons"

$img = [System.Drawing.Image]::FromFile($sourcePath)

foreach ($size in $sizes) {
    $resized = New-Object System.Drawing.Bitmap($size, $size)
    $graphics = [System.Drawing.Graphics]::FromImage($resized)
    $graphics.DrawImage($img, 0, 0, $size, $size)
    $resized.Save("$iconsDir\${size}x${size}.png", [System.Drawing.Imaging.ImageFormat]::Png)
    $graphics.Dispose()
    $resized.Dispose()
    
    if ($size -eq 128) {
        $size2x = $size * 2
        $resized2x = New-Object System.Drawing.Bitmap($size2x, $size2x)
        $graphics2x = [System.Drawing.Graphics]::FromImage($resized2x)
        $graphics2x.DrawImage($img, 0, 0, $size2x, $size2x)
        $resized2x.Save("$iconsDir\${size}x${size}@2x.png", [System.Drawing.Imaging.ImageFormat]::Png)
        $graphics2x.Dispose()
        $resized2x.Dispose()
    }
}

foreach ($size in $squareSizes) {
    $resized = New-Object System.Drawing.Bitmap($size, $size)
    $graphics = [System.Drawing.Graphics]::FromImage($resized)
    $graphics.DrawImage($img, 0, 0, $size, $size)
    $resized.Save("$iconsDir\Square${size}x${size}Logo.png", [System.Drawing.Imaging.ImageFormat]::Png)
    $graphics.Dispose()
    $resized.Dispose()
}

# Create icon.png (512x512)
$resized = New-Object System.Drawing.Bitmap(512, 512)
$graphics = [System.Drawing.Graphics]::FromImage($resized)
$graphics.DrawImage($img, 0, 0, 512, 512)
$resized.Save("$iconsDir\icon.png", [System.Drawing.Imaging.ImageFormat]::Png)
$graphics.Dispose()
$resized.Dispose()

# Create StoreLogo.png (50x50)
$resized = New-Object System.Drawing.Bitmap(50, 50)
$graphics = [System.Drawing.Graphics]::FromImage($resized)
$graphics.DrawImage($img, 0, 0, 50, 50)
$resized.Save("$iconsDir\StoreLogo.png", [System.Drawing.Imaging.ImageFormat]::Png)
$graphics.Dispose()
$resized.Dispose()

$img.Dispose()

Write-Host "All icons generated successfully!"

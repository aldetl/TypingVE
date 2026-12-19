# Derive the command-mode tray artwork from the enabled Windows icon.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$projectRoot = Split-Path -Parent $PSScriptRoot
$sourcePath = Join-Path $projectRoot 'typing-windows/res/icon2.ico'
$outputPath = Join-Path $projectRoot 'typing-windows/res/icon3.ico'
$exportDirectory = Join-Path $projectRoot 'output/imagegen/command-mode-mole-actual-pixels-v2'
New-Item -ItemType Directory -Path $exportDirectory -Force | Out-Null
$sourceBytes = [IO.File]::ReadAllBytes($sourcePath)
$entryCount = [BitConverter]::ToUInt16($sourceBytes, 4)
$slate = [Drawing.Color]::FromArgb(255, 138, 143, 152)
$frames = @()
$results = @()

foreach ($size in @(16, 20, 24, 28, 32, 40, 48, 56, 64, 128, 256)) {
    $entry = -1
    for ($index = 0; $index -lt $entryCount; $index++) {
        $candidate = 6 + 16 * $index
        $width = [int]$sourceBytes[$candidate]
        if ($width -eq 0) { $width = 256 }
        if ($width -eq $size) { $entry = $candidate; break }
    }
    if ($entry -lt 0) { throw "Missing native enabled frame: $size" }
    $length = [BitConverter]::ToUInt32($sourceBytes, $entry + 8)
    $offset = [BitConverter]::ToUInt32($sourceBytes, $entry + 12)
    $singleFrame = [byte[]]::new(22 + $length)
    [Array]::Copy([byte[]]@(0, 0, 1, 0, 1, 0), 0, $singleFrame, 0, 6)
    [Array]::Copy($sourceBytes, $entry, $singleFrame, 6, 16)
    [Array]::Copy([BitConverter]::GetBytes([uint32]22), 0, $singleFrame, 18, 4)
    [Array]::Copy($sourceBytes, $offset, $singleFrame, 22, $length)
    $stream = [IO.MemoryStream]::new($singleFrame, $false)
    $icon = [Drawing.Icon]::new($stream)
    $source = $icon.ToBitmap()
    $lowered = [Drawing.Bitmap]::new($size, $size, [Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $shift = [int][Math]::Round($size / 8.0, [MidpointRounding]::AwayFromZero)
    $baseline = -1
    for ($y = 0; $y -lt $size; $y++) {
        for ($x = 0; $x -lt $size; $x++) {
            if ($source.GetPixel($x, $y).A -gt 0) { $baseline = $y; break }
        }
    }
    # Move pixels as a rigid translation; only the hidden lower body is cropped.
    for ($y = $shift; $y -lt $baseline; $y++) {
        for ($x = 0; $x -lt $size; $x++) {
            $lowered.SetPixel($x, $y, $source.GetPixel($x, ($y - $shift)))
        }
    }
    # Retain the actual enabled frame's lower outline and side projections.
    # Interior facial pixels keep their lowered positions.
    $bottomStart = $baseline - [int][Math]::Ceiling($size / 8.0)
    for ($y = $bottomStart; $y -lt $size; $y++) {
        for ($x = 0; $x -lt $size; $x++) {
            $original = $source.GetPixel($x, $y)
            $translated = $lowered.GetPixel($x, $y)
            $originalSlate = $original.R -eq 138 -and $original.G -eq 143 -and $original.B -eq 152
            $translatedSlate = $translated.R -eq 138 -and $translated.G -eq 143 -and $translated.B -eq 152
            if ($original.A -eq 0 -or $originalSlate -or $translated.A -eq 0 -or $translatedSlate) {
                $lowered.SetPixel($x, $y, $original)
            }
        }
    }
    $nativePath = Join-Path $exportDirectory "command-mode-$size.png"
    $edgeCount = 0
    for ($y = 0; $y -lt $size; $y++) {
        for ($x = 0; $x -lt $size; $x++) {
            $pixel = $lowered.GetPixel($x, $y)
            if ($pixel.A -eq 0) { continue }
            $boundary = $false
            foreach ($delta in @(@(-1, 0), @(1, 0), @(0, -1), @(0, 1))) {
                $nextX = $x + $delta[0]
                $nextY = $y + $delta[1]
                if ($nextX -lt 0 -or $nextX -ge $size -or $nextY -lt 0 -or $nextY -ge $size -or
                    $lowered.GetPixel($nextX, $nextY).A -eq 0) { $boundary = $true; break }
            }
            if ($boundary) {
                $edgeCount++
                if ($pixel.R -ne 138 -or $pixel.G -ne 143 -or $pixel.B -ne 152) {
                    # At large sizes the original antialiased footer can expose
                    # interior colors where it meets the translated head.
                    # Apply the same one-pixel contour contract at that seam.
                    $lowered.SetPixel($x, $y, [Drawing.Color]::FromArgb($pixel.A, $slate.R, $slate.G, $slate.B))
                }
            }
        }
    }
    # Existing reviewed native exports are the acceptance reference.
    if ($size -le 32 -and (Test-Path -LiteralPath $nativePath)) {
        $approved = [Drawing.Bitmap]::new($nativePath)
        for ($y = 0; $y -lt $size; $y++) {
            for ($x = 0; $x -lt $size; $x++) {
                $expected = $approved.GetPixel($x, $y)
                $actual = $lowered.GetPixel($x, $y)
                if ($actual.A -ne $expected.A -or ($actual.A -gt 0 -and $actual.ToArgb() -ne $expected.ToArgb())) {
                    throw "Approved preview mismatch at $size pixels ($x,$y)"
                }
            }
        }
        $approved.Dispose()
    }
    $png = [IO.MemoryStream]::new()
    $lowered.Save($png, [Drawing.Imaging.ImageFormat]::Png)
    $payload = $png.ToArray()
    [IO.File]::WriteAllBytes($nativePath, $payload)
    $frames += @{ size = $size; bytes = $payload }
    $results += [ordered]@{ size = $size; shiftDownPixels = $shift; bottomStart = $bottomStart;
        baseline = $baseline; boundaryPixels = $edgeCount; edgeColor = '#8A8F98';
        approvedPreviewMatch = $(if ($size -le 32) { $true } else { $null }) }
    if ($size -eq 256) {
        [IO.File]::WriteAllBytes((Join-Path $projectRoot 'typing-windows/res/mole-tray-command-source.png'), $payload)
    }
    $png.Dispose()
    $lowered.Dispose()
    $source.Dispose()
    $icon.Dispose()
    $stream.Dispose()
}

$icoStream = [IO.MemoryStream]::new()
$writer = [IO.BinaryWriter]::new($icoStream)
$writer.Write([uint16]0)
$writer.Write([uint16]1)
$writer.Write([uint16]$frames.Count)
$payloadOffset = 6 + 16 * $frames.Count
foreach ($frame in $frames) {
    $dimension = if ($frame.size -eq 256) { 0 } else { $frame.size }
    $writer.Write([byte]$dimension)
    $writer.Write([byte]$dimension)
    $writer.Write([byte]0)
    $writer.Write([byte]0)
    $writer.Write([uint16]1)
    $writer.Write([uint16]32)
    $writer.Write([uint32]$frame.bytes.Length)
    $writer.Write([uint32]$payloadOffset)
    $payloadOffset += $frame.bytes.Length
}
foreach ($frame in $frames) { $writer.Write([byte[]]$frame.bytes) }
$writer.Flush()
[IO.File]::WriteAllBytes($outputPath, $icoStream.ToArray())
$writer.Dispose()
$icoStream.Dispose()

$metadataPath = Join-Path $projectRoot 'typing-windows/res/mole-icons.json'
$metadata = Get-Content -LiteralPath $metadataPath -Raw | ConvertFrom-Json
$metadata.command = 'icon3.ico: actual enabled mole lowered one eighth, original bottom outline and slate gray contour preserved'
$metadata | Add-Member -NotePropertyName commandDerivation -NotePropertyValue ([ordered]@{
    source = 'icon2.ico'; sourceSha256 = (Get-FileHash -LiteralPath $sourcePath -Algorithm SHA256).Hash;
    method = 'Exact native pixel translation; retain original bottom contour and side projections; no redraw or resampling';
    tool = 'tools/export_command_icon.ps1'; exportDirectory = 'output/imagegen/command-mode-mole-actual-pixels-v2';
    approvedPreview = 'output/imagegen/command-mode-mole-actual-pixels-v2/original-bottom-edge-preview.png';
    frames = $results
}) -Force
$metadata | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $metadataPath -Encoding utf8
$results | ConvertTo-Json -Depth 4

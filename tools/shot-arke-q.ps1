<#
.SYNOPSIS
  README-grade screenshots of Arke-Q with a fake demo profile (no real data).

.DESCRIPTION
  v2: matches the upstream README look (.github/assets/*.webp):
  - Window composited on a soft gradient backdrop with rounded corners and a
    drop shadow. Hero canvas 1800x1080 (window 1440x900); feature canvas
    1760x1120 = 2x the upstream 880x560 (window 1560x960).
  - Rich "Studio" demo tree like upstream hero: folders + varied file types,
    a generated cover image selected so the preview pane shows it, and the
    context menu open (hero scenario).
  - Photos folder with generated gradient "landscape" images in varied
    aspect ratios/dates for the Photos view.
  - Layout/tabs/pane colors/theme seeded via settings.json + session.json in
    an isolated demo profile (APPDATA/LOCALAPPDATA/USERPROFILE overridden for
    the child process only), instead of fragile shortcut sequences.
  - Popup windows (context menu, dialogs) are captured and composited at
    their relative position, so menus overflowing the window still show.

  Privacy: refuses portable mode (env override ignored there) and refuses
  while another Arke-Q instance runs (single-instance forwarding).

.EXAMPLE
  .\shot-arke-q.ps1 -Scenario hero
  .\shot-arke-q.ps1 -Scenario quad -Theme Dark
  .\shot-arke-q.ps1 -Scenario photos -Exe D:\AILab\Arke-Q\target\release\Arke-Q.exe
#>
[CmdletBinding()]
param(
    [string]$Exe,
    [string]$Out = (Join-Path $PSScriptRoot 'shots'),
    [ValidateSet('hero', 'quad-qdir', 'photos', 'settings', 'batch-rename', 'single', 'plain')]
    [string]$Scenario = 'hero',
    [ValidateSet('Light', 'Dark')]
    [string]$Theme = 'Light',
    [int]$WaitSeconds = 8,
    [string]$DemoRoot = 'C:\ArkeQ-Demo',
    [switch]$KeepOpen,
    [switch]$AllowPortable,
    [switch]$ReuseDemo,
    [switch]$Raw   # skip backdrop compositing, save window only
)
$ErrorActionPreference = 'Stop'

# ---------- locate exe / guards ----------
if (-not $Exe) {
    foreach ($cand in @(
        (Join-Path $PSScriptRoot 'Arke-Q.exe'),
        (Join-Path (Get-Location) 'target\release\Arke-Q.exe'),
        (Join-Path (Get-Location) 'Arke-Q.exe'))) {
        if (Test-Path $cand) { $Exe = $cand; break }
    }
}
if (-not $Exe -or -not (Test-Path $Exe)) {
    throw "Arke-Q.exe not found. Pass -Exe <path>."
}
$Exe = (Resolve-Path $Exe).Path
$exeDir = Split-Path $Exe
foreach ($marker in @('portable', 'portable.txt', 'data-arke-q', 'data')) {
    if ((Test-Path (Join-Path $exeDir $marker)) -and -not $AllowPortable) {
        throw "Portable marker '$marker' next to exe: demo profile would be ignored. Move the exe or pass -AllowPortable."
    }
}
$existing = Get-Process -Name 'Arke-Q' -ErrorAction SilentlyContinue
if ($existing) {
    throw "Arke-Q is already running (PID $($existing.Id -join ',')). Close it first."
}

Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms

# ---------- generated landscape image (gradient sky, sun, mountain layers) ----------
function New-Landscape([string]$Path, [int]$W, [int]$H, [int]$Seed) {
    $rng = [Random]::new($Seed)
    $palettes = @(
        @('#7ED6E8', '#1B7F9E', '#3B2E6E', '#241A4D'), @('#F7C873', '#E88B4A', '#8A4B5E', '#4A2B45'),
        @('#B8E986', '#5FA84F', '#2E5E4E', '#173B33'), @('#A8C8F0', '#5E8FD0', '#3E5E8A', '#24365E'),
        @('#F5B8D0', '#D97BA8', '#7A4B7E', '#42294F'), @('#FFE3A3', '#F2A65A', '#9E5638', '#5E3320'))
    $p = $palettes[$Seed % $palettes.Count]
    $bmp = [Drawing.Bitmap]::new($W, $H)
    $g = [Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'
    $sky = [Drawing.Drawing2D.LinearGradientBrush]::new(
        [Drawing.Rectangle]::new(0, 0, $W, $H),
        [Drawing.ColorTranslator]::FromHtml($p[0]),
        [Drawing.ColorTranslator]::FromHtml($p[1]), 90)
    $g.FillRectangle($sky, 0, 0, $W, $H)
    $sunR = [int]($W * 0.09)
    $sunX = [int]($W * (0.25 + 0.5 * $rng.NextDouble())); $sunY = [int]($H * 0.32)
    $glow = [Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(70, 255, 244, 200))
    $g.FillEllipse($glow, $sunX - $sunR * 2, $sunY - $sunR * 2, $sunR * 4, $sunR * 4)
    $sun = [Drawing.SolidBrush]::new([Drawing.ColorTranslator]::FromHtml('#FFF3C4'))
    $g.FillEllipse($sun, $sunX - $sunR, $sunY - $sunR, $sunR * 2, $sunR * 2)
    foreach ($layer in 0..2) {
        $baseY = $H * (0.55 + 0.15 * $layer)
        $amp = $H * (0.22 - 0.05 * $layer)
        $pts = [Collections.Generic.List[Drawing.PointF]]::new()
        $pts.Add([Drawing.PointF]::new(0, $H))
        for ($x = 0; $x -le $W; $x += [int]($W / 6)) {
            $pts.Add([Drawing.PointF]::new($x, $baseY - $amp * $rng.NextDouble()))
        }
        $pts.Add([Drawing.PointF]::new($W, $H))
        $brush = [Drawing.SolidBrush]::new([Drawing.ColorTranslator]::FromHtml($p[2 + [Math]::Min($layer, 1)]))
        if ($layer -eq 2) { $brush = [Drawing.SolidBrush]::new([Drawing.ColorTranslator]::FromHtml($p[3])) }
        $g.FillPolygon($brush, $pts.ToArray())
    }
    $g.Dispose()
    $bmp.Save($Path, [Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
}

# ---------- demo tree ----------
$demoProfile = Join-Path $DemoRoot '.profile'
$studio = Join-Path $DemoRoot 'Studio'
if (-not $ReuseDemo -and (Test-Path $DemoRoot)) { Remove-Item $DemoRoot -Recurse -Force }
foreach ($f in @('Archive', 'Brand', 'Client work', 'Invoices', 'Photos', 'Website',
        'Projects\website', 'Projects\notes-app', 'Documents', 'Music')) {
    New-Item -ItemType Directory -Force (Join-Path $studio $f) | Out-Null
}
foreach ($d in @("$demoProfile\Roaming\Arke-Q", "$demoProfile\Local\Arke-Q", "$demoProfile\Home")) {
    New-Item -ItemType Directory -Force $d | Out-Null
}
$rng = [Random]::new(42)
function New-FakeFile([string]$Rel, [int]$KB, [double]$DaysAgo, [string]$Text) {
    $filePath = Join-Path $studio $Rel
    if ($Text) { [IO.File]::WriteAllText($filePath, $Text) }
    else {
        $bytes = New-Object byte[] ($KB * 1024); $rng.NextBytes($bytes)
        [IO.File]::WriteAllBytes($filePath, $bytes)
    }
    (Get-Item $filePath).LastWriteTime = (Get-Date).AddDays(-$DaysAgo)
}
# Studio root mirrors upstream hero (folders first, then files A-Z).
New-FakeFile 'Budget 2026.xlsx' 96 1.1
New-FakeFile 'Campaign brief.docx' 64 1.2
New-FakeFile 'Contract (signed).pdf' 820 1.3
New-Landscape (Join-Path $studio 'Cover photo.png') 1200 800 7
(Get-Item (Join-Path $studio 'Cover photo.png')).LastWriteTime = (Get-Date).AddDays(-1.4)
New-FakeFile 'Interview.mp3' 5120 1.5
New-FakeFile 'Meeting notes.txt' 4 1.6 "Q3 planning`n- Ship quad layouts`n- README screenshots`n"
New-FakeFile 'Product teaser.mp4' 17408 1.7
New-FakeFile 'README.md' 2 1.8 "# Studio`n`nDemo project for Arke-Q screenshots.`n"
New-FakeFile 'site.config.json' 1 1.9 "{ `"name`": `"studio`", `"theme`": `"sunset`" }"
New-FakeFile 'Website backup.zip' 12288 2.0
New-FakeFile 'Documents\Quarterly Report.docx' 248 2
New-FakeFile 'Documents\Roadmap 2026.pptx' 1830 4
New-FakeFile 'Projects\website\index.html' 18 3 '<!doctype html><title>Studio</title>'
New-FakeFile 'Projects\website\styles.css' 9 3 'body { font-family: sans-serif; }'
New-FakeFile 'Projects\website\app.js' 42 4 'console.log("studio");'
New-FakeFile 'Projects\notes-app\main.rs' 27 6 'fn main() { println!("notes"); }'
New-FakeFile 'Music\lofi-mix.mp3' 9640 9
# Photos: varied aspect ratios and months for the Photos view.
$aspects = @(@(1200, 800), @(800, 1200), @(1000, 1000), @(1400, 700), @(700, 1100), @(1200, 900))
for ($i = 0; $i -lt 24; $i++) {
    $a = $aspects[$i % $aspects.Count]
    $name = 'IMG_{0:D4}.png' -f (2041 + $i)
    New-Landscape (Join-Path $studio "Photos\$name") $a[0] $a[1] (100 + $i)
    (Get-Item (Join-Path $studio "Photos\$name")).LastWriteTime =
        (Get-Date).AddDays(-20 - $i * 13).AddHours($i)
}

# ---------- seed settings + session ----------
# Keys verified in crates/app/src/settings.rs: theme (light|dark), accent,
# preview_pane, start_location (last_session); session.json session_windows
# with tabs{panes,quadrant,quad_active,preview}, pane_layout (quad_grid...),
# pane_colors (#RRGGBB or grad:#..:#..:dir), pane_names.
$settings = @{
    theme = $Theme.ToLower(); accent = 'arke'; tint = 'accent'
    preview_pane = $true; start_location = 'last_session'
} | ConvertTo-Json
[IO.File]::WriteAllText("$demoProfile\Roaming\Arke-Q\settings.json", $settings)

function Tab([string]$Path, [int]$Quadrant = 0, [bool]$Preview = $true) {
    @{ panes = @($Path); quadrant = $Quadrant; quad_active = $true; preview = @($Preview) }
}
$session = switch ($Scenario) {
    'quad-qdir' {
        @{ session_windows = @(@{
            tabs = @(
                (Tab $studio 0), (Tab (Join-Path $studio 'Photos') 1 $false),
                (Tab (Join-Path $studio 'Projects\website') 2 $false),
                (Tab (Join-Path $studio 'Documents') 3 $false))
            active = 0; pane_layout = 'quad_grid'; quad_active_quadrant = 0
            pane_names = @('Studio', 'Photos', 'Website', 'Documents')
            pane_colors = @('grad:#F2A65A:#D97BA8:diag', 'grad:#5E8FD0:#7ED6E8:diag',
                            'grad:#5FA84F:#B8E986:diag', 'grad:#8A6FD0:#BD93F9:diag')
        }) }
    }
    'photos' { @{ session_windows = @(@{ tabs = @((Tab (Join-Path $studio 'Photos') 0 $false)); active = 0; pane_layout = 'classic_single' }) } }
    default  { @{ session_windows = @(@{ tabs = @((Tab $studio)); active = 0; pane_layout = 'classic_single' }) } }
}
[IO.File]::WriteAllText("$demoProfile\Roaming\Arke-Q\session.json", ($session | ConvertTo-Json -Depth 6))

# ---------- Win32 helpers ----------
Add-Type @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public static class ShotWin32 {
    [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr ctx);
    [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int ht, bool repaint);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    public delegate bool EnumProc(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    public static List<IntPtr> WindowsOf(uint pid) {
        var list = new List<IntPtr>();
        EnumWindows((h, l) => {
            uint p; GetWindowThreadProcessId(h, out p);
            if (p == pid && IsWindowVisible(h)) list.Add(h);
            return true;
        }, IntPtr.Zero);
        return list;
    }
}
'@
[ShotWin32]::SetProcessDpiAwarenessContext([IntPtr](-4)) | Out-Null

function Capture-Window([IntPtr]$Hwnd) {
    $rect = New-Object ShotWin32+RECT
    [ShotWin32]::GetWindowRect($Hwnd, [ref]$rect) | Out-Null
    $w = $rect.Right - $rect.Left; $h = $rect.Bottom - $rect.Top
    if ($w -le 0 -or $h -le 0) { return $null }
    $bmp = [Drawing.Bitmap]::new($w, $h)
    $gfx = [Drawing.Graphics]::FromImage($bmp)
    $dc = $gfx.GetHdc()
    $ok = [ShotWin32]::PrintWindow($Hwnd, $dc, 2)  # PW_RENDERFULLCONTENT
    $gfx.ReleaseHdc($dc); $gfx.Dispose()
    if (-not $ok) { $bmp.Dispose(); return $null }
    @{ Bitmap = $bmp; Rect = $rect }
}

# Composite: gradient backdrop + shadow + rounded corners (upstream look).
function Save-Composited($Main, $Popups, [string]$Path, [bool]$Hero) {
    if ($Raw) {
        $g = [Drawing.Graphics]::FromImage($Main.Bitmap)
        foreach ($p in $Popups) {
            $g.DrawImage($p.Bitmap, $p.Rect.Left - $Main.Rect.Left, $p.Rect.Top - $Main.Rect.Top)
        }
        $g.Dispose(); $Main.Bitmap.Save($Path, [Drawing.Imaging.ImageFormat]::Png); return
    }
    $canvasW = if ($Hero) { 1800 } else { 1760 }
    $canvasH = if ($Hero) { 1080 } else { 1120 }
    $canvas = [Drawing.Bitmap]::new($canvasW, $canvasH)
    $g = [Drawing.Graphics]::FromImage($canvas)
    $g.SmoothingMode = 'AntiAlias'; $g.InterpolationMode = 'HighQualityBicubic'
    $top = if ($Theme -eq 'Dark') { '#3A3F52' } else { '#F6D9B8' }
    $bottom = if ($Theme -eq 'Dark') { '#1E2233' } else { '#E8A87C' }
    $bg = [Drawing.Drawing2D.LinearGradientBrush]::new(
        [Drawing.Rectangle]::new(0, 0, $canvasW, $canvasH),
        [Drawing.ColorTranslator]::FromHtml($top),
        [Drawing.ColorTranslator]::FromHtml($bottom), 45)
    $g.FillRectangle($bg, 0, 0, $canvasW, $canvasH)
    $winW = $Main.Bitmap.Width; $winH = $Main.Bitmap.Height
    $x = [int](($canvasW - $winW) / 2); $y = [int](($canvasH - $winH) / 2)
    # shadow: layered translucent rounded rects
    foreach ($i in 12..1) {
        $alpha = [int](90 * (1 - $i / 13))
        $shadow = [Drawing.SolidBrush]::new([Drawing.Color]::FromArgb($alpha, 60, 30, 10))
        $r = 14 + $i
        $shadowPath = [Drawing.Drawing2D.GraphicsPath]::new()
        $rect = [Drawing.Rectangle]::new($x - $i, $y - $i + 10, $winW + 2 * $i, $winH + 2 * $i)
        $shadowPath.AddArc($rect.X, $rect.Y, $r, $r, 180, 90)
        $shadowPath.AddArc($rect.Right - $r, $rect.Y, $r, $r, 270, 90)
        $shadowPath.AddArc($rect.Right - $r, $rect.Bottom - $r, $r, $r, 0, 90)
        $shadowPath.AddArc($rect.X, $rect.Bottom - $r, $r, $r, 90, 90)
        $shadowPath.CloseFigure(); $g.FillPath($shadow, $shadowPath); $shadowPath.Dispose()
    }
    # window with rounded corners via clip
    $clipPath = [Drawing.Drawing2D.GraphicsPath]::new()
    $cr = 14
    $wr = [Drawing.Rectangle]::new($x, $y, $winW, $winH)
    $clipPath.AddArc($wr.X, $wr.Y, $cr, $cr, 180, 90)
    $clipPath.AddArc($wr.Right - $cr, $wr.Y, $cr, $cr, 270, 90)
    $clipPath.AddArc($wr.Right - $cr, $wr.Bottom - $cr, $cr, $cr, 0, 90)
    $clipPath.AddArc($wr.X, $wr.Bottom - $cr, $cr, $cr, 90, 90)
    $clipPath.CloseFigure()
    $g.SetClip($clipPath)
    $g.DrawImage($Main.Bitmap, $x, $y)
    $g.ResetClip(); $clipPath.Dispose()
    foreach ($p in $Popups) {
        $g.DrawImage($p.Bitmap, $x + ($p.Rect.Left - $Main.Rect.Left), $y + ($p.Rect.Top - $Main.Rect.Top))
    }
    if ($Scenario -eq 'quad-qdir') {
        # Q-Dir feature mapping: label chips on each quadrant.
        $labels = @('1  Per-pane tabs', '2  Pane colors + names', '3  Layouts + presets', '4  Preview per pane')
        $font = [Drawing.Font]::new('Segoe UI', 26, [Drawing.FontStyle]::Bold)
        $pos = @(@(0.02, 0.04), @(0.52, 0.04), @(0.02, 0.54), @(0.52, 0.54))
        for ($i = 0; $i -lt 4; $i++) {
            $lx = $x + [int]($winW * $pos[$i][0]); $ly = $y + [int]($winH * $pos[$i][1])
            $size = $g.MeasureString($labels[$i], $font)
            $chip = [Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(215, 30, 30, 40))
            $g.FillRectangle($chip, $lx, $ly, $size.Width + 28, $size.Height + 16)
            $g.DrawString($labels[$i], $font, [Drawing.Brushes]::White, $lx + 14, $ly + 8)
        }
        $font.Dispose()
    }
    $g.Dispose()
    $canvas.Save($Path, [Drawing.Imaging.ImageFormat]::Png)
    $canvas.Dispose()
}

# ---------- launch ----------
$psi = [Diagnostics.ProcessStartInfo]::new()
$psi.FileName = $Exe
$psi.Arguments = '--new-window --no-resident'
$psi.UseShellExecute = $false
$psi.EnvironmentVariables['APPDATA'] = "$demoProfile\Roaming"
$psi.EnvironmentVariables['LOCALAPPDATA'] = "$demoProfile\Local"
$psi.EnvironmentVariables['USERPROFILE'] = "$demoProfile\Home"
$psi.EnvironmentVariables['HOME'] = "$demoProfile\Home"
$proc = [Diagnostics.Process]::Start($psi)

try {
    $deadline = (Get-Date).AddSeconds(30)
    while ($proc.MainWindowHandle -eq 0 -and (Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 250; $proc.Refresh()
    }
    $hwnd = $proc.MainWindowHandle
    if ($hwnd -eq 0) { throw 'Main window did not appear within 30s.' }
    Start-Sleep -Seconds $WaitSeconds

    $hero = ($Scenario -eq 'hero')
    $winW = if ($hero) { 1440 } else { 1560 }
    $winH = if ($hero) { 900 } else { 960 }
    [ShotWin32]::ShowWindow($hwnd, 9) | Out-Null
    [ShotWin32]::MoveWindow($hwnd, 40, 40, $winW, $winH, $true) | Out-Null
    [ShotWin32]::SetForegroundWindow($hwnd) | Out-Null
    Start-Sleep -Milliseconds 1000

    function Send-Keys([string]$Keys, [int]$PauseMs = 700) {
        [Windows.Forms.SendKeys]::SendWait($Keys); Start-Sleep -Milliseconds $PauseMs
    }
    switch ($Scenario) {
        'hero' {
            # Select Cover photo.png: folders first (6), then Budget/Campaign/
            # Contract, Cover is 10th row. Home + 9x Down (name sort).
            Send-Keys '{HOME}' 400
            1..9 | ForEach-Object { Send-Keys '{DOWN}' 120 }
            Start-Sleep -Milliseconds 900   # preview loads
            Send-Keys '+{F10}' 1200          # context menu
        }
        'photos' { Send-Keys '^+9' 1500 }   # view_photos Ctrl+Shift+9
        'settings' { Send-Keys '^,' 1500 }
        'batch-rename' { Send-Keys '^a' 400; Send-Keys '{F2}' 1500 }
        default { }
    }
    Start-Sleep -Milliseconds 700

    $main = Capture-Window $hwnd
    if (-not $main) { throw 'PrintWindow failed for main window.' }
    $popups = @()
    foreach ($h in [ShotWin32]::WindowsOf([uint32]$proc.Id)) {
        if ($h -eq $hwnd) { continue }
        $cap = Capture-Window $h
        if ($cap -and $cap.Bitmap.Width -gt 80 -and $cap.Bitmap.Height -gt 40) { $popups += $cap }
    }

    New-Item -ItemType Directory -Force $Out | Out-Null
    $suffix = if ($Theme -eq 'Dark') { '-dark' } else { '' }
    $name = switch ($Scenario) {
        'hero' { "hero$suffix.png" } 'photos' { "photos$suffix.png" }
        'settings' { "themes$suffix.png" } 'quad-qdir' { "quad-qdir$suffix.png" }
        'batch-rename' { "batch-rename$suffix.png" } default { "$Scenario$suffix.png" }
    }
    $png = Join-Path $Out $name
    Save-Composited $main $popups $png $hero
    Write-Host "Saved $png (window $($main.Bitmap.Width)x$($main.Bitmap.Height), $($popups.Count) popup(s))"
}
finally {
    if (-not $KeepOpen -and -not $proc.HasExited) {
        if ($proc.MainWindowHandle -ne 0) {
            [ShotWin32]::PostMessage($proc.MainWindowHandle, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
            if (-not $proc.WaitForExit(5000)) { $proc.Kill() }
        } else { $proc.Kill() }
    }
}

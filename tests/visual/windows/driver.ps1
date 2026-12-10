<#
.SYNOPSIS
Windows side-by-side driver (work item 373): screenshots one CasparCG client,
C++ or Rust, in every scene of scenes.txt under each theme.

.DESCRIPTION
For each theme, the client starts on a fresh copy of the fixture database
(seed.py points it at oracle/smoke/fake_server.py and sets the theme), opens
the smoke rundown, and its window is placed at the screen's top-left with
the original form's 1460x950 inside, times the scale. Then each scene runs:
menus and entries are found by name with UI Automation and clicked, keys are
sent with keybd_event, and the screen under the window's frame is grabbed
(title bar, border, open menus and dialogs included). Escape closes what the
scene opened.

-Scale is the scale the clients draw at. -ScaleMode display means Windows
itself is at that scale (set-display.ps1 set it; both clients follow the
monitor's DPI, as on nick's PC). toolkit means the display stays at 100 %
and each toolkit is told: QT_SCALE_FACTOR for the C++ client, the same
variable for the Rust client (caspar_ui honours it, as Qt does).

Run with Windows PowerShell 5.1 (UI Automation lives in .NET Framework).
#>
param(
    [Parameter(Mandatory)] [string] $Exe,
    [Parameter(Mandatory)] [ValidateSet("cpp", "rust")] [string] $Kind,
    [Parameter(Mandatory)] [string] $Out,
    [int] $Scale = 100,
    [ValidateSet("display", "toolkit")] [string] $ScaleMode = "display",
    [string[]] $Themes = @("Flat", "Curve", "Light"),
    [string[]] $Only = @(),
    [double] $Settle = 8
)
$ErrorActionPreference = "Stop"
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$root = Resolve-Path (Join-Path $here "..\..\..")
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing
if (-not ("CasparDriver" -as [type])) {
    Add-Type -Path (Join-Path $here "Driver.cs") -ReferencedAssemblies System.Drawing
}
[CasparDriver]::Aware()

$python = if ($env:PYTHON) { $env:PYTHON } else { "python" }
$width, $height = 1460, 950
$factor = $Scale / 100.0
New-Item -ItemType Directory -Force $Out | Out-Null
$work = Join-Path ([IO.Path]::GetTempPath()) ("caspar-sbs-" + [guid]::NewGuid().ToString("N").Substring(0, 8))
$home_ = Join-Path $work "home"
New-Item -ItemType Directory -Force $home_ | Out-Null
$db = Join-Path $work "Database.s3db"
$rundown = Join-Path $work "smoke.xml"
Copy-Item (Join-Path $root "crates\caspar-e2e\tests\fixtures\smoke.xml") $rundown

function Free-Port {
    $l = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, 0)
    $l.Start(); $p = $l.LocalEndpoint.Port; $l.Stop(); return $p
}

function Start-Client([string[]] $arguments, [string] $log) {
    $psi = [Diagnostics.ProcessStartInfo]::new($Exe)
    $psi.Arguments = ($arguments | ForEach-Object { '"' + $_ + '"' }) -join " "
    $psi.UseShellExecute = $false
    $psi.WorkingDirectory = Split-Path $Exe
    $psi.EnvironmentVariables["USERPROFILE"] = $home_
    $psi.EnvironmentVariables["HOME"] = $home_
    # The Rust client takes its home from the profile, not USERPROFILE.
    $psi.EnvironmentVariables["CASPAR_TEST_HOME"] = $home_
    $psi.EnvironmentVariables["TZ"] = "UTC"
    if ($ScaleMode -eq "toolkit" -and $Scale -ne 100) {
        $psi.EnvironmentVariables["QT_SCALE_FACTOR"] = "$factor"
        $psi.EnvironmentVariables["QT_ENABLE_HIGHDPI_SCALING"] = "0"
    } else {
        # Qt follows the monitor's DPI by itself (Qt 6, PerMonitorV2).
        $psi.EnvironmentVariables.Remove("QT_SCALE_FACTOR")
    }
    $psi.RedirectStandardOutput = $false
    $p = [Diagnostics.Process]::Start($psi)
    return $p
}

# The client's main window: a top-level window of the process whose name is
# the main window title ("CasparCG Client v..."), not the splash screen.
function Find-Window($proc, [int] $timeout = 90) {
    $deadline = (Get-Date).AddSeconds($timeout)
    $cond = [Windows.Automation.PropertyCondition]::new(
        [Windows.Automation.AutomationElement]::ProcessIdProperty, $proc.Id)
    while ((Get-Date) -lt $deadline) {
        if ($proc.HasExited) { throw "the client exited with $($proc.ExitCode) before its window showed" }
        $wins = [Windows.Automation.AutomationElement]::RootElement.FindAll(
            [Windows.Automation.TreeScope]::Children, $cond)
        foreach ($w in $wins) {
            if ($w.Current.Name -like "CasparCG Client v*") { return $w }
        }
        Start-Sleep -Milliseconds 500
    }
    Show-Windows $proc
    $s = [CasparDriver]::Screen()
    [CasparDriver]::Shot(0, 0, $s[0], $s[1], (Join-Path $Out "no-window-$($proc.Id).png"))
    throw "no window named 'CasparCG Client v...' from process $($proc.Id)"
}

# The first element named $name anywhere in the process's windows (Qt puts
# an open menu in a window of its own, egui inside the main window).
function Find-Named($proc, [string] $name, [int] $timeout = 6) {
    $deadline = (Get-Date).AddSeconds($timeout)
    $byPid = [Windows.Automation.PropertyCondition]::new(
        [Windows.Automation.AutomationElement]::ProcessIdProperty, $proc.Id)
    $byName = [Windows.Automation.PropertyCondition]::new(
        [Windows.Automation.AutomationElement]::NameProperty, $name)
    while ((Get-Date) -lt $deadline) {
        $wins = [Windows.Automation.AutomationElement]::RootElement.FindAll(
            [Windows.Automation.TreeScope]::Children, $byPid)
        foreach ($w in $wins) {
            $hit = $w.FindFirst([Windows.Automation.TreeScope]::Descendants, $byName)
            if ($hit -and -not $hit.Current.BoundingRectangle.IsEmpty) { return $hit }
        }
        Start-Sleep -Milliseconds 300
    }
    return $null
}

function Click-Element($el) {
    $r = $el.Current.BoundingRectangle
    [CasparDriver]::Click([int]($r.X + $r.Width / 2), [int]($r.Y + $r.Height / 2))
}

$vk = @{ Ctrl = 0x11; Shift = 0x10; Alt = 0x12; Comma = 0xBC; Escape = 0x1B; Enter = 0x0D; Tab = 0x09 }
function Send-Keys([string] $spec) {
    $codes = foreach ($k in $spec -split "\+") {
        if ($vk.ContainsKey($k)) { $vk[$k] }
        elseif ($k -match "^F(\d+)$") { 0x6F + [int]$Matches[1] }
        elseif ($k.Length -eq 1) { [int][char]$k.ToUpper() }
        else { throw "unknown key $k" }
    }
    [CasparDriver]::Keys([byte[]]$codes)
}

# A start that was killed leaves starting/running markers behind, and the
# next start would ask for a safe start. The C++ client keeps them under the
# profile Windows gives the process (Qt's QDir::homePath asks the token, not
# USERPROFILE), the Rust one under USERPROFILE: clear both.
function Clear-Markers {
    foreach ($h in $home_, [Environment]::GetFolderPath("UserProfile")) {
        foreach ($marker in "starting.marker", "running.marker") {
            Remove-Item -Force -ErrorAction SilentlyContinue (Join-Path $h ".CasparCG\Client\$marker")
        }
    }
}

function Stop-Client($proc) {
    if (-not $proc.HasExited) { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue }
    $proc.WaitForExit(30000) | Out-Null
    Clear-Markers
}

# What the process has on screen, for the log when its main window is missing.
function Show-Windows($proc) {
    $cond = [Windows.Automation.PropertyCondition]::new(
        [Windows.Automation.AutomationElement]::ProcessIdProperty, $proc.Id)
    foreach ($w in [Windows.Automation.AutomationElement]::RootElement.FindAll(
            [Windows.Automation.TreeScope]::Children, $cond)) {
        Write-Host "  window '$($w.Current.Name)' $($w.Current.BoundingRectangle)"
    }
}

function Read-Scenes {
    Get-Content (Join-Path $here "scenes.txt") | ForEach-Object {
        $line = ($_ -split "#", 2)[0].Trim()
        if ($line) {
            $scene = @{ name = $null; menu = $null; item = $null; keys = $null }
            # name, then key=value pairs; a value runs to the next key=.
            $m = [regex]::Matches($line, "(?:^|\s)(menu|item|keys)=(.*?)(?=\s+(?:menu|item|keys)=|$)")
            $scene.name = ($line -split "\s+", 2)[0]
            foreach ($x in $m) { $scene[$x.Groups[1].Value] = $x.Groups[2].Value }
            [pscustomobject]$scene
        }
    }
}

$port = Free-Port
$server = Start-Process $python -ArgumentList @((Join-Path $root "oracle\smoke\fake_server.py"), $port, (Join-Path $work "server.log")) -PassThru -WindowStyle Hidden
Start-Sleep -Seconds 1
$summary = @()
try {
    # A first start makes the database (both clients create the schema).
    $first = Start-Client @("--sqlitepath", $db) (Join-Path $Out "first.log")
    $null = Find-Window $first
    Start-Sleep -Seconds 3
    Stop-Client $first

    foreach ($theme in $Themes) {
        Clear-Markers
        & $python (Join-Path $here "seed.py") $db $port "Theme=$theme" "HideWhatsNew=true" "StartFullscreen=false"
        if ($LASTEXITCODE) { throw "seed.py failed" }
        $proc = Start-Client @("--sqlitepath", $db, "--rundown", $rundown) $null
        try {
            $win = Find-Window $proc
            $hwnd = [IntPtr]$win.Current.NativeWindowHandle
            # The original form's size times the scale, cut to what fits the
            # screen with the frame (a hosted runner's display stops at
            # 1920x1080; nick's 3840x2400 at 250 % fits it whole).
            $screen = [CasparDriver]::Screen()
            $w = [Math]::Min([int]($width * $factor), $screen[0] - [int](16 * $factor))
            $h = [Math]::Min([int]($height * $factor), $screen[1] - [int](48 * $factor))
            $null = [CasparDriver]::Place($hwnd, 0, 0, $w, $h)
            Start-Sleep -Seconds $Settle
            $null = [CasparDriver]::Place($hwnd, 0, 0, $w, $h)
            Start-Sleep -Seconds 1
            $client = [CasparDriver]::Client($hwnd)
            # Park the pointer on the empty part of the rundown (no hover).
            [CasparDriver]::Move($client[0] + [Math]::Min([int](740 * $factor), $client[2] - 20),
                $client[1] + [Math]::Min([int](700 * $factor), $client[3] - 20))
            foreach ($scene in Read-Scenes) {
                $name = "$theme-$($scene.name)"
                if ($Only.Count -and $Only -notcontains $name -and $Only -notcontains $scene.name) { continue }
                $note = ""
                if ($scene.menu) {
                    $el = Find-Named $proc $scene.menu
                    if ($el) { Click-Element $el } else { $note += "menu '$($scene.menu)' not found by name; " }
                    Start-Sleep -Milliseconds 1200
                }
                if ($scene.item) {
                    $el = Find-Named $proc $scene.item
                    if ($el) { Click-Element $el } else { $note += "entry '$($scene.item)' not found by name; " }
                    Start-Sleep -Milliseconds 2000
                }
                if ($scene.keys) {
                    Send-Keys $scene.keys
                    Start-Sleep -Milliseconds 2000
                }
                $f = [CasparDriver]::Frame($hwnd)
                $png = Join-Path $Out "$name.png"
                [CasparDriver]::Shot($f[0], $f[1], $f[2] - $f[0], $f[3] - $f[1], $png)
                # How much of the window the scene changed (0 for a menu that
                # did not open).
                $base = Join-Path $Out "$theme-window.png"
                $changed = if ((Test-Path $base) -and $scene.name -ne "window") {
                    [Math]::Round(100 * [CasparDriver]::Changed($base, $png), 1) } else { 0 }
                $summary += [pscustomobject]@{ scene = $name; width = $f[2] - $f[0]; height = $f[3] - $f[1]; dpi = $client[4]; changed = $changed; note = $note }
                Write-Host "$name $($f[2] - $f[0])x$($f[3] - $f[1]) dpi $($client[4]) changed $changed % $note"
                if ($scene.name -ne "window") {
                    Send-Keys "Escape"; Start-Sleep -Milliseconds 400
                    Send-Keys "Escape"; Start-Sleep -Milliseconds 600
                }
            }
        } finally {
            Stop-Client $proc
        }
    }
} finally {
    if ($server -and -not $server.HasExited) { Stop-Process -Id $server.Id -Force }
    $summary | ConvertTo-Json | Set-Content (Join-Path $Out "scenes.json") -Encoding UTF8
    Get-ChildItem $home_ -Recurse -Filter *.log -ErrorAction SilentlyContinue |
        ForEach-Object { Copy-Item $_.FullName (Join-Path $Out ("log-" + $_.Name)) -ErrorAction SilentlyContinue }
    Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $work
}

<#
.SYNOPSIS
Sets the primary display for the side-by-side run: a resolution big enough
for the client's window at the scale, then the scale itself, the way
Settings > Display does (no sign-out). Prints what the display offers and
what it ended at, and writes scale-mode=display|toolkit to $env:GITHUB_OUTPUT
(display when Windows took the scale, toolkit when it did not, so the run
falls back to each toolkit's scale factor).

    set-display.ps1 -Scale 250 [-Width 3840 -Height 2400]

3840x2400 at 250 % is nick's screen (display-changes notes).
#>
param([int] $Scale = 100, [int] $Width = 3840, [int] $Height = 2400)
$ErrorActionPreference = "Stop"
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
Add-Type -AssemblyName System.Drawing
if (-not ("CasparDriver" -as [type])) { Add-Type -Path (Join-Path $here "Driver.cs") -ReferencedAssemblies System.Drawing }

$modes = [CasparDriver]::Modes()
Write-Host "display modes: $($modes -join ', ')"
$before = [CasparDriver]::Screen()
Write-Host "screen before: $($before[0])x$($before[1]), scale $(([CasparDriver]::GetScale()) -join '/') (current/min/max/recommended)"

# The biggest offered mode no larger than asked, if the asked one is not there.
$want = "${Width}x${Height}"
if ($modes -notcontains $want) {
    $best = $modes | ForEach-Object { $w, $h = $_ -split "x"; [pscustomobject]@{ w = [int]$w; h = [int]$h } } |
        Where-Object { $_.w -le $Width -and $_.h -le $Height } | Sort-Object { $_.w * $_.h } -Descending | Select-Object -First 1
    if ($best) { $Width, $Height = $best.w, $best.h }
}
$r = [CasparDriver]::SetResolution($Width, $Height)
Start-Sleep -Seconds 2
$s = [CasparDriver]::Screen()
Write-Host "set ${Width}x${Height}: $r; screen now $($s[0])x$($s[1])"

$mode = "display"
if ($Scale -ne 100) {
    $r = [CasparDriver]::SetScale($Scale)
    Start-Sleep -Seconds 3
    $got = [CasparDriver]::GetScale()
    Write-Host "set scale ${Scale}: $r; scale now $($got -join '/')"
    if (-not $got -or $got[0] -ne $Scale) { $mode = "toolkit" }
}
$s = [CasparDriver]::Screen()
Write-Host "scale mode: $mode, screen $($s[0])x$($s[1])"
if ($env:GITHUB_OUTPUT) {
    "scale-mode=$mode" >> $env:GITHUB_OUTPUT
    "screen=$($s[0])x$($s[1])" >> $env:GITHUB_OUTPUT
}

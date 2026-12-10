# Put CasparCG Template Push into the client's Windows package folder, beside
# casparcg-client.exe, under the C++ target's OUTPUT_NAME:
#
#   <folder>\CasparCG Template Push.exe
#
# Called by packaging/windows/package.ps1 when -PushExe is given, before it
# zips the folder. Signs it with the same hook as the client exe. The exe is a
# GUI-subsystem program, as qt_add_executable(templatepush WIN32 ...) made it
# (#![windows_subsystem = "windows"] in crates/caspar-push/src/main.rs), and,
# like the C++ one, carries no icon or version resource.
[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string] $Exe,
    [Parameter(Mandatory)] [string] $Folder
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path $Exe -PathType Leaf)) { throw "No Template Push executable at '$Exe'. Build caspar-push first." }

$staged = Join-Path $Folder "CasparCG Template Push.exe"
Copy-Item $Exe $staged
& (Join-Path $PSScriptRoot "..\windows\sign.ps1") -Path $staged

# A console-subsystem exe would open a black window beside the tool. The PE
# optional header's Subsystem field is 2 for GUI, 3 for console.
$bytes = [System.IO.File]::ReadAllBytes($staged)
$pe = [BitConverter]::ToInt32($bytes, 0x3C)
$subsystem = [BitConverter]::ToUInt16($bytes, $pe + 24 + 68)
if ($subsystem -ne 2) { throw "CasparCG Template Push.exe has subsystem $subsystem, not 2 (GUI)." }

Write-Host "  push   CasparCG Template Push.exe"

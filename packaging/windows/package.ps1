# Package a release build of the client for Windows (work item 34).
#
#   pwsh packaging/windows/package.ps1 -Version v2.3.1-321 `
#        -Exe target/release/caspar-client.exe -Pdb target/release/caspar_client.pdb -OutDir dist
#
# Writes into -OutDir what the C++ client's tools/publish-build.ps1 publishes for
# Windows, under the same names, so a C++ client finds and installs it:
#
#   casparcg-client-v<version>-windows.zip   one folder inside, casparcg-client-v<version>,
#                                            holding casparcg-client.exe. Install and Restart
#                                            (build 210 on) and install-update.cmd both look
#                                            for exactly that: one folder, the exe in it.
#   casparcg-client-v<version>-symbols.zip   the .pdb, for reading crash dumps. No "windows"
#                                            in the name: clients up to build 293 take the
#                                            first asset with "windows" and ".zip" in it.
#   install-update.cmd                       the standalone updater for clients older than 210.
#
# SHA256SUMS.txt is written by release.yml over every platform's assets at once.
#
# Signing, when configured (see packaging/README.md), happens to the exe before it
# is zipped, so the exe inside the package is the signed one.
[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string] $Version,
    [Parameter(Mandatory)] [string] $Exe,
    [string] $Pdb = "",
    [string] $OutDir = "dist"
)

$ErrorActionPreference = "Stop"

function Fail($message) {
    Write-Host "  ! $message" -ForegroundColor Red
    exit 1
}

# ---- the version ------------------------------------------------------------
#
# The same rules as packaging/version.sh: three dotted numbers first, then only
# what a package version can carry. A mistyped tag stops here instead of
# publishing a package the updater cannot order.

$bare = $Version -replace '^v', ''
if ($bare -notmatch '^\d+\.\d+\.\d+') { Fail "version '$Version' does not start with MAJOR.MINOR.REVISION" }
if ($bare -match '[^A-Za-z0-9.+~-]') { Fail "version '$Version' has characters a package version cannot carry" }
$tag = "v$bare"
$shortVersion = [regex]::Match($bare, '^\d+\.\d+\.\d+').Value

$assetName = "casparcg-client-$tag-windows.zip"
$symbolsName = "casparcg-client-$tag-symbols.zip"

if (-not (Test-Path $Exe -PathType Leaf)) { Fail "No executable at '$Exe'. Build first." }
if ($Pdb -ne "" -and -not (Test-Path $Pdb -PathType Leaf)) { Fail "No .pdb at '$Pdb'." }

Write-Host "  tag    $tag"
Write-Host "  asset  $assetName"

New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
$OutDir = (Resolve-Path $OutDir).Path
$staging = Join-Path ([System.IO.Path]::GetTempPath()) "casparcg-package-$PID"
$inner = Join-Path $staging "casparcg-client-$tag"
if (Test-Path $staging) { Remove-Item $staging -Recurse -Force }
New-Item -ItemType Directory -Path $inner -Force | Out-Null

try {
    # ---- the folder ---------------------------------------------------------
    #
    # The executable keeps the C++ client's name: install-update.cmd, the
    # updater's apply-update.cmd and every shortcut on a venue machine point at
    # casparcg-client.exe.
    $staged = Join-Path $inner "casparcg-client.exe"
    Copy-Item $Exe $staged

    # ---- signing hook -------------------------------------------------------

    & (Join-Path $PSScriptRoot "sign.ps1") -Path $staged

    # ---- does it start ------------------------------------------------------
    #
    # --version prints "CasparCG Client 2.3.1" and exits before any window. A
    # build missing a DLL, or one compiled from another version, fails here
    # rather than on a venue machine.
    $outFile = Join-Path $staging "version.txt"
    $errFile = Join-Path $staging "version-err.txt"
    $process = Start-Process -FilePath $staged -ArgumentList "--version" -NoNewWindow -Wait -PassThru `
        -RedirectStandardOutput $outFile -RedirectStandardError $errFile
    $said = (Get-Content $outFile -Raw)
    if ($null -eq $said) { $said = "" }
    $said = $said.Trim()
    if ($process.ExitCode -ne 0) { Fail "casparcg-client.exe --version exited with $($process.ExitCode): $said $(Get-Content $errFile -Raw)" }
    if ($said -ne "CasparCG Client $shortVersion") {
        Fail "casparcg-client.exe calls itself '$said', but the tag says $shortVersion."
    }
    Remove-Item $outFile, $errFile
    Write-Host "  runs   $said"

    # ---- the package --------------------------------------------------------

    $zipPath = Join-Path $OutDir $assetName
    if (Test-Path $zipPath) { Remove-Item $zipPath }
    $sevenZip = (Get-Command 7z -ErrorAction SilentlyContinue).Source
    if (-not $sevenZip -and (Test-Path "C:\Program Files\7-Zip\7z.exe")) { $sevenZip = "C:\Program Files\7-Zip\7z.exe" }
    if ($sevenZip) {
        & $sevenZip a -tzip -mx=5 $zipPath $inner | Out-Null
        if ($LASTEXITCODE -ne 0) { Fail "7-Zip failed with $LASTEXITCODE" }
    } else {
        Compress-Archive -Path $inner -DestinationPath $zipPath -CompressionLevel Optimal
    }

    # Read it back the way the updaters will: unpack, expect exactly one folder,
    # expect casparcg-client.exe in it.
    $check = Join-Path $staging "check"
    Expand-Archive -LiteralPath $zipPath -DestinationPath $check
    $top = @(Get-ChildItem $check)
    if ($top.Count -ne 1 -or -not $top[0].PSIsContainer) { Fail "$assetName does not hold exactly one folder." }
    if (-not (Test-Path (Join-Path $top[0].FullName "casparcg-client.exe"))) { Fail "$assetName has no casparcg-client.exe in its folder." }

    $sizeMb = [math]::Round((Get-Item $zipPath).Length / 1MB, 1)
    Write-Host "  $assetName  $sizeMb MB"

    # ---- symbols ------------------------------------------------------------
    #
    # Under the name the linker gave it (caspar_client.pdb): the exe records that
    # name, and a debugger looks for it.
    if ($Pdb -ne "") {
        $symbolsPath = Join-Path $OutDir $symbolsName
        if (Test-Path $symbolsPath) { Remove-Item $symbolsPath }
        Compress-Archive -Path $Pdb -DestinationPath $symbolsPath -CompressionLevel Optimal
        $symbolsMb = [math]::Round((Get-Item $symbolsPath).Length / 1MB, 1)
        Write-Host "  $symbolsName  $symbolsMb MB"
    }

    # ---- the standalone updater -------------------------------------------

    Copy-Item (Join-Path $PSScriptRoot "install-update.cmd") (Join-Path $OutDir "install-update.cmd") -Force
    Write-Host "  install-update.cmd"
} finally {
    if (Test-Path $staging) { Remove-Item $staging -Recurse -Force }
}

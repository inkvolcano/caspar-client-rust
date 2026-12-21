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
#   server-php.zip                           with -Php: the relay and sheet cache (the original's
#                                            tools/php), versioned with the build because the
#                                            relay protocol moves with the client.
#
# -FFmpeg is packaging/ffmpeg/build.sh's output for windows-x86_64: ffmpeg.exe and
# ffprobe.exe go beside casparcg-client.exe, where caspar-preview looks for them,
# with FFMPEG-NOTICE.txt and the GPL text (FFMPEG-LICENSE.txt) they are shipped under.
# -PushExe puts CasparCG Template Push beside the exe, as "CasparCG Template Push.exe"
# (packaging/push/stage.ps1).
#
# -NdiDll puts Processing.NDI.Lib.x64.dll beside the exe, as src/Shell/CMakeLists.txt did
# from NDI_RUNTIME_DIR_V6, so NDI works on a machine without the NDI Runtime installed.
#
# -Notices is THIRD-PARTY-NOTICES.txt from packaging/notices/generate.sh for the
# same version; it goes beside the exe with the GPL text (LICENSE.txt). With
# -NdiDll, the NDI runtime's own Processing.NDI.Lib.Licenses.txt goes too when
# the runtime has one beside the DLL.
#
# SHA256SUMS.txt is written by release.yml over every platform's assets at once.
#
# Signing, when configured (see packaging/README.md), happens to the exe before it
# is zipped, so the exe inside the package is the signed one.
[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string] $Version,
    [Parameter(Mandatory)] [string] $Exe,
    [Parameter(Mandatory)] [string] $Notices,
    [string] $Pdb = "",
    [string] $NdiDll = "",
    [string] $FFmpeg = "",
    [string] $PushExe = "",
    [string] $Php = "",
    [string] $OutDir = "dist"
)

$ErrorActionPreference = "Stop"

function Fail($message) {
    Write-Host "  ! $message" -ForegroundColor Red
    exit 1
}

# ---- zips that come out the same every time ---------------------------------
#
# The same commit packaged twice gives the same bytes (docs/reproducible-builds.md):
# entries in ordinal name order, forward slashes, and every entry's time
# SOURCE_DATE_EPOCH (else the commit's time) instead of the file's. Neither
# Compress-Archive nor 7-Zip can be told the time, so both are gone.

$epoch = $env:SOURCE_DATE_EPOCH
if (-not $epoch) { $epoch = (& git -C (Join-Path $PSScriptRoot "..\..") log -1 --format=%ct 2>$null) }
if (-not $epoch) { $epoch = "315532800" }
# A zip's DOS time starts at 1980 and has two-second steps.
$zipTime = [DateTimeOffset]::FromUnixTimeSeconds([Math]::Max([int64]$epoch, 315532800))
$zipTime = $zipTime.AddSeconds(-($zipTime.Second % 2))
Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem

# Zip $Path (a folder, kept as the one folder inside, or a file) into $Destination.
# -Contents: a folder's files only, relative to it, with no folder entries.
function New-ReproducibleZip([string] $Path, [string] $Destination, [switch] $Contents) {
    $item = Get-Item -LiteralPath $Path -Force
    $entries = [System.Collections.Generic.List[object]]::new()
    if ($item.PSIsContainer -and $Contents) {
        $base = $item.FullName
        foreach ($f in Get-ChildItem -LiteralPath $item.FullName -Recurse -Force -File) {
            $entries.Add(@{ Name = ($f.FullName.Substring($base.Length).TrimStart('\', '/') -replace '\\', '/'); File = $f.FullName })
        }
    } elseif ($item.PSIsContainer) {
        $base = $item.Parent.FullName
        $entries.Add(@{ Name = "$($item.Name)/"; File = $null })
        foreach ($d in Get-ChildItem -LiteralPath $item.FullName -Recurse -Force -Directory) {
            $entries.Add(@{ Name = ($d.FullName.Substring($base.Length).TrimStart('\', '/') -replace '\\', '/') + "/"; File = $null })
        }
        foreach ($f in Get-ChildItem -LiteralPath $item.FullName -Recurse -Force -File) {
            $entries.Add(@{ Name = ($f.FullName.Substring($base.Length).TrimStart('\', '/') -replace '\\', '/'); File = $f.FullName })
        }
    } else {
        $entries.Add(@{ Name = $item.Name; File = $item.FullName })
    }
    $sorted = [System.Linq.Enumerable]::ToArray([System.Linq.Enumerable]::OrderBy($entries, [Func[object, string]] { param($e) $e.Name }, [StringComparer]::Ordinal))
    $archive = [System.IO.Compression.ZipFile]::Open($Destination, [System.IO.Compression.ZipArchiveMode]::Create)
    try {
        foreach ($e in $sorted) {
            # The time is set before anything is written: with PowerShell 7.7
            # (windows-2022 image of 2026-12-13) CreateEntryFromFile leaves the entry opened,
            # and setting LastWriteTime afterwards throws "Cannot modify entry
            # in Create mode after entry has been opened for writing".
            $entry = $archive.CreateEntry($e.Name, [System.IO.Compression.CompressionLevel]::Optimal)
            $entry.LastWriteTime = $zipTime
            if ($null -ne $e.File) {
                $in = [System.IO.File]::OpenRead($e.File)
                try {
                    $out = $entry.Open()
                    try { $in.CopyTo($out) } finally { $out.Dispose() }
                } finally {
                    $in.Dispose()
                }
            }
        }
    } finally {
        $archive.Dispose()
    }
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
if (-not (Test-Path $Notices -PathType Leaf)) { Fail "No notices at '$Notices'. Run packaging/notices/generate.sh first." }
if (-not ((Get-Content $Notices -TotalCount 10) -contains "CasparCG Client $tag")) { Fail "'$Notices' is not for $tag; regenerate it with packaging/notices/generate.sh." }
if ($NdiDll -ne "" -and -not (Test-Path $NdiDll -PathType Leaf)) { Fail "No NDI runtime DLL at '$NdiDll'." }
if ($FFmpeg -ne "") {
    foreach ($f in "ffmpeg.exe", "ffprobe.exe", "FFMPEG-NOTICE.txt", "FFMPEG-LICENSE.txt") {
        if (-not (Test-Path (Join-Path $FFmpeg $f) -PathType Leaf)) { Fail "No $f in '$FFmpeg' (run packaging/ffmpeg/build.sh windows-x86_64 <dir> first)." }
    }
}
if ($Php -ne "" -and -not (Test-Path $Php -PathType Container)) { Fail "No PHP folder at '$Php'." }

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
    if ($NdiDll -ne "") {
        Copy-Item $NdiDll (Join-Path $inner "Processing.NDI.Lib.x64.dll")
        $ndiLicenses = Join-Path (Split-Path $NdiDll) "Processing.NDI.Lib.Licenses.txt"
        if (Test-Path $ndiLicenses -PathType Leaf) { Copy-Item $ndiLicenses $inner }
    }
    # The GPL text and every third-party licence, as the C++ zip did not.
    Copy-Item (Join-Path $PSScriptRoot "..\..\LICENSE") (Join-Path $inner "LICENSE.txt")
    Copy-Item $Notices (Join-Path $inner "THIRD-PARTY-NOTICES.txt")

    if ($PushExe -ne "") {
        & (Join-Path $PSScriptRoot "..\push\stage.ps1") -Exe $PushExe -Folder $inner
    }

    if ($FFmpeg -ne "") {
        Copy-Item (Join-Path $FFmpeg "ffmpeg.exe") (Join-Path $inner "ffmpeg.exe")
        Copy-Item (Join-Path $FFmpeg "ffprobe.exe") (Join-Path $inner "ffprobe.exe")
        Copy-Item (Join-Path $FFmpeg "FFMPEG-NOTICE.txt") (Join-Path $inner "FFMPEG-NOTICE.txt")
        Copy-Item (Join-Path $FFmpeg "FFMPEG-LICENSE.txt") (Join-Path $inner "FFMPEG-LICENSE.txt")
        # Does it start on this machine: a build that needs a DLL Windows does
        # not have fails here rather than as a black preview at a venue.
        # The whole output first: cutting the pipeline short (Select-Object
        # -First) stops the program before it sets $LASTEXITCODE.
        $probeOut = @(& (Join-Path $inner "ffprobe.exe") -hide_banner -version 2>&1)
        $probeExit = $LASTEXITCODE
        $probe = "$($probeOut | Select-Object -First 1)"
        if ($probeExit -ne 0) { Fail "ffprobe.exe -version exited with ${probeExit}: $probe" }
        Write-Host "  ffmpeg $probe"
    } else {
        Write-Host "  note   no -FFmpeg: the package has no ffmpeg.exe, so previews need one on the PATH"
    }

    # ---- signing hook -------------------------------------------------------

    & (Join-Path $PSScriptRoot "sign.ps1") -Path $staged
    # The FFmpeg programs too: where a publisher rule (AppLocker, WDAC, Smart
    # App Control) lets the signed client run, an unsigned program it starts
    # would still be blocked.
    if ($FFmpeg -ne "") {
        & (Join-Path $PSScriptRoot "sign.ps1") -Path (Join-Path $inner "ffmpeg.exe")
        & (Join-Path $PSScriptRoot "sign.ps1") -Path (Join-Path $inner "ffprobe.exe")
    }

    # ---- does it start ------------------------------------------------------
    #
    # --version prints "CasparCG Client 2.3.1.<commit>" (Qt's showVersion of
    # MAJOR.MINOR.REVISION.BUILD_VERSION) and exits before any window. A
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
    if (-not $said.StartsWith("CasparCG Client $shortVersion.")) {
        Fail "casparcg-client.exe calls itself '$said', but the tag says $shortVersion."
    }
    Remove-Item $outFile, $errFile
    Write-Host "  runs   $said"

    # ---- the package --------------------------------------------------------

    $zipPath = Join-Path $OutDir $assetName
    if (Test-Path $zipPath) { Remove-Item $zipPath }
    New-ReproducibleZip $inner $zipPath

    # Read it back the way the updaters will: unpack, expect exactly one folder,
    # expect casparcg-client.exe in it.
    $check = Join-Path $staging "check"
    Expand-Archive -LiteralPath $zipPath -DestinationPath $check
    $top = @(Get-ChildItem $check)
    if ($top.Count -ne 1 -or -not $top[0].PSIsContainer) { Fail "$assetName does not hold exactly one folder." }
    if (-not (Test-Path (Join-Path $top[0].FullName "casparcg-client.exe"))) { Fail "$assetName has no casparcg-client.exe in its folder." }
    foreach ($f in "LICENSE.txt", "THIRD-PARTY-NOTICES.txt") {
        if (-not (Test-Path (Join-Path $top[0].FullName $f))) { Fail "$assetName has no $f beside the exe." }
    }
    if ($NdiDll -ne "" -and -not (Test-Path (Join-Path $top[0].FullName "Processing.NDI.Lib.x64.dll"))) { Fail "$assetName has no NDI runtime DLL beside the exe." }
    if ($FFmpeg -ne "") {
        foreach ($f in "ffmpeg.exe", "ffprobe.exe", "FFMPEG-NOTICE.txt") {
            if (-not (Test-Path (Join-Path $top[0].FullName $f))) { Fail "$assetName has no $f beside the exe." }
        }
    }
    if ($PushExe -ne "" -and -not (Test-Path -LiteralPath (Join-Path $top[0].FullName "CasparCG Template Push.exe"))) { Fail "$assetName has no CasparCG Template Push.exe beside the client." }
    Get-ChildItem $top[0].FullName | ForEach-Object { Write-Host "         $($_.Name)" }

    $sizeMb = [math]::Round((Get-Item $zipPath).Length / 1MB, 1)
    Write-Host "  $assetName  $sizeMb MB"

    # ---- symbols ------------------------------------------------------------
    #
    # Under the name the linker gave it (caspar_client.pdb): the exe records that
    # name, and a debugger looks for it.
    if ($Pdb -ne "") {
        $symbolsPath = Join-Path $OutDir $symbolsName
        if (Test-Path $symbolsPath) { Remove-Item $symbolsPath }
        New-ReproducibleZip $Pdb $symbolsPath
        $symbolsMb = [math]::Round((Get-Item $symbolsPath).Length / 1MB, 1)
        Write-Host "  $symbolsName  $symbolsMb MB"
    }

    # ---- the standalone updater -------------------------------------------

    Copy-Item (Join-Path $PSScriptRoot "install-update.cmd") (Join-Path $OutDir "install-update.cmd") -Force
    Write-Host "  install-update.cmd"

    # ---- the relay ----------------------------------------------------------
    #
    # Every file, the dotfiles included: .htaccess and .user.ini decide whether
    # the relay works at all, and leaving them out is the classic way to deploy
    # a broken one (publish-build.ps1). Zip entries are relative to the folder,
    # with forward slashes.
    if ($Php -ne "") {
        $phpPath = Join-Path $OutDir "server-php.zip"
        if (Test-Path $phpPath) { Remove-Item $phpPath }
        $phpRoot = (Resolve-Path $Php).Path
        $files = @(Get-ChildItem $phpRoot -Recurse -Force -File)
        if ($files.Count -gt 0) { New-ReproducibleZip $phpRoot $phpPath -Contents }
        if ($files.Count -eq 0) { Fail "$Php is empty, so a release would carry no relay." }
        Write-Host "  server-php.zip  $($files.Count) files"
    }
} finally {
    if (Test-Path $staging) { Remove-Item $staging -Recurse -Force }
}

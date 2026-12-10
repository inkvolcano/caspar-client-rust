# Qt's text rendering on a Windows PC, without Visual Studio: installs Qt
# 6.5.3 and its MinGW toolchain with aqtinstall into -Work, builds
# text_render, and draws tests/visual/text/samples.txt at 100 % (GDI: high DPI
# scaling switched off) and at the screen's own scale plus 150 % and 250 %,
# in the Flat and Light colours. The output folder has the same files as the
# `text-render-windows` CI artifact, so tests/visual/text/run.sh takes it as
# WINDOWS=<folder>. Font rendering code is the same in Qt's MinGW and MSVC
# builds (the released client is MSVC).
#
#   powershell -ExecutionPolicy Bypass -File oracle\text_render\windows.ps1 -Work C:\Users\me\Desktop\qt-text
param(
    [Parameter(Mandatory = $true)][string]$Work
)
$ErrorActionPreference = 'Stop'
$Root = (Resolve-Path "$PSScriptRoot\..\..").Path
New-Item -ItemType Directory -Force $Work | Out-Null
$Out = Join-Path $Work 'windows'
New-Item -ItemType Directory -Force $Out | Out-Null

if (-not (Test-Path "$Work\Qt\6.5.3\mingw_64\bin\Qt6Gui.dll")) {
    python -m pip install --user 'aqtinstall==3.3.*'
    python -m aqt install-qt windows desktop 6.5.3 win64_mingw -O "$Work\Qt"
    python -m aqt install-tool windows desktop tools_mingw90 -O "$Work\Qt"
    python -m aqt install-tool windows desktop tools_cmake -O "$Work\Qt"
    python -m aqt install-tool windows desktop tools_ninja -O "$Work\Qt"
}
$Qt = "$Work\Qt\6.5.3\mingw_64"
$MinGW = (Get-ChildItem "$Work\Qt\Tools" -Directory | Where-Object Name -like 'mingw*' | Select-Object -First 1).FullName
$env:PATH = "$Qt\bin;$MinGW\bin;$Work\Qt\Tools\CMake_64\bin;$Work\Qt\Tools\Ninja;$env:PATH"

cmake -S "$Root\oracle\text_render" -B "$Work\build" -G Ninja -DCMAKE_BUILD_TYPE=Release "-DCMAKE_PREFIX_PATH=$Qt"
if ($LASTEXITCODE) { throw 'cmake configure failed' }
cmake --build "$Work\build"
if ($LASTEXITCODE) { throw 'build failed' }
$Exe = "$Work\build\text_render.exe"

Add-Type -AssemblyName System.Windows.Forms
$Screen = [System.Windows.Forms.Screen]::PrimaryScreen
"screen $($Screen.Bounds.Width)x$($Screen.Bounds.Height)" | Out-File "$Out\screen.log"

[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false)
$Colours = @{ Flat = @('#2d2d2d', '#ffffff'); Light = @('#f0f0f0', '#222222') }
foreach ($scale in @('1', '1.5', '2.5')) {
    foreach ($theme in @('Flat', 'Light')) {
        Remove-Item Env:QT_SCALE_FACTOR, Env:QT_ENABLE_HIGHDPI_SCALING -ErrorAction SilentlyContinue
        if ($scale -eq '1') {
            # As on a 100 % desktop: no high DPI scaling, so GDI.
            $env:QT_ENABLE_HIGHDPI_SCALING = '0'
        } else {
            # The screen's own ratio is replaced by this one.
            $env:QT_ENABLE_HIGHDPI_SCALING = '0'
            $env:QT_SCALE_FACTOR = $scale
        }
        $stem = "$Out\qt-windows-$scale-$theme"
        # UTF-8 without a BOM, as compare.py reads it (PowerShell 5's `>`
        # writes UTF-16).
        # stderr goes to the log through cmd: PowerShell 5 with 'Stop'
        # treats a native program's stderr line as a terminating error.
        $lines = cmd /c "`"$Exe`" `"$Root\crates\caspar-ui\assets\fonts`" `"$Root\tests\visual\text\samples.txt`" `"$stem.png`" $($Colours[$theme][0]) $($Colours[$theme][1]) $scale 2>`"$stem.log`""
        if ($LASTEXITCODE) { throw "text_render failed for $scale $theme" }
        [System.IO.File]::WriteAllLines("$stem.txt", [string[]]$lines, (New-Object System.Text.UTF8Encoding($false)))
        Get-Content "$stem.log"
    }
}
Remove-Item Env:QT_SCALE_FACTOR, Env:QT_ENABLE_HIGHDPI_SCALING -ErrorAction SilentlyContinue
Write-Output "Pictures and metrics in $Out"

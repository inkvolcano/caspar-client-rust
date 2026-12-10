# The code signing hook for Windows packages. package.ps1 calls it on the exe
# before zipping it.
#
# The C++ client's releases are not signed, so neither is this one unless one of
# these is set (in CI, as repository secrets):
#
#   WINDOWS_SIGN_COMMAND       Any signing command. The file's path is appended,
#                              quoted. For a cloud signing service, an HSM or a
#                              signtool line of your own, e.g.
#                              signtool sign /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 /n "Your Name"
#
#   WINDOWS_SIGN_PFX_BASE64    A .pfx certificate, base64. Signed with signtool,
#   WINDOWS_SIGN_PFX_PASSWORD  SHA-256, timestamped by WINDOWS_SIGN_TIMESTAMP_URL
#                              (default http://timestamp.digicert.com).
#
# With neither, it says the file is unsigned and returns.
[CmdletBinding()]
param([Parameter(Mandatory)] [string] $Path)

$ErrorActionPreference = "Stop"

# Throws rather than exits, so package.ps1, which calls this, stops too.
function Fail($message) {
    throw "signing: $message"
}

function FindSigntool {
    $onPath = Get-Command signtool -ErrorAction SilentlyContinue
    if ($onPath) { return $onPath.Source }
    $kits = Join-Path ${env:ProgramFiles(x86)} "Windows Kits\10\bin"
    if (Test-Path $kits) {
        $found = Get-ChildItem $kits -Recurse -Filter signtool.exe -ErrorAction SilentlyContinue |
            Where-Object { $_.DirectoryName -like "*\x64" } |
            Sort-Object FullName -Descending |
            Select-Object -First 1
        if ($found) { return $found.FullName }
    }
    Fail "Signing is configured but signtool.exe was not found."
}

$name = Split-Path $Path -Leaf

if ($env:WINDOWS_SIGN_COMMAND) {
    Write-Host "  signing $name with WINDOWS_SIGN_COMMAND"
    & cmd /c "$env:WINDOWS_SIGN_COMMAND `"$Path`""
    if ($LASTEXITCODE -ne 0) { Fail "WINDOWS_SIGN_COMMAND failed with $LASTEXITCODE" }
} elseif ($env:WINDOWS_SIGN_PFX_BASE64) {
    $signtool = FindSigntool
    $pfx = Join-Path ([System.IO.Path]::GetTempPath()) "casparcg-sign-$PID.pfx"
    $timestamp = if ($env:WINDOWS_SIGN_TIMESTAMP_URL) { $env:WINDOWS_SIGN_TIMESTAMP_URL } else { "http://timestamp.digicert.com" }
    try {
        [System.IO.File]::WriteAllBytes($pfx, [System.Convert]::FromBase64String($env:WINDOWS_SIGN_PFX_BASE64))
        Write-Host "  signing $name with the WINDOWS_SIGN_PFX certificate"
        & $signtool sign /fd SHA256 /tr $timestamp /td SHA256 /f $pfx /p $env:WINDOWS_SIGN_PFX_PASSWORD $Path
        if ($LASTEXITCODE -ne 0) { Fail "signtool sign failed with $LASTEXITCODE" }
    } finally {
        if (Test-Path $pfx) { Remove-Item $pfx -Force }
    }
} else {
    Write-Host "  $name is not signed (no WINDOWS_SIGN_COMMAND or WINDOWS_SIGN_PFX_BASE64)"
    return
}

# Whichever way it was signed, check it.
$signature = Get-AuthenticodeSignature $Path
if ($signature.Status -ne "Valid") { Fail "$name signature is $($signature.Status): $($signature.StatusMessage)" }
Write-Host "  signed by $($signature.SignerCertificate.Subject)"

# P6 Release Gate & Authenticode Signing Script (run on DESKTOP-SHT4V9P)
param(
    [string]$ExePath = ".\target\x86_64-pc-windows-gnu\release\fadda.exe",
    [string]$CertThumbprint = ""
)

$ErrorActionPreference = "Stop"

# Ensure all Fadda data/staging goes to G: (NEVER C:)
$env:FADDA_DATA_DIR = "G:\FaddaData"

Write-Host "=== [1/3] Running --selftest ==="
& $ExePath --selftest

Write-Host "=== [2/3] Running P6 --bench Gate (median <= 1000 ms over 3 warm runs) ==="
& $ExePath --bench "C:\"

Write-Host "=== [3/3] Signing executable ==="
if ($CertThumbprint -ne "") {
    & signtool sign /sha1 $CertThumbprint /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 $ExePath
    & signtool verify /pa $ExePath
} else {
    Write-Host "No CertThumbprint supplied — skipping signtool (pass -CertThumbprint for release signing)."
}

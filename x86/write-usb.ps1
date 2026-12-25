<#
.SYNOPSIS
    Bezpieczny skrypt do zapisu obrazu blix-os.img na pendrive USB (wymaga uprawnien Administratora).
.NOTES
    Zapisuje wylacznie na dyski typu USB/Removable i wymaga recznego potwierdzenia numeru dysku.
#>
param(
    [string]$ImagePath = (Join-Path $PSScriptRoot "blix-os.img")
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path $ImagePath)) {
    Write-Host "Nie znaleziono obrazu: $ImagePath" -ForegroundColor Red
    Write-Host "Najpierw uruchom: build.bat" -ForegroundColor Yellow
    exit 1
}

$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator
)
if (-not $isAdmin) {
    Write-Host "Uruchom ten skrypt w PowerShell jako Administrator!" -ForegroundColor Red
    exit 1
}

Write-Host "`nDostepne dyski wymienne (USB):" -ForegroundColor Cyan
$usbDisks = Get-Disk | Where-Object { $_.BusType -eq "USB" -and -not $_.IsBoot -and -not $_.IsSystem }
if (-not $usbDisks) {
    Write-Host "Brak wykrytych dyskow USB (bezpiecznie pominieto dyski systemowe)." -ForegroundColor Yellow
    exit 1
}

$usbDisks | Format-Table Number, FriendlyName, @{Label="SizeGB";Expression={[math]::Round($_.Size/1GB,2)}}, BusType, PartitionStyle -AutoSize

$sel = Read-Host "Podaj NUMER dysku USB, na ktory chcesz nagrac Blix OS (wszystkie dane zostana usuniete!)"
if ($sel -notmatch '^\d+$') {
    Write-Host "Anulowano." -ForegroundColor Yellow
    exit 0
}

$diskNum = [int]$sel
$target = $usbDisks | Where-Object { $_.Number -eq $diskNum }
if (-not $target) {
    Write-Host "Dysk nr $diskNum nie jest bezpiecznym dyskiem USB. Przerwano." -ForegroundColor Red
    exit 1
}

$confirm = Read-Host "Aby potwierdzic USUNIECIE danych na '$($target.FriendlyName)' (dysk $diskNum), wpisz TAK"
if ($confirm -ne "TAK") {
    Write-Host "Anulowano." -ForegroundColor Yellow
    exit 0
}

$rawPath = "\\.\PhysicalDrive$diskNum"
$bytes = [System.IO.File]::ReadAllBytes($ImagePath)
# Pad to multiple of 512 bytes if needed
$rem = $bytes.Length % 512
if ($rem -ne 0) {
    $pad = New-Object byte[] ($bytes.Length + (512 - $rem))
    [Array]::Copy($bytes, $pad, $bytes.Length)
    $bytes = $pad
}

Write-Host "Odlaczanie woluminow dysku $diskNum..." -ForegroundColor Cyan
Get-Partition -DiskNumber $diskNum -ErrorAction SilentlyContinue | ForEach-Object {
    if ($_.DriveLetter) {
        Remove-PartitionAccessPath -DiskNumber $diskNum -PartitionNumber $_.PartitionNumber -AccessPath "$($_.DriveLetter):\" -ErrorAction SilentlyContinue
    }
}

Write-Host "Zapisywanie $($bytes.Length) bajtow na $rawPath..." -ForegroundColor Cyan
$fs = [System.IO.File]::Open($rawPath, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Write, [System.IO.FileShare]::ReadWrite)
try {
    $fs.Write($bytes, 0, $bytes.Length)
    $fs.Flush()
} finally {
    $fs.Close()
}

Write-Host "`nGotowe! Blix OS nagrany na dysk USB $diskNum." -ForegroundColor Green
Write-Host "Uruchom komputer w trybie Legacy BIOS / CSM (wylacz Secure Boot) i zbootuj z USB." -ForegroundColor White

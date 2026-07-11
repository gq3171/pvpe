# Build a portable Windows release package for PVPE.
# Usage (from repo root):
#   powershell -ExecutionPolicy Bypass -File scripts\package-release.ps1
#
# Output:
#   dist\pvpe-VERSION-windows-x64\
#   dist\pvpe-VERSION-windows-x64.zip

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
if (-not (Test-Path (Join-Path $Root "Cargo.toml"))) {
    $Root = (Get-Location).Path
}
Set-Location $Root

$Version = "0.1.0"
$m = Select-String -Path "Cargo.toml" -Pattern 'version\s*=\s*"([^"]+)"' | Select-Object -First 1
if ($m) { $Version = $m.Matches[0].Groups[1].Value }

$Name = "pvpe-$Version-windows-x64"
$DistRoot = Join-Path $Root "dist"
$OutDir = Join-Path $DistRoot $Name
$ZipPath = Join-Path $DistRoot "$Name.zip"

Write-Host "==> cargo build --release --locked"
cargo build --release --locked
if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed" }

$Exe = Join-Path $Root "target\release\pvpe.exe"
if (-not (Test-Path $Exe)) { throw "missing $Exe" }

if (Test-Path $OutDir) { Remove-Item -Recurse -Force $OutDir }
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

Write-Host "==> copy binary"
Copy-Item $Exe (Join-Path $OutDir "pvpe.exe")

Write-Host "==> copy assets (skip _dl)"
$AssetsSrc = Join-Path $Root "assets"
$AssetsDst = Join-Path $OutDir "assets"
New-Item -ItemType Directory -Force -Path $AssetsDst | Out-Null
$rc = Start-Process -FilePath "robocopy.exe" -ArgumentList @(
    "`"$AssetsSrc`"", "`"$AssetsDst`"",
    "/E", "/NFL", "/NDL", "/NJH", "/NJS", "/nc", "/ns", "/np",
    "/XD", "_dl", "adventure_girl", "p1", "p2"
) -Wait -PassThru -NoNewWindow
if ($rc.ExitCode -ge 8) { throw "robocopy failed with code $($rc.ExitCode)" }

Write-Host "==> copy docs"
if (Test-Path (Join-Path $Root "README.md")) {
    Copy-Item (Join-Path $Root "README.md") (Join-Path $OutDir "README.md")
}
if (Test-Path (Join-Path $Root "assets\CREDITS.md")) {
    Copy-Item (Join-Path $Root "assets\CREDITS.md") (Join-Path $OutDir "CREDITS.md")
}

# Use ASCII filenames only so PowerShell encoding cannot corrupt paths.
$readmeLines = @(
    "Word King  v$Version",
    "",
    "How to play:",
    "  1. Double-click  START.bat  or  pvpe.exe",
    "  2. First launch may be slow (shader/font cache); later launches are faster",
    "  3. Save data: %LOCALAPPDATA%\pvpe\",
    "",
    "English name: Word King",
    "",
    "Requirements:",
    "  - Windows 10/11 64-bit",
    "  - Optional: Chinese/English system TTS voices",
    "",
    "LAN multiplayer: host creates room, guest joins with IP:7600",
    "",
    "Third-party credits: CREDITS.md"
)
$readmeLines | Out-File -FilePath (Join-Path $OutDir "README-INSTALL.txt") -Encoding utf8

$bat = "@echo off`r`ncd /d `"%~dp0`"`r`nstart `"`" `"pvpe.exe`"`r`n"
[System.IO.File]::WriteAllText((Join-Path $OutDir "START.bat"), $bat)

$shortcutBat = @'
@echo off
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -Command "$s=(New-Object -ComObject WScript.Shell).CreateShortcut([Environment]::GetFolderPath('Desktop')+'\Word King.lnk'); $s.TargetPath='%~dp0pvpe.exe'; $s.WorkingDirectory='%~dp0'; $s.IconLocation='%~dp0assets\icon.ico'; $s.Description='Word King'; $s.Save(); Write-Host 'Desktop shortcut created.'"
pause
'@
[System.IO.File]::WriteAllText((Join-Path $OutDir "CreateDesktopShortcut.bat"), $shortcutBat)

Write-Host "==> zip"
if (Test-Path $ZipPath) { Remove-Item -Force $ZipPath }
Compress-Archive -Path $OutDir -DestinationPath $ZipPath -Force

$hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $ZipPath).Hash.ToLowerInvariant()
"$hash  $([IO.Path]::GetFileName($ZipPath))" |
    Set-Content -LiteralPath (Join-Path $DistRoot "$Name.sha256") -Encoding ascii

$exeSize = [math]::Round((Get-Item (Join-Path $OutDir "pvpe.exe")).Length / 1MB, 1)
$zipSize = [math]::Round((Get-Item $ZipPath).Length / 1MB, 1)
$folderSize = [math]::Round(((Get-ChildItem $OutDir -Recurse -File | Measure-Object Length -Sum).Sum) / 1MB, 1)

Write-Host ""
Write-Host "========================================"
Write-Host " Release package ready"
Write-Host " Folder : $OutDir  ($folderSize MB)"
Write-Host " Zip    : $ZipPath  ($zipSize MB)"
Write-Host " Binary : pvpe.exe ($exeSize MB)"
Write-Host "========================================"
Write-Host "Give parents: unzip ZIP, double-click START.bat"

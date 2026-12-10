# SPDX-License-Identifier: GPL-3.0-or-later
# Installs Alpaca for the current Windows user (%LOCALAPPDATA%\Programs\Alpaca), creates a
# Start Menu shortcut, registers audio/playlist/skin/Milkdrop/plugin file associations, and
# adds an entry to Windows Settings -> Installed Apps.

[CmdletBinding()]
param(
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA "Programs\Alpaca")
)

$ErrorActionPreference = "Stop"
$SourceDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$ExeSource = Join-Path $SourceDir "alpaca.exe"
if (-not (Test-Path $ExeSource)) {
    throw "alpaca.exe not found beside install.ps1 ($SourceDir)"
}

New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
Copy-Item -Force $ExeSource (Join-Path $InstallDir "alpaca.exe")
if (Test-Path (Join-Path $SourceDir "resources")) {
    $DestRes = Join-Path $InstallDir "resources"
    if (Test-Path $DestRes) { Remove-Item -Recurse -Force $DestRes }
    Copy-Item -Recurse -Force (Join-Path $SourceDir "resources") $DestRes
}
Get-ChildItem -Path $SourceDir -Filter "*.dll" -ErrorAction SilentlyContinue | ForEach-Object {
    Copy-Item -Force $_.FullName (Join-Path $InstallDir $_.Name)
}
if (Test-Path (Join-Path $SourceDir "uninstall.ps1")) {
    Copy-Item -Force (Join-Path $SourceDir "uninstall.ps1") (Join-Path $InstallDir "uninstall.ps1")
}

$ExePath = Join-Path $InstallDir "alpaca.exe"
$Version = (Get-Item $ExePath).VersionInfo.ProductVersion
if (-not $Version) { $Version = "0.1.0" }

# Start Menu shortcut
$StartMenu = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs"
$ShortcutPath = Join-Path $StartMenu "Alpaca.lnk"
$WshShell = New-Object -ComObject WScript.Shell
$Shortcut = $WshShell.CreateShortcut($ShortcutPath)
$Shortcut.TargetPath = $ExePath
$Shortcut.WorkingDirectory = $InstallDir
$Shortcut.IconLocation = "$ExePath,0"
$Shortcut.Description = "Alpaca Music Player"
$Shortcut.Save()

# App Paths
$AppPaths = "HKCU:\Software\Microsoft\Windows\CurrentVersion\App Paths\alpaca.exe"
New-Item -Path $AppPaths -Force | Out-Null
Set-ItemProperty -Path $AppPaths -Name "(Default)" -Value $ExePath
Set-ItemProperty -Path $AppPaths -Name "Path" -Value $InstallDir

# ProgIDs
$ProgIds = @{
    "Alpaca.Audio"    = "Alpaca Audio File"
    "Alpaca.Playlist" = "Alpaca Playlist"
    "Alpaca.Skin"     = "Winamp Skin (Alpaca)"
    "Alpaca.Milkdrop" = "Milkdrop Visualizer Preset (Alpaca)"
    "Alpaca.Plugin"   = "Alpaca DSP Plug-in"
}
foreach ($kv in $ProgIds.GetEnumerator()) {
    $base = "HKCU:\Software\Classes\$($kv.Key)"
    New-Item -Path "$base\DefaultIcon" -Force | Out-Null
    New-Item -Path "$base\shell\open\command" -Force | Out-Null
    Set-ItemProperty -Path $base -Name "(Default)" -Value $kv.Value
    Set-ItemProperty -Path "$base\DefaultIcon" -Name "(Default)" -Value "$ExePath,0"
    Set-ItemProperty -Path "$base\shell\open\command" -Name "(Default)" -Value "`"$ExePath`" `"%1`""
}

# File associations + Default Apps Capabilities
$CapKey = "HKCU:\Software\Alpaca\Capabilities"
$AssocKey = "$CapKey\FileAssociations"
New-Item -Path $AssocKey -Force | Out-Null
Set-ItemProperty -Path $CapKey -Name "ApplicationName" -Value "Alpaca"
Set-ItemProperty -Path $CapKey -Name "ApplicationDescription" -Value "Skinnable music player supporting Winamp Classic and Modern skins"

$RegApps = "HKCU:\Software\RegisteredApplications"
New-Item -Path $RegApps -Force | Out-Null
Set-ItemProperty -Path $RegApps -Name "Alpaca" -Value "Software\Alpaca\Capabilities"

$FileMap = @{
    ".mp3"  = "Alpaca.Audio"
    ".flac" = "Alpaca.Audio"
    ".ogg"  = "Alpaca.Audio"
    ".wav"  = "Alpaca.Audio"
    ".m4a"  = "Alpaca.Audio"
    ".aac"  = "Alpaca.Audio"
    ".opus" = "Alpaca.Audio"
    ".m3u"  = "Alpaca.Playlist"
    ".m3u8" = "Alpaca.Playlist"
    ".pls"  = "Alpaca.Playlist"
    ".wsz"  = "Alpaca.Skin"
    ".wal"  = "Alpaca.Skin"
    ".milk" = "Alpaca.Milkdrop"
    ".lua"  = "Alpaca.Plugin"
}
foreach ($kv in $FileMap.GetEnumerator()) {
    $ext = $kv.Key
    $progId = $kv.Value
    Set-ItemProperty -Path $AssocKey -Name $ext -Value $progId
    $openWith = "HKCU:\Software\Classes\$ext\OpenWithProgids"
    New-Item -Path $openWith -Force | Out-Null
    Set-ItemProperty -Path $openWith -Name $progId -Value ""
    if ($ext -in @(".wsz", ".wal", ".milk")) {
        Set-ItemProperty -Path "HKCU:\Software\Classes\$ext" -Name "(Default)" -Value $progId
    }
}

# Installed Apps / Uninstall entry
$UninstallKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Alpaca"
New-Item -Path $UninstallKey -Force | Out-Null
Set-ItemProperty -Path $UninstallKey -Name "DisplayName" -Value "Alpaca"
Set-ItemProperty -Path $UninstallKey -Name "DisplayVersion" -Value $Version
Set-ItemProperty -Path $UninstallKey -Name "Publisher" -Value "Alpaca"
Set-ItemProperty -Path $UninstallKey -Name "InstallLocation" -Value $InstallDir
Set-ItemProperty -Path $UninstallKey -Name "DisplayIcon" -Value "$ExePath,0"
Set-ItemProperty -Path $UninstallKey -Name "NoModify" -Value 1 -Type DWord
Set-ItemProperty -Path $UninstallKey -Name "NoRepair" -Value 1 -Type DWord
Set-ItemProperty -Path $UninstallKey -Name "UninstallString" -Value "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$InstallDir\uninstall.ps1`""

# Notify Explorer that file associations changed
Add-Type -Namespace AlpacaInstall -Name ShellNotify -MemberDefinition @"
[System.Runtime.InteropServices.DllImport("shell32.dll")]
public static extern void SHChangeNotify(int wEventId, uint uFlags, System.IntPtr dwItem1, System.IntPtr dwItem2);
"@
[AlpacaInstall.ShellNotify]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)

Write-Host "Installed Alpaca $Version to $InstallDir"

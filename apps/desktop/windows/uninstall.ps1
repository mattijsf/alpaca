# SPDX-License-Identifier: GPL-3.0-or-later
# Uninstalls Alpaca for the current Windows user and removes shortcuts and registry entries.

[CmdletBinding()]
param(
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA "Programs\Alpaca")
)

$ErrorActionPreference = "SilentlyContinue"

Get-Process -Name "alpaca" -ErrorAction SilentlyContinue | Stop-Process -Force

$ShortcutPath = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\Alpaca.lnk"
if (Test-Path $ShortcutPath) { Remove-Item -Force $ShortcutPath }

Remove-Item -Recurse -Force "HKCU:\Software\Microsoft\Windows\CurrentVersion\App Paths\alpaca.exe"
Remove-Item -Recurse -Force "HKCU:\Software\Alpaca"
Remove-ItemProperty -Path "HKCU:\Software\RegisteredApplications" -Name "Alpaca"
Remove-Item -Recurse -Force "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Alpaca"

foreach ($progId in @("Alpaca.Audio", "Alpaca.Playlist", "Alpaca.Skin", "Alpaca.Milkdrop", "Alpaca.Plugin")) {
    Remove-Item -Recurse -Force "HKCU:\Software\Classes\$progId"
}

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
    Remove-ItemProperty -Path "HKCU:\Software\Classes\$($kv.Key)\OpenWithProgids" -Name $kv.Value
}

if (Test-Path $InstallDir) {
    Remove-Item -Recurse -Force $InstallDir
}

Write-Host "Uninstalled Alpaca"

$ErrorActionPreference = "Stop"

$ProjectDir = Split-Path -Parent $PSScriptRoot
$InstallDir = Join-Path $env:LOCALAPPDATA "Agent Dashboard"
$StartMenu = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs"
$ShortcutPath = Join-Path $StartMenu "Agent Dashboard.lnk"

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw "Rust is required for a source install. Install it from https://rustup.rs/ and run this script again."
}

Push-Location $ProjectDir
try {
    cargo build --release --locked
    New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
    Copy-Item ".\target\release\agent-dashboard.exe" $InstallDir -Force
    Copy-Item ".\target\release\agent-dashboard-bridge.exe" $InstallDir -Force
}
finally {
    Pop-Location
}

New-Item -ItemType Directory -Force -Path $StartMenu | Out-Null
$Shell = New-Object -ComObject WScript.Shell
$Shortcut = $Shell.CreateShortcut($ShortcutPath)
$Shortcut.TargetPath = Join-Path $InstallDir "agent-dashboard.exe"
$Shortcut.WorkingDirectory = $InstallDir
$Shortcut.Description = "Full-screen Claude and Codex status dashboard"
$Shortcut.Save()

Write-Host "Installed: $InstallDir"
Write-Host "Start Menu shortcut: $ShortcutPath"
Write-Host "Optional Claude setup:"
Write-Host "  & `"$InstallDir\agent-dashboard-bridge.exe`" setup-claude"

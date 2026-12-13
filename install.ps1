# neu Browser installer. Copies the exe to %LOCALAPPDATA%\Programs\neu-browser and
# creates a Desktop shortcut. No admin rights required.

$exe = Join-Path $PSScriptRoot "neu-browser.exe"
if (-not (Test-Path $exe)) {
    Write-Error "neu-browser.exe not found next to install.ps1 (looked in: $PSScriptRoot)"
    exit 1
}

$ErrorActionPreference = "Stop"

try {
    $dest = Join-Path ([Environment]::GetFolderPath("LocalApplicationData")) "Programs\neu-browser"
    New-Item -ItemType Directory -Force -Path $dest | Out-Null
    $installed = Join-Path $dest "neu-browser.exe"
    Copy-Item $exe $installed -Force

    $shortcutPath = Join-Path ([Environment]::GetFolderPath("Desktop")) "neu Browser.lnk"
    $shell = New-Object -ComObject WScript.Shell
    $shortcut = $shell.CreateShortcut($shortcutPath)
    $shortcut.TargetPath = $installed
    $shortcut.WorkingDirectory = $dest
    $shortcut.Description = "neu Browser"
    $shortcut.Save()

    Write-Host "Installed: $installed"
    Write-Host "Shortcut:  $shortcutPath"
    exit 0
} catch {
    Write-Host "Install failed: $($_.Exception.Message)" -ForegroundColor Red
    exit 1
}

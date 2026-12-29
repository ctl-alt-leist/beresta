# Builds Beresta from this clone and installs it for the current user on
# Windows: the app and the beresta command in %LOCALAPPDATA%\Programs\Beresta,
# a shortcut in the Start menu, and that folder on the user's PATH. Nothing
# needs an administrator. Run it again to update; run it with -Uninstall to
# take all of it away (the notes and settings stay).
#
#   powershell -ExecutionPolicy Bypass -File tools\install-app.ps1
#   powershell -ExecutionPolicy Bypass -File tools\install-app.ps1 -Uninstall

param([switch]$Uninstall)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
$Folder = Join-Path $env:LOCALAPPDATA "Programs\Beresta"
$Shortcut = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\Beresta.lnk"
$Task = "Beresta Sync"

# The user's PATH, as kept, without the install folder.
function Get-PathWithout {
    $kept = [Environment]::GetEnvironmentVariable("Path", "User")
    $parts = @()
    if ($kept) { $parts = $kept.Split(";") | Where-Object { $_ -and ($_ -ne $Folder) } }
    $parts
}

# A running app or background sync holds its program open, and Windows
# refuses to replace a program that is running.
function Assert-NotRunning {
    # The background sync runs the app with no window; only one with a
    # window is the writer's.
    $running = Get-Process -Name "beresta-app" -ErrorAction SilentlyContinue |
        Where-Object { $_.MainWindowHandle -ne 0 }
    if ($running) {
        throw "Beresta is open: close it, then run this again."
    }
}

# The background sync, when it is set up, is stopped while the programs are
# replaced: the windowless app the task runs, and the sync it started.
function Stop-Sync {
    $task = Get-ScheduledTask -TaskName $Task -ErrorAction SilentlyContinue
    if ($task) { Stop-ScheduledTask -TaskName $Task -ErrorAction SilentlyContinue }
    Get-Process -Name "beresta-app", "beresta" -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -like "$Folder\*" -and $_.MainWindowHandle -eq 0 } |
        Stop-Process -Force
    Start-Sleep -Milliseconds 500
    [bool]$task
}

if ($Uninstall) {
    Assert-NotRunning
    if (Stop-Sync) { Unregister-ScheduledTask -TaskName $Task -Confirm:$false }
    Remove-Item -Force (Join-Path $env:LOCALAPPDATA "beresta\sync-task.xml") -ErrorAction SilentlyContinue
    Remove-Item -Recurse -Force $Folder -ErrorAction SilentlyContinue
    Remove-Item -Force $Shortcut -ErrorAction SilentlyContinue
    [Environment]::SetEnvironmentVariable("Path", ((Get-PathWithout) -join ";"), "User")
    "Beresta is uninstalled. Your notes, and the settings in $env:APPDATA\beresta, are kept."
} else {
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        throw "cargo is not found: install Rust from https://rustup.rs, then open a new terminal."
    }
    Assert-NotRunning
    Push-Location $Root
    try {
        cargo build --release -p beresta-app -p beresta-cli
        if ($LASTEXITCODE -ne 0) { throw "the build failed" }
    } finally {
        Pop-Location
    }
    $hadSync = Stop-Sync
    New-Item -ItemType Directory -Force -Path $Folder | Out-Null
    foreach ($program in @("beresta-app.exe", "beresta.exe")) {
        Copy-Item -Force (Join-Path $Root "target\release\$program") $Folder
    }

    $shell = New-Object -ComObject WScript.Shell
    $link = $shell.CreateShortcut($Shortcut)
    $link.TargetPath = Join-Path $Folder "beresta-app.exe"
    $link.WorkingDirectory = $env:USERPROFILE
    $link.Description = "Beresta"
    $link.Save()

    $parts = @(Get-PathWithout) + $Folder
    [Environment]::SetEnvironmentVariable("Path", ($parts -join ";"), "User")
    if ($hadSync) { Start-ScheduledTask -TaskName $Task }

    $version = & (Join-Path $Folder "beresta.exe") --version
    "Installed $version in $Folder."
    "Open Beresta from the Start menu. The beresta command works in a new terminal."
}

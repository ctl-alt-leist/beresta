# The Makefile's targets, for Windows, which has no make: the same commands,
# with the same settings.
#
#   powershell -ExecutionPolicy Bypass -File tools\make.ps1 test
#
# Targets: build, test, lint, format, python, install, install-app.

param([Parameter(Mandatory = $true)][string]$Target)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root
$env:PYO3_PYTHON = Join-Path $Root ".venv\Scripts\python.exe"
$Python = @("src/bindings/python", "tests/python", "tools", "art")

# Runs a command, and stops at the first that fails, as make does.
function Invoke-Step {
    param([string]$Program, [string[]]$Arguments)
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program $($Arguments -join ' ') failed" }
}

switch ($Target) {
    "build" { Invoke-Step cargo @("build", "--release") }
    "test" {
        # The tests read no settings and keep no state of the writer's.
        $env:BERESTA_CONFIG_DIR = Join-Path $Root "target\no-config"
        $env:BERESTA_STATE_DIR = Join-Path $Root "target\no-state"
        Invoke-Step cargo @("test", "--workspace", "--no-fail-fast")
        Invoke-Step uv (@("run", "pytest"))
    }
    "lint" {
        Invoke-Step uv @("sync")
        Invoke-Step cargo @("fmt", "--check")
        Invoke-Step cargo @("clippy", "--workspace", "--all-targets", "--", "-D", "warnings")
        Invoke-Step uv (@("run", "ruff", "check") + $Python)
        Invoke-Step uv (@("run", "ruff", "format", "--check") + $Python)
    }
    "format" {
        Invoke-Step cargo @("fmt")
        Invoke-Step uv (@("run", "ruff", "format") + $Python)
    }
    "python" { Invoke-Step uv @("sync") }
    "install" { Invoke-Step cargo @("install", "--path", "src/programs/cli") }
    "install-app" { & (Join-Path $PSScriptRoot "install-app.ps1") }
    default { throw "no target ${Target}: build, test, lint, format, python, install, install-app" }
}

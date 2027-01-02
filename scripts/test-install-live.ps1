<#
.SYNOPSIS
Install hub-desktop for real on a throwaway machine and look at what Windows then holds.

.DESCRIPTION
scripts/test-install.ps1 keeps away from the login entry and the links of the machine. This script
is the other half: the real install folder, the real Desktop and Start menu links, the real Startup
folder and the real Run key. It therefore runs on a GitHub hosted runner only (a fresh machine that
is thrown away) and refuses everywhere else, before it touches anything.

It checks:
  - `install --shortcut` puts a link to the installed program on the desktop and in the Start menu
  - `autostart on` takes over the Run value of an app of the list (here a made one of tasks-desktop),
    puts hub-desktop.lnk into the Startup folder and lists the app in start_with_hub
  - `autostart status` says so, `autostart off` removes the link of hub-desktop
  - scripts/uninstall.ps1 removes the program and both links
Exit 0 when all checks pass.

.PARAMETER Program
Path to the hub-desktop.exe under test.
#>
[CmdletBinding()]
param([Parameter(Mandatory = $true)] [string] $Program)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    Write-Output 'refused: this changes the login entries and links of the machine; it runs on a GitHub hosted runner only'
    exit 2
}

$Program = (Resolve-Path -LiteralPath $Program).Path
$config = Join-Path ([IO.Path]::GetTempPath()) ('hub-desktop-test-install-live-' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $config | Out-Null
$env:HUB_DESKTOP_CONFIG_DIR = $config
$env:CLAUDECODE = $null

$runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
# DoNotVerify: on a fresh runner a folder may not be there yet, and its path would come back empty.
$folders = @{
    Desktop   = [Environment]::GetFolderPath('Desktop', 'DoNotVerify')
    StartMenu = [Environment]::GetFolderPath('Programs', 'DoNotVerify')
    Startup   = [Environment]::GetFolderPath('Startup', 'DoNotVerify')
}
$shell = New-Object -ComObject WScript.Shell

$script:failures = 0
function Write-Check([bool] $Passed, [string] $Name) {
    if ($Passed) { Write-Output "ok   $Name" }
    else { Write-Output "FAIL $Name"; $script:failures++ }
}

# The links of a folder that start a hub-desktop.exe, as (link path, target, arguments).
function Get-HubLink([string] $Folder) {
    @(Get-ChildItem -LiteralPath $Folder -Filter '*.lnk' -ErrorAction SilentlyContinue | ForEach-Object {
            $link = $shell.CreateShortcut($_.FullName)
            # A link of the machine may have no target in the file system (a shell object): it is none of ours.
            if ($link.TargetPath -and (Split-Path -Leaf $link.TargetPath) -eq 'hub-desktop.exe') {
                [pscustomobject]@{ Path = $_.FullName; Target = $link.TargetPath; Arguments = $link.Arguments }
            }
        })
}

function Invoke-Hub([string[]] $Arguments) {
    # Piped, so that PowerShell waits also for a window program.
    $output = & $Program @Arguments 2>&1 | Out-String
    return [pscustomobject]@{ Code = $LASTEXITCODE; Text = $output }
}

try {
    foreach ($name in $folders.Keys) {
        Write-Check (@(Get-HubLink $folders[$name]).Count -eq 0) "no hub link in $name before"
    }

    $r = Invoke-Hub @('install', '--shortcut')
    Write-Output $r.Text
    Write-Check ($r.Code -eq 0) 'install --shortcut'
    $desktop = @(Get-HubLink $folders.Desktop)
    $menu = @(Get-HubLink $folders.StartMenu)
    Write-Check ($desktop.Count -eq 1) 'one link on the desktop'
    Write-Check ($menu.Count -eq 1) 'one link in the Start menu'
    $installed = if ($desktop.Count -eq 1) { $desktop[0].Target } else { '' }
    Write-Check ($installed -ne '' -and (Test-Path -LiteralPath $installed -PathType Leaf)) 'the link names an installed program'
    Write-Check ($installed -ne $Program) 'the installed program is a copy of its own'
    Write-Check ($menu.Count -eq 1 -and $menu[0].Target -eq $installed) 'both links name the same program'

    # The Run value of another app, as an earlier version of it wrote it.
    New-ItemProperty -Path $runKey -Name 'tasks-desktop' -Value '"C:\nowhere\tasks-hub.exe" start' -PropertyType String -Force | Out-Null

    $r = Invoke-Hub @('autostart', 'on')
    Write-Output $r.Text
    Write-Check ($r.Code -eq 0) 'autostart on'
    Write-Check ($r.Text -match 'tasks: its own login entry') 'and it names the app it takes over'
    $startup = @(Get-HubLink $folders.Startup)
    Write-Check ($startup.Count -eq 1 -and (Split-Path -Leaf $startup[0].Path) -eq 'hub-desktop.lnk') 'hub-desktop.lnk is in the Startup folder'
    Write-Check ($startup.Count -eq 1 -and $startup[0].Arguments -eq 'start') 'and it runs start'
    $run = Get-ItemProperty -Path $runKey
    Write-Check ($null -eq $run.PSObject.Properties['tasks-desktop']) 'the Run value of tasks-desktop is gone'
    Write-Check ($null -eq $run.PSObject.Properties['hub-desktop']) 'and hub-desktop wrote none'
    $listed = (Get-Content -LiteralPath (Join-Path $config 'config.json') -Raw | ConvertFrom-Json).start_with_hub
    Write-Check (@($listed) -contains 'tasks') 'config.json lists tasks in start_with_hub'

    $r = Invoke-Hub @('autostart', 'status')
    Write-Output $r.Text
    Write-Check ($r.Code -eq 0 -and $r.Text -match '(?m)^on:' -and $r.Text -match 'starts with it: tasks') 'autostart status names the link and the list'

    $r = Invoke-Hub @('autostart', 'off')
    Write-Output $r.Text
    Write-Check ($r.Code -eq 0) 'autostart off'
    Write-Check (@(Get-HubLink $folders.Startup).Count -eq 0) 'the link in the Startup folder is gone'
    $r = Invoke-Hub @('autostart', 'status')
    Write-Check ($r.Text -match '(?m)^off') 'autostart status says off'

    # The way a person removes it: `hub-desktop uninstall` takes the entries away, the script the program file.
    # The runner is elevated. A child process, so that a refusal is an exit code here.
    $shellExe = (Get-Process -Id $PID).Path
    $removed = & $shellExe -NoProfile -NonInteractive -File (Join-Path $PSScriptRoot 'uninstall.ps1') -AllowElevated 2>&1 | Out-String
    Write-Output $removed
    Write-Check ($LASTEXITCODE -eq 0) 'scripts/uninstall.ps1'
    Write-Check (@(Get-HubLink $folders.Desktop).Count -eq 0) 'the desktop link is gone'
    Write-Check (@(Get-HubLink $folders.StartMenu).Count -eq 0) 'the Start menu link is gone'
    Write-Check ($installed -ne '' -and -not (Test-Path -LiteralPath $installed)) 'the installed program is gone'
}
finally {
    Remove-ItemProperty -Path $runKey -Name 'tasks-desktop' -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $config -Recurse -Force -ErrorAction SilentlyContinue
}

if ($script:failures -ne 0) {
    Write-Output ''
    Write-Output "$($script:failures) check(s) failed"
    exit 1
}
Write-Output ''
Write-Output 'all checks passed'

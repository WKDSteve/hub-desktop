# Prints one line when the checkout the current folder is in lacks commits of `origin/main`, and nothing otherwise (up to
# date, no git, no checkout, no `origin/main`). It only fetches `main`; the checkout and its branch stay as they are.
# Without an answer of the server it counts against the `origin/main` of the last fetch. Used by build-install.ps1: a
# clone that was not pulled builds an old hub, and nothing else says so.
#
# Its own script for the reason build-id.ps1 is one: git's complaints never stop the caller (tools/test_build_behind.py).
$ErrorActionPreference = 'Continue'

if (-not (Get-Command git -ErrorAction SilentlyContinue)) { return }
$prompt = $env:GIT_TERMINAL_PROMPT
$env:GIT_TERMINAL_PROMPT = '0'
try {
    # Nobody waits for a server that does not answer: under 1 KB/s for 10 s ends it.
    & git -c http.lowSpeedLimit=1000 -c http.lowSpeedTime=10 fetch --quiet origin main 2>$null | Out-Null
}
finally {
    if ($null -ne $prompt) { $env:GIT_TERMINAL_PROMPT = $prompt } else { Remove-Item Env:GIT_TERMINAL_PROMPT }
}
$count = (& git rev-list --count HEAD..refs/remotes/origin/main 2>$null | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $count -notmatch '^[1-9][0-9]*$') { return }
"this checkout is behind origin/main by $count commit(s): an older hub is built (git pull --ff-only first, or: hub-desktop update --build)"

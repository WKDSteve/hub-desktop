# Prints the build of the checkout the current folder is in: the short commit id, with the mark `dirty` when tracked
# files have uncommitted changes. Prints nothing when there is no build to name (no git, no checkout, git refuses the
# folder). Used by build-install.ps1, which hands it to cargo as HUB_DESKTOP_BUILD.
#
# Its own script so that git's complaints never stop the caller: under Windows PowerShell 5.1 a native command that
# writes to stderr while $ErrorActionPreference is 'Stop' throws, even with 2>$null (tools/test_build_id.py).
$ErrorActionPreference = 'Continue'

if (-not (Get-Command git -ErrorAction SilentlyContinue)) { return }
$sha = (& git rev-parse --short=7 HEAD 2>$null | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $sha -notmatch '^[0-9a-f]{7,40}$') { return }
$changes = (& git status --porcelain --untracked-files=no 2>$null | Out-String).Trim()
if ($LASTEXITCODE -ne 0) { return }
if ($changes) { "${sha}dirty" } else { $sha }

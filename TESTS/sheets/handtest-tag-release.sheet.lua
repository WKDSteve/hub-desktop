-- The release a tag makes, for Windows, Linux and macOS. Only a tag makes one, and only the maintainer sets a tag, so no
-- run of a sheet can bring it about. What release.yml checks itself is not asked again: the tag, the version and the
-- green CI agree (job check), the program in each archive names the version, install and uninstall on Linux and macOS
-- (build-unix), and all four programs are there, else there is no draft (publish). What is attached to the release is
-- looked at by tools/check-tag-release.py (tested by tools/test_check_tag_release.py); this sheet asks for its verdict
-- and for the one thing only a Linux machine shows: install.sh of the published release.
--   testing sheets step handtest-tag-release
return {
  id = "hub-desktop.handtest-tag-release",
  feature = "hub-desktop.install",
  title = "hub-desktop: the draft of a tag carries every system, and its install.sh installs exactly this release",
  task = "hub-desktop/abnahme-erster-tag-draft-mit-linux-und-macos-archiven",
  engine = "manual",
  steps = {
    {
      ask = "python tools/check-tag-release.py vX.Y.Z --files (the tag that was set): ends with all checks passed?"
        .. " It names every missing system, script and digest, compares the program of the zip with the bare one and"
        .. " verifies its attestation.",
    },
    {
      ask = "After you published it, on Linux (WSL will do, with HOME set to a new empty folder): curl -fsSL"
        .. " https://github.com/WKDSteve/hub-desktop/releases/download/vX.Y.Z/install.sh | sh ends without an error,"
        .. " and the program it installed answers --version with X.Y.Z?",
    },
  },
}

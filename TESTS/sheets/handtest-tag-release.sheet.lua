-- The first draft that release.yml cuts for Windows, Linux and macOS, looked at before it is published, and installed on
-- Linux after. Only a tag makes one, and only the maintainer sets a tag (v0.1.0, the only one so far, carries Windows
-- alone), so no run of a sheet can bring it about. What release.yml checks itself is not asked again: the tag, the
-- version and the green CI agree (job check), the program in each archive names the version, install and uninstall on
-- Linux and macOS (build-unix), and all four programs are there, else there is no draft (publish).
--   testing sheets step handtest-tag-release
return {
  id = "hub-desktop.handtest-tag-release",
  feature = "hub-desktop.install",
  title = "hub-desktop: the draft of a tag carries every system, and its install.sh installs exactly this release",
  task = "hub-desktop/abnahme-erster-tag-draft-mit-linux-und-macos-archiven",
  engine = "manual",
  steps = {
    {
      ask = "gh run list -R WKDSteve/hub-desktop --workflow release.yml: the run of the new tag vX.Y.Z is green?",
    },
    {
      ask = "gh release view vX.Y.Z -R WKDSteve/hub-desktop --json isDraft,assets: a draft with the .zip for Windows,"
        .. " a .tar.gz each for x86_64-unknown-linux-gnu and aarch64-apple-darwin, all three with X.Y.Z in the name?",
    },
    {
      ask = "In the same list: hub-desktop-windows-x86_64.exe, install.ps1, install.sh, uninstall.ps1, uninstall.sh"
        .. " and SHA256SUMS?",
    },
    {
      ask = "Zip and bare exe downloaded from the draft: hub-desktop.exe of the zip and the bare exe have the same"
        .. " Get-FileHash, it stands in SHA256SUMS, and --version names X.Y.Z without a build?",
    },
    {
      ask = "gh attestation verify hub-desktop-windows-x86_64.exe -R WKDSteve/hub-desktop --signer-workflow"
        .. " WKDSteve/hub-desktop/.github/workflows/release.yml: verified?",
    },
    {
      ask = "After you published it, on Linux (WSL will do, with HOME set to a new empty folder): curl -fsSL"
        .. " https://github.com/WKDSteve/hub-desktop/releases/download/vX.Y.Z/install.sh | sh ends without an error,"
        .. " and the program it installed answers --version with X.Y.Z?",
    },
  },
}

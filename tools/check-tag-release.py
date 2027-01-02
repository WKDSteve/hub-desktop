#!/usr/bin/env python3
"""Look at the release a tag made: every system's archive, the scripts, the checksums and the bare program.

    python tools/check-tag-release.py v0.2.0            names and digests, downloads SHA256SUMS only
    python tools/check-tag-release.py v0.2.0 --files    downloads the Windows zip and the bare program too:
                                                        same bytes, and the attestation of release.yml

Works on a draft as well as on a published release (gh must be signed in). Exit 0 when all checks pass,
1 when one fails, 2 when the release cannot be read.
"""

import argparse
import hashlib
import io
import json
import pathlib
import subprocess
import sys
import tempfile
import zipfile

REPO = "WKDSteve/hub-desktop"
BARE = "hub-desktop-windows-x86_64.exe"
IN_ZIP = "hub-desktop.exe"
SCRIPTS = ("install.ps1", "install.sh", "uninstall.ps1", "uninstall.sh")


def archives(version):
    return (
        f"hub-desktop-{version}-x86_64-pc-windows-msvc.zip",
        f"hub-desktop-{version}-x86_64-unknown-linux-gnu.tar.gz",
        f"hub-desktop-{version}-aarch64-apple-darwin.tar.gz",
    )


def parse_sums(text):
    """`<hex>  <name>` lines of a SHA256SUMS, by name."""
    out = {}
    for line in text.splitlines():
        parts = line.split()
        if len(parts) == 2:
            out[parts[1].lstrip("*")] = parts[0].lower()
    return out


def check_listing(tag, assets, sums):
    """The checks that need no file but SHA256SUMS: (passed, what was looked at) each.

    `assets` is the list of gh (`name`, `digest` as `sha256:<hex>`).
    """
    version = tag.removeprefix("v")
    digests = {a["name"]: (a.get("digest") or "").removeprefix("sha256:").lower() for a in assets}
    wanted = archives(version) + SCRIPTS + (BARE, "SHA256SUMS")
    checks = [(name in digests, f"the release carries {name}") for name in wanted]
    for name in archives(version) + (BARE,):
        listed = sums.get(name)
        checks.append((listed is not None, f"SHA256SUMS lists {name}"))
        if listed is not None:
            checks.append((digests.get(name) == listed, f"{name} has the digest SHA256SUMS names"))
    stray = [n for n in digests if n.startswith("hub-desktop-") and n not in wanted]
    checks.append((not stray, f"no archive of another version (found {', '.join(stray) or 'none'})"))
    return checks


def same_program(zip_bytes, bare_bytes):
    """Whether the program in the Windows zip and the bare one are the same bytes."""
    with zipfile.ZipFile(io.BytesIO(zip_bytes)) as archive:
        inside = archive.read(IN_ZIP)
    return hashlib.sha256(inside).digest() == hashlib.sha256(bare_bytes).digest()


def gh(*args, text=True):
    done = subprocess.run(["gh", *args], capture_output=True, check=False)
    if done.returncode != 0:
        raise RuntimeError(done.stderr.decode("utf-8", "replace").strip() or f"gh {args[0]} failed")
    return done.stdout.decode("utf-8", "replace") if text else done.stdout


def check_files(tag, directory):
    zip_name = archives(tag.removeprefix("v"))[0]
    gh("release", "download", tag, "-R", REPO, "-p", zip_name, "-p", BARE, "-D", str(directory))
    bare = directory / BARE
    yield same_program((directory / zip_name).read_bytes(), bare.read_bytes()), "zip and bare program are the same bytes"
    attested = subprocess.run(
        [
            "gh", "attestation", "verify", str(bare), "-R", REPO,
            "--signer-workflow", f"{REPO}/.github/workflows/release.yml",
        ],
        capture_output=True,
        check=False,
    )  # fmt: skip
    yield attested.returncode == 0, "the bare program is attested by release.yml"


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    parser.add_argument("tag", help="the tag, vX.Y.Z")
    parser.add_argument("--files", action="store_true", help="also download the Windows zip and the bare program")
    args = parser.parse_args(argv)
    if not args.tag.startswith("v"):
        parser.error("the tag is vX.Y.Z")
    try:
        release = json.loads(gh("release", "view", args.tag, "-R", REPO, "--json", "isDraft,assets"))
        sums = parse_sums(gh("release", "download", args.tag, "-R", REPO, "-p", "SHA256SUMS", "-O", "-"))
        checks = check_listing(args.tag, release["assets"], sums)
        if args.files:
            with tempfile.TemporaryDirectory(prefix="hub-desktop-tag-release-") as directory:
                checks += list(check_files(args.tag, pathlib.Path(directory)))
    except (RuntimeError, OSError, ValueError, KeyError, zipfile.BadZipFile) as error:
        print(f"cannot look at {args.tag}: {error}", file=sys.stderr)
        return 2
    print(f"{args.tag}: {'draft' if release['isDraft'] else 'published'}")
    for passed, what in checks:
        print(f"{'ok  ' if passed else 'FAIL'} {what}")
    failed = sum(not passed for passed, _ in checks)
    print("all checks passed" if not failed else f"{failed} check(s) failed")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))

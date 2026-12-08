"""Generate a versioned Scoop manifest after verifying the released asset."""
import hashlib
import json
import pathlib
import sys

version, repo, release_dir = sys.argv[1:]
directory = pathlib.Path(release_dir)
asset = "ssh-switch-windows-x64.exe"
digest = hashlib.sha256((directory / asset).read_bytes()).hexdigest()
expected = (directory / "SHA256SUMS.txt").read_text(encoding="ascii").split()
if expected != [digest, asset]:
    raise SystemExit("Published EXE does not match SHA256SUMS.txt")

homepage = f"https://github.com/{repo}"
manifest = {
    "version": version,
    "description": "Lightweight native Windows OpenSSH service controller",
    "homepage": homepage,
    "license": "MIT",
    "architecture": {
        "64bit": {
            "url": f"{homepage}/releases/download/v{version}/{asset}#/ssh-switch.exe",
            "hash": digest,
        },
    },
    "bin": "ssh-switch.exe",
    "shortcuts": [["ssh-switch.exe", "SSH Switch"]],
    "notes": "OpenSSH Server is a separate Windows optional feature. Exit SSH Switch from the tray before upgrading or uninstalling.",
}
output = pathlib.Path("bucket/ssh-switch.json")
output.parent.mkdir(parents=True, exist_ok=True)
output.write_text(json.dumps(manifest, indent=4) + "\n", encoding="utf-8")

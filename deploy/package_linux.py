#!/usr/bin/env python3
"""Package the exact binary copied out of the Linux Docker image."""
import argparse
from pathlib import Path
import io
import tarfile
import tomllib

from update import ASSET, digest, read, validate_binary, version

ROOT = Path(__file__).resolve().parents[1]


def pack(out, tag):
    version(tag)
    binary = read(out / ASSET)
    validate_binary(binary)
    sha = digest(binary)
    archive = out / f"obsidian-{tag}-linux-x86_64.tar.gz"
    files = {
        "obsidian": binary,
        "obsidian.toml": read(ROOT / "deploy/linux.toml"),
        "update.py": read(ROOT / "deploy/update.py"),
        "docs/linux.md": read(ROOT / "docs/linux.md"),
        "NOTICE.txt": read(out / "NOTICE.txt"),
        f".obsidian-update/{sha}.version": tag.encode(),
    }
    with tarfile.open(archive, "w:gz") as tar:
        for name, data in files.items():
            entry = tarfile.TarInfo(name)
            entry.size = len(data)
            entry.mode = 0o755 if name in ("obsidian", "update.py") else 0o644
            tar.addfile(entry, io.BytesIO(data))
    (out / "SHA256SUMS").write_text("".join(
        f"{digest(read(path))}  {path.name}\n"
        for path in [out / ASSET, archive, out / "NOTICE.txt"]
    ), encoding="ascii", newline="\n")
    return archive


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    args = parser.add_mutually_exclusive_group(required=True)
    args.add_argument("--check-tag")
    args.add_argument("--output", type=Path)
    options = parser.parse_args()
    expected = "v" + tomllib.loads(read(ROOT / "Cargo.toml").decode())["package"]["version"]
    version(expected)
    if options.check_tag is not None:
        if options.check_tag != expected:
            parser.error(f"Release tag must match Cargo.toml ({expected})")
    else:
        print(pack(options.output, expected))

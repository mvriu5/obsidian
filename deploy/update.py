#!/usr/bin/env python3
"""Check or atomically replace an installed Linux x86-64 Obsidian binary."""
import argparse
import contextlib
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import sys
import tempfile
from urllib.request import HTTPRedirectHandler, Request, build_opener
from urllib.parse import urlparse

REPO = "mvriu5/obsidian"
ASSET = "obsidian-linux-x86_64"
MAX_SIZE = 256 * 1024 * 1024
HEX = re.compile(r"[a-f0-9]{64}")


def version(tag):
    if not re.fullmatch(r"v(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)", tag):
        raise ValueError("Expected stable version vX.Y.Z")
    return tuple(map(int, tag[1:].split(".")))


def digest(data):
    return hashlib.sha256(data).hexdigest()


def validate_binary(data):
    if not 64 <= len(data) <= MAX_SIZE or data[:7] != b"\x7fELF\x02\x01\x01" or data[18:20] != b"\x3e\x00":
        raise ValueError("Expected a Linux x86-64 ELF binary")


def read(path, limit=MAX_SIZE):
    if path.is_symlink() or not path.is_file() or path.stat().st_size > limit:
        raise ValueError(f"Unsafe or missing file: {path}")
    return path.read_bytes()


class HTTPSOnly(HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        if urlparse(newurl).scheme != "https":
            raise ValueError("Refusing non-HTTPS redirect")
        return super().redirect_request(req, fp, code, msg, headers, newurl)


def fetch(url, limit):
    req = Request(url, headers={"User-Agent": "Obsidian-Linux-Updater"})
    with build_opener(HTTPSOnly()).open(req, timeout=30) as response:
        data = response.read(limit + 1)
    if len(data) > limit:
        raise ValueError("Unexpected response size")
    return data


def release():
    meta = json.loads(fetch(f"https://api.github.com/repos/{REPO}/releases/latest", 2**20))
    tag = meta["tag_name"]
    version(tag)
    if meta["draft"] or meta["prerelease"]:
        raise ValueError("Only stable releases can be installed")
    [asset] = [a for a in meta["assets"] if a["name"] == ASSET]
    sha = (asset.get("digest") or "").removeprefix("sha256:")
    if not HEX.fullmatch(sha) or not 64 <= asset["size"] <= MAX_SIZE:
        raise ValueError("Missing or invalid GitHub asset digest or size")
    return tag, sha, asset["size"]


def atomic(path, data, mode=0o600):
    if path.is_symlink():
        raise ValueError(f"Refusing symlink: {path}")
    fd, name = tempfile.mkstemp(dir=path.parent, prefix=".stage-")
    try:
        with os.fdopen(fd, "wb") as stream:
            stream.write(data)
            os.chmod(name, mode)
            stream.flush()
            os.fsync(stream.fileno())
        os.replace(name, path)
        if sys.platform == "linux":
            directory = os.open(path.parent, os.O_DIRECTORY)
            try:
                os.fsync(directory)
            finally:
                os.close(directory)
    finally:
        Path(name).unlink(missing_ok=True)


@contextlib.contextmanager
def stopped(root):
    import fcntl
    worlds = root / "worlds"
    if worlds.is_symlink():
        raise ValueError("Unexpected worlds symlink")
    worlds.mkdir(exist_ok=True)
    fd = os.open(worlds / ".obsidian-session.tmp", os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW, 0o600)
    with os.fdopen(fd, "r+b"):
        try:
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            raise ValueError("Stop Obsidian before updating") from None
        yield


def current(root):
    binary = read(root / "obsidian")
    validate_binary(binary)
    sha = digest(binary)
    state = root / ".obsidian-update"
    if state.is_symlink():
        raise ValueError("Refusing symlinked update directory")
    record = read(state / f"{sha}.version", 64).decode().strip()
    version(record)
    return binary, sha, record


def replace(root, installed, data, expected, tag, rollback=False):
    old, active, original = current(root)
    if active != installed:
        raise ValueError("Installation changed during download")
    validate_binary(data)
    if digest(data) != expected:
        raise ValueError("SHA-256 mismatch")
    if expected == active or (not rollback and version(tag) <= version(original)):
        raise ValueError("Release is already installed or older")
    state = root / ".obsidian-update"
    # The active binary's own digest selects its rollback record. The current
    # installation remains usable after an interrupted staging operation.
    atomic(state / active, old)
    atomic(state / f"{expected}.version", tag.encode())
    atomic(state / f"{expected}.previous", active.encode())
    atomic(root / "obsidian", data, 0o755)


def undo(root):
    _, active, _ = current(root)
    state = root / ".obsidian-update"
    previous = read(state / f"{active}.previous", 64).decode()
    if not HEX.fullmatch(previous):
        raise ValueError("Invalid rollback record")
    tag = read(state / f"{previous}.version", 64).decode().strip()
    version(tag)
    replace(root, active, read(state / previous), previous, tag, rollback=True)
    return tag


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=["check", "upgrade", "rollback"], nargs="?", default="check")
    parser.add_argument("--sha256", help="Also require an independently obtained binary SHA-256")
    args = parser.parse_args()
    if sys.platform != "linux" or platform.machine() != "x86_64":
        raise ValueError("This updater is for Linux x86-64 only")
    root = Path(__file__).resolve().parent
    if args.command == "rollback":
        with stopped(root):
            print("Restored", undo(root))
        return
    _, installed, original = current(root)
    tag, sha, size = release()
    print("Installed", original, "| Latest", tag, "| SHA-256", sha)
    if args.sha256 and args.sha256.lower() != sha:
        raise ValueError("Pinned SHA-256 does not match the release")
    if args.command == "check" or version(original) >= version(tag):
        return
    data = fetch(f"https://github.com/{REPO}/releases/download/{tag}/{ASSET}", size)
    if len(data) != size:
        raise ValueError("Incomplete download")
    with stopped(root):
        replace(root, installed, data, sha, tag)
    print("Installed", tag, "· Start Obsidian when ready")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, TypeError) as error:
        sys.exit(f"Update stopped: {error}")

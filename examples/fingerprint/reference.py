"""Fetch and validate the lmfpd-data archive without running any npm scripts."""

import base64
import hashlib
import io
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tarfile
from datetime import datetime

HERE = Path(__file__).resolve().parent
LOCK = HERE / "reference.json"
NPM = "https://registry.npmjs.org/lmfpd-data"
LIMIT = 64 * 1024 * 1024


def version_tuple(value):
    if not re.fullmatch(r"(?:0|[1-9][0-9]{0,17})(?:\.(?:0|[1-9][0-9]{0,17})){2}", value):
        raise ValueError(f"Expected a stable numeric version, got {value!r}")
    return tuple(map(int, value.split(".")))


def download(url):
    return subprocess.check_output([
        "curl", "--fail", "--silent", "--show-error", "--retry", "3",
        "--connect-timeout", "15", "--max-time", "120", "--max-filesize", str(LIMIT),
        "--user-agent", "codex-proxy-model-fingerprint (github.com/ztyawc/codex-proxy-model-fingerprint)",
        url,
    ])


def archive_url(version):
    version_tuple(version)
    return f"{NPM}/-/lmfpd-data-{version}.tgz"


def unpack(blob, version):
    """Read only the files listed by the supported bundle schema, in manifest order."""
    with tarfile.open(fileobj=io.BytesIO(blob), mode="r:gz") as archive:
        entries = {}
        total = 0
        for member in archive:
            total += member.size
            if total > LIMIT or member.name in entries or len(entries) >= 1024:
                raise ValueError("Invalid or oversized reference archive")
            entries[member.name] = member

        def read(name):
            member = entries["package/" + name]
            if not member.isfile():
                raise ValueError(f"Expected a regular file for {name}")
            return archive.extractfile(member).read()

        pkg = json.loads(read("package.json"))
        if pkg["name"] != "lmfpd-data" or pkg["version"] != version:
            raise ValueError("Reference package identity mismatch")
        if read("LICENSE") != (HERE / "LICENSE-lmfpd-data").read_bytes():
            raise ValueError("Review the changed lmfpd-data license before publishing")
        raw = read("bundle.json")
        bundle = json.loads(raw)
        if (bundle["schema"], bundle["detector_schema"]) != ("lmfpd-data-v1", "shared-detector-v2"):
            raise ValueError("Unsupported reference schema")
        datetime.fromisoformat(bundle["built_at"].replace("Z", "+00:00"))
        detector = bundle["files"]["shared_detector.bin"]
        parts = detector["parts"]
        if not parts or len(parts) != len(set(parts)):
            raise ValueError("Missing or duplicate detector parts")
        for i, name in enumerate(parts):
            if not re.fullmatch(rf"shared_detector\.bin\.[a-f0-9]+\.{i}\.zst", name):
                raise ValueError(f"Unexpected detector part {name!r}")
        data = b"".join(read("chunks/" + name) for name in parts)
        if len(data) != detector["bytes"] or not data:
            raise ValueError("Incorrect detector length")
        return raw, data, bundle["built_at"]


def new_lock(metadata):
    version = metadata["version"]
    url = archive_url(version)
    if metadata["name"] != "lmfpd-data" or metadata["dist"]["tarball"] != url:
        raise ValueError("Unexpected npm package or tarball URL")
    blob = download(url)
    sri = "sha512-" + base64.b64encode(hashlib.sha512(blob).digest()).decode()
    if sri != metadata["dist"]["integrity"]:
        raise ValueError("npm integrity mismatch")
    _, _, built_at = unpack(blob, version)
    return {"version": version, "sha256": hashlib.sha256(blob).hexdigest(), "built_at": built_at}


def prepare(output):
    lock = json.loads(LOCK.read_text())
    local = os.getenv("LMFPD_DATA_TGZ")
    blob = Path(local).read_bytes() if local else download(archive_url(lock["version"]))
    if hashlib.sha256(blob).hexdigest() != lock["sha256"]:
        raise ValueError("lmfpd-data archive SHA-256 mismatch")
    manifest, detector, built_at = unpack(blob, lock["version"])
    if built_at != lock["built_at"]:
        raise ValueError("Reference timestamp mismatch")
    (output / "bundle.json").write_bytes(manifest)
    (output / "detector.zst").write_bytes(detector)


if __name__ == "__main__":
    prepare(Path(sys.argv[1]))

"""Prepare a reproducible fingerprint update. Only the release job can publish it."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tomllib

ROOT = Path(__file__).resolve().parents[1]
PLUGIN = ROOT / "examples/fingerprint"
sys.path.insert(0, str(PLUGIN))
import reference

MANIFEST = PLUGIN / "plugin.json"
CARGO = PLUGIN / "backend/Cargo.toml"
LOCK = CARGO.with_name("Cargo.lock")
FILES = [str(p.relative_to(ROOT)) for p in (MANIFEST, CARGO, LOCK, reference.LOCK)]
CRATE = "https://crates.io/api/v1/crates/lmfpd"
PATCH = ROOT / "upstream.patch"


def command(*args):
    return subprocess.check_output(args, text=True, cwd=ROOT).strip()


def host_version():
    engine = json.loads(MANIFEST.read_text())["engines"]["codex-proxy-rs"]
    if not engine.startswith("="):
        raise ValueError("The account page patch needs an exact CPR version")
    version = engine[1:]
    reference.version_tuple(version)
    return version


def versions():
    plugin = json.loads(MANIFEST.read_text())["version"]
    cargo = tomllib.loads(CARGO.read_text())
    sdk = cargo["dependencies"]["lmfpd"].removeprefix("=")
    data = json.loads(reference.LOCK.read_text())["version"]
    for v in plugin, sdk, data:
        reference.version_tuple(v)
    if cargo["package"]["version"] != plugin or cargo["dependencies"]["lmfpd"] != "=" + sdk:
        raise ValueError("Inconsistent plugin or SDK version")
    packages = tomllib.loads(LOCK.read_text())["package"]
    for package, expected in (("lmfpd", sdk), (cargo["package"]["name"], plugin)):
        if [p["version"] for p in packages if p["name"] == package] != [expected]:
            raise ValueError(f"Lockfile mismatch for {package}")
    return plugin, sdk, data


def choose(current, sdk, data):
    plugin, old_sdk, old_data = current
    def newer(old, new):
        return max(old, new, key=reference.version_tuple)

    sdk, data = newer(old_sdk, sdk), newer(old_data, data)
    if (sdk, data) == (old_sdk, old_data):
        return current
    major, minor, patch = reference.version_tuple(plugin)
    return f"{major}.{minor}.{patch + 1}", sdk, data


def replace_once(path, before, after):
    text = path.read_text()
    if text.count(before) != 1:
        raise ValueError(f"Expected a single {before!r} in {path.name}")
    path.write_text(text.replace(before, after))


def update(current, candidate, npm):
    old, old_sdk, old_data = current
    version, sdk, data = candidate
    if data != old_data:
        lock = reference.new_lock(npm)
        reference.LOCK.write_text(json.dumps(lock, indent=2) + "\n")
    replace_once(MANIFEST, f'"version": "{old}"', f'"version": "{version}"')
    replace_once(CARGO, f'version = "{old}"', f'version = "{version}"')
    if sdk != old_sdk:
        replace_once(CARGO, f'lmfpd = "={old_sdk}"', f'lmfpd = "={sdk}"')
        command("cargo", "update", "--manifest-path", str(CARGO), "-p", "lmfpd", "--precise", sdk)
    else:
        entry = 'name = "codex-proxy-model-fingerprint"\nversion = '
        replace_once(LOCK, f'{entry}"{old}"', f'{entry}"{version}"')
    if versions() != candidate:
        raise ValueError("Unexpected result after dependency update")


def pending_release(version):
    # A previous run may have pushed the tested commit and tag just before an API failure.
    tag = f"v{version}"
    if command("git", "log", "-1", "--format=%s") != f"chore: release fingerprint {tag}":
        return False
    if tag not in command("git", "tag", "--points-at", "HEAD").splitlines():
        return False
    releases = json.loads(command("gh", "api", "repos/{owner}/{repo}/releases?per_page=100"))
    return not any(r["tag_name"] == tag and not r["draft"] for r in releases)


def plan(verify_only):
    current = versions()
    if pending_release(current[0]):
        candidate = current
        reason = "Retry interrupted publication"
    else:
        sdk = json.loads(reference.download(CRATE))["crate"]["max_stable_version"]
        npm = json.loads(reference.download(reference.NPM + "/latest"))
        candidate = choose(current, sdk, npm["version"])
        if candidate != current:
            update(current, candidate, npm)
            reason = "New upstream release"
        elif verify_only:
            reason = "Manual verification"
        else:
            reason = "No new stable versions"
    build = verify_only or reason != "No new stable versions"
    patch = subprocess.check_output(["git", "diff", "--no-ext-diff", "HEAD", "--", *FILES], cwd=ROOT)
    PATCH.write_bytes(patch)
    version, sdk, data = candidate
    message = f"{reason} · plugin {version} · lmfpd {sdk} · lmfpd-data {data}"
    print(message)
    if os.environ.get("GITHUB_OUTPUT"):
        with open(os.environ["GITHUB_OUTPUT"], "a") as output:
            print(f"build={str(build).lower()}", file=output)
            print(f"version={version}", file=output)
            print(f"digest={hashlib.sha256(patch).hexdigest()}", file=output)
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a") as summary:
            print(message, file=summary)


def apply(digest, version):
    patch = PATCH.read_bytes()
    if hashlib.sha256(patch).hexdigest() != digest:
        raise ValueError("Update patch checksum mismatch")
    if patch:
        command("git", "apply", "--index", "--whitespace=error", str(PATCH))
    changed = command("git", "diff", "--cached", "--name-only").splitlines()
    if not set(changed).issubset(FILES) or versions()[0] != version:
        raise ValueError("Unexpected candidate files or version")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("action", choices=["plan", "apply"])
    parser.add_argument("--verify-only", action="store_true")
    args = parser.parse_args()
    if args.action == "plan":
        plan(args.verify_only)
    else:
        apply(os.environ["PLAN_SHA256"], os.environ["VERSION"])

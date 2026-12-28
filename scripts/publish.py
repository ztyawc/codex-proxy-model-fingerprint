"""Check both native builds, then release the exact source tested by the matrix."""

import argparse
import hashlib
import io
import json
import os
import tarfile
import zipfile

from upstream import MANIFEST, ROOT, command, versions


def check_plugin(plugin, author, version, cpu):
    manifest = json.load(plugin.extractfile("plugin.json"))
    if manifest["version"] != version or any(
            manifest[key] != author[key] for key in ("publisher", "name", "engines", "resources")):
        raise ValueError("Unexpected plugin manifest")
    package = manifest["package"]
    if package["target"] != {"os": "linux", "architecture": cpu} or package["protocolVersion"] != 9:
        raise ValueError("Unexpected platform or plugin protocol")
    if set(manifest["contributes"]) != {"management"} or manifest["contributes"]["management"]["version"] != 2:
        raise ValueError("Unexpected plugin capabilities")
    files = {author["main"], "web/index.html", "web/app.js", "web/app.css"}
    if set(package["files"]) != files or manifest["main"] != author["main"]:
        raise ValueError("Missing standalone plugin resources")
    for name in files:
        blob = plugin.extractfile(name).read()
        if not blob or hashlib.sha256(blob).hexdigest() != package["files"][name]:
            raise ValueError(f"Bad plugin resource: {name}")
        if name == "web/index.html" and (b"./app.js" not in blob or b"./app.css" not in blob or b'type="module"' in blob):
            raise ValueError("Invalid standalone page entry")


def check_assets(version, directory):
    author = json.loads(MANIFEST.read_text())
    checksums = []
    assets = []
    for arch, cpu in (("amd64", "x86_64"), ("arm64", "aarch64")):
        package = f"ztyawc.model-fingerprint-{version}-{cpu}-unknown-linux-gnu.tar.gz"
        bundle = f"fingerprint-{version}-linux-{arch}.zip"
        for filename in (package, bundle):
            path = directory / filename
            digest = hashlib.sha256(path.read_bytes()).hexdigest()
            checksum = directory / (filename + ".sha256")
            line = f"{digest}  {filename}"
            if checksum.read_text().strip() != line:
                raise ValueError(f"Bad checksum for {filename}")
            checksums.append(line)
            assets.extend((path, checksum))
        with zipfile.ZipFile(directory / bundle) as archive:
            if archive.read(package) != (directory / package).read_bytes():
                raise ValueError(f"Plugin mismatch in {bundle}")
            if archive.read(package + ".sha256") != (directory / (package + ".sha256")).read_bytes():
                raise ValueError(f"Plugin checksum mismatch in {bundle}")
            if set(archive.namelist()) != {package, package + ".sha256", "INSTALL.md", "LICENSE", "LICENSE-lmfpd-data"}:
                raise ValueError(f"Unexpected bundle contents in {bundle}")
            with tarfile.open(fileobj=io.BytesIO(archive.read(package)), mode="r:gz") as plugin:
                check_plugin(plugin, author, version, cpu)
    manifest = directory / "checksums.txt"
    manifest.write_text("\n".join(checksums) + "\n")
    return [*assets, manifest]


def publish(tag, notes, assets):
    repo = os.environ["GITHUB_REPOSITORY"]
    base = os.environ["GITHUB_SHA"]
    if os.environ["GITHUB_REF"] != "refs/heads/main":
        raise ValueError("Releases must run on main")
    staged = command("git", "diff", "--cached", "--name-only")
    if staged:
        command("git", "-c", "user.name=github-actions[bot]",
                "-c", "user.email=41898282+github-actions[bot]@users.noreply.github.com",
                "commit", "-m", f"chore: release fingerprint {tag}")
    head = command("git", "rev-parse", "HEAD")
    remote = command("gh", "api", f"repos/{repo}/commits/main", "--jq", ".sha")
    if remote not in (base, head):
        raise ValueError("main changed during testing. Run the workflow again.")
    if staged and remote == base:
        command("git", "tag", tag)
        # Push the tested source and tag together. Never replace an existing tag.
        command("git", "-c", "credential.helper=", "-c", "credential.helper=!gh auth git-credential",
                "push", "--atomic", "origin", "HEAD:refs/heads/main", f"refs/tags/{tag}")
    elif command("git", "rev-parse", f"refs/tags/{tag}") != head:
        raise ValueError("Retry tag does not point at the tested revision")

    title = f"模型指纹检测 {tag}"
    releases = json.loads(command("gh", "api", f"repos/{repo}/releases?per_page=100"))
    existing = next((r for r in releases if r["tag_name"] == tag), None)
    if existing:
        if not existing["draft"] or existing["name"] != title:
            raise ValueError("Refusing to replace an existing release")
    else:
        command("gh", "release", "create", tag, "--draft", "--verify-tag",
                "--title", title, "--notes-file", str(notes))
    command("gh", "release", "upload", tag, "--clobber", *map(str, assets))
    uploaded = json.loads(command("gh", "release", "view", tag, "--json", "assets"))["assets"]
    if {a["name"]: a["size"] for a in uploaded} != {p.name: p.stat().st_size for p in assets}:
        raise ValueError("Incomplete release draft")
    print(command("gh", "release", "edit", tag, "--draft=false", "--latest"))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--publish", action="store_true")
    args = parser.parse_args()
    version, sdk, data = versions()
    assets = check_assets(version, ROOT / "dist")
    notes = ROOT / "release-notes.md"
    notes.write_text(
        f"独立插件，要求 CPR 3.70.0 起的 3.x、插件协议 9 和管理能力 v2。检测 SDK lmfpd {sdk}，指纹库 lmfpd-data {data}。\n\n"
        "上传与服务器架构一致的 .tar.gz 到插件管理，切换版本并确认启用。ARM64 选择 aarch64，AMD64 选择 x86_64。"
        "从「插件 → 模型指纹检测」打开，无需挂载管理端。旧版挂载的移除步骤见 ZIP 中的 INSTALL.md。\n"
    )
    print(notes.read_text())
    if args.publish:
        publish(f"v{version}", notes, assets)

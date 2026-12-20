"""Check both native builds, then release the exact source tested by the matrix."""

import argparse
import hashlib
import io
import json
import os
import tarfile
import zipfile

from upstream import ROOT, command, host_version, versions


def check_assets(version, directory):
    host = host_version()
    checksums = []
    assets = []
    for arch, cpu in (("amd64", "x86_64"), ("arm64", "aarch64")):
        package = f"ztyawc.model-fingerprint-{version}-{cpu}-unknown-linux-gnu.tar.gz"
        bundle = f"codex-proxy-{host}-fingerprint-{version}-linux-{arch}.zip"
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
            with tarfile.open(fileobj=io.BytesIO(archive.read(package)), mode="r:gz") as plugin:
                manifest = json.load(plugin.extractfile("plugin.json"))
                if manifest["version"] != version or manifest["engines"]["codex-proxy-rs"] != "=" + host:
                    raise ValueError(f"Unexpected version in {package}")
            web = f"fingerprint-web-{host}.tar.gz"
            if not archive.read("install-web.sh"):
                raise ValueError("Missing web installer")
            with tarfile.open(fileobj=io.BytesIO(archive.read(web)), mode="r:gz") as panel:
                panel.getmember(f"fingerprint-web-{host}/index.html")
                panel.getmember(f"compose.fingerprint-{host}.yaml")
            web_sha = hashlib.sha256(archive.read(web)).hexdigest()
            if archive.read(web + ".sha256").decode().strip() != f"{web_sha}  {web}":
                raise ValueError(f"Bad web archive in {bundle}")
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
        f"适用 Codex Proxy RS {host_version()}。检测 SDK lmfpd {sdk}，指纹库 lmfpd-data {data}。\n\n"
        "首次安装或从其他 CPR 版本升级，请下载完整 ZIP，按 INSTALL.md 安装配套管理端和插件。"
        "ARM64 选择 aarch64，AMD64 选择 x86_64。\n\n"
        "如果已经挂载同一 CPR 版本的指纹管理端，只需更新插件 .tar.gz 并确认启用。"
        "可使用 checksums.txt 校验下载文件。\n"
    )
    print(notes.read_text())
    if args.publish:
        publish(f"v{version}", notes, assets)

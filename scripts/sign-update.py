"""Local-only release signer for Windows. Run with python -I. Never publishes."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import tomllib
import zipfile

from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
import win32crypt

ROOT = Path(__file__).resolve().parents[1]
PUBLIC = ROOT / "src" / "update" / "public-key.hex"
KEY = Path(os.environ["LOCALAPPDATA"]) / "GitLuneoSigning" / "ed25519.dpapi"
REPO = "ozekri/GitLuneo"
ZIP = "GitLuneo-Portable-x64.zip"
SETUP = "GitLuneo-Setup-x64.exe"
MANIFEST = "GitLuneo-update.json"
FILES = (ZIP, SETUP, "SHA256SUMS.txt")


def require(ok, message):
    if not ok:
        raise SystemExit(message)


def public(key):
    return key.public_key().public_bytes(
        serialization.Encoding.Raw, serialization.PublicFormat.Raw).hex()


def initialize():
    require(not PUBLIC.exists() and not KEY.exists(), "A key already exists. Refusing to replace it.")
    key = Ed25519PrivateKey.generate()
    raw = key.private_bytes(serialization.Encoding.Raw, serialization.PrivateFormat.Raw,
                            serialization.NoEncryption())
    sealed = win32crypt.CryptProtectData(raw, "GitLuneo updates", None, None, None, 1)
    KEY.parent.mkdir(parents=True, exist_ok=True)
    with KEY.open("xb") as f:
        f.write(sealed)
    with PUBLIC.open("x", encoding="ascii") as f:
        f.write(public(key) + "\n")
    load_key()
    print("Signing key protected with Windows DPAPI. Only the public key belongs in Git.")


def load_key():
    raw = win32crypt.CryptUnprotectData(KEY.read_bytes(), None, None, None, 1)[1]
    key = Ed25519PrivateKey.from_private_bytes(raw)
    require(public(key) == PUBLIC.read_text(encoding="ascii").strip(), "Wrong signing key")
    return key


def gh(*args):
    return subprocess.check_output(["gh", *args], cwd=ROOT, timeout=120).decode("utf-8").strip()


def git(*args):
    return subprocess.check_output(["git", *args], cwd=ROOT, timeout=30).decode("utf-8").strip()


def digest(file):
    return hashlib.sha256(file.read_bytes()).hexdigest()


def validate(folder, tag):
    archive = folder / ZIP
    size = archive.stat().st_size
    require(0 < size <= 32 * 1024**2, "Unexpected package size")
    sums = (folder / FILES[2]).read_text(encoding="ascii").splitlines()
    for name in (SETUP, ZIP):
        require(digest(folder / name) + "  " + name in sums, "Checksum mismatch")
    with zipfile.ZipFile(archive) as z:
        require(sorted(z.namelist()) == sorted(["GitLuneo.exe", "README.txt", "LICENSE.txt",
                                                "THIRD-PARTY-NOTICES.txt"]), "Unexpected ZIP contents")
        require(sum(entry.file_size for entry in z.infolist()) <= 96 * 1024**2, "ZIP too large")
        exe = z.read("GitLuneo.exe")
        require(exe[:2] == b"MZ" and z.testzip() is None, "Damaged ZIP")
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "GitLuneo.exe"
            path.write_bytes(exe)
            import win32api
            info = win32api.GetFileVersionInfo(str(path), "\\")
            major_minor, patch_build = info["ProductVersionMS"], info["ProductVersionLS"]
            ver = f"v{major_minor >> 16}.{major_minor & 65535}.{patch_build >> 16}"
            require(ver == tag, f"Executable version {ver} differs from {tag}")
    return size, digest(archive)


def sign(folder, tag):
    size, sha = validate(folder, tag)
    msg = f"GitLuneo/windows-x64/1\n{tag}\n{size}\n{sha}\n".encode("ascii")
    key = load_key()
    signature = key.sign(msg)
    key.public_key().verify(signature, msg)
    manifest = dict(tag=tag, size=size, sha256=sha, signature=signature.hex())
    out = folder / MANIFEST
    out.write_bytes((json.dumps(manifest, indent=2) + "\n").encode("ascii"))
    return out


def sign_draft(tag):
    target = git("rev-parse", tag + "^{}")
    require(gh("api", f"repos/{REPO}/commits/{tag}", "--jq", ".sha") == target,
            "The local and remote tags disagree")
    require(git("show", f"{tag}:src/update/public-key.hex") == PUBLIC.read_text().strip(),
            "The tagged app trusts a different key")
    releases = json.loads(gh("api", f"repos/{REPO}/releases?per_page=100"))
    candidates = [r for r in releases if r["tag_name"] == tag and r["draft"] and not r["prerelease"]]
    require(len(candidates) == 1, "Expected exactly one unpublished stable draft")
    release = candidates[0]
    endpoint = f"repos/{REPO}/releases/{release['id']}"
    assets = {a["name"]: a["digest"] for a in release["assets"]}
    require(set(FILES) <= assets.keys() <= set(FILES) | {MANIFEST}, "Unexpected draft files")
    runs = json.loads(gh("api", f"repos/{REPO}/actions/workflows/windows.yml/runs?head_sha={target}"))
    build = next((r["id"] for r in runs["workflow_runs"]
                  if r["status"] == "completed" and r["conclusion"] == "success"
                  and r["event"] == "push" and r["head_branch"] == tag
                  and r["head_sha"] == target), None)
    require(build, "No successful Windows tag build")
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp)
        gh("release", "download", tag, "-R", REPO, "-D", tmp,
           *[arg for name in FILES for arg in ("--pattern", name)])
        gh("run", "download", str(build), "-R", REPO, "-n", "gitluneo-windows-x64",
           "-D", str(folder / "tested"))
        for name in FILES:
            require(assets[name] == "sha256:" + digest(folder / name), "Asset mismatch")
            require(digest(folder / name) == digest(folder / "tested" / name),
                    f"{name} differs from the tested build")
        out = sign(folder, tag)
        current = json.loads(gh("api", endpoint))
        require(current["draft"] and current["tag_name"] == tag and
                {a["name"]: a["digest"] for a in current["assets"]} == assets,
                "Draft changed during signing")
        if MANIFEST not in assets:
            gh("release", "upload", tag, "-R", REPO, str(out))
        current = json.loads(gh("api", endpoint))
        require(current["draft"] and current["tag_name"] == tag and
                {a["name"]: a["digest"] for a in current["assets"]} ==
                {**assets, MANIFEST: "sha256:" + digest(out)}, "Draft signature mismatch")
        print(f"{tag} signed locally. Draft remains unpublished.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--init", action="store_true", help="One-time initialization only")
    mode.add_argument("--local", type=Path, help="Sign a trusted local dist directory without upload")
    args = parser.parse_args()
    version = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
    require(re.fullmatch(r"\d+\.\d+\.\d+", version), "Stable versions only")
    if args.init:
        initialize()
    elif args.local:
        sign(args.local, "v" + version)
    else:
        sign_draft("v" + version)

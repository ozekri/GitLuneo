"""Verify the downloadable files without relying on a Git checkout."""
import hashlib
from pathlib import Path
import re
import sys
import zipfile


def verify(label, data):
    for encoding in ("ascii", "utf-16le"):
        text = data.decode(encoding, errors="ignore")
        if re.search(r"[a-z]:[\\/]users[\\/][^\\/\x00]+[\\/]", text, re.I):
            raise ValueError(f"{label} contains a Windows profile path")
        if re.search(r"gh[pousr]_[A-Za-z0-9]{28,}|github_pat_[A-Za-z0-9_]{28,}", text):
            raise ValueError(f"{label} contains a potential credential")


def check_exe(data):
    offset = int.from_bytes(data[60:64], "little")
    if data[:2] != b"MZ" or data[offset:offset+6] != b"PE\x00\x00\x64\x86":
        raise ValueError("Expected a Windows AMD64 program")
    if re.search(rb"(vcruntime|msvcp)\d+(?:_\d+)?d?\.dll\x00", data, re.I):
        raise ValueError("The package requires an external Visual C++ runtime")
    verify("GitLuneo.exe", data)


if __name__ == "__main__":
    path = Path(sys.argv[1])
    if path.is_file():
        check_exe(path.read_bytes())
        sys.exit(0)
    files = ("GitLuneo-Setup-x64.exe", "GitLuneo-Portable-x64.zip")
    for item in files:
        verify(item, (path / item).read_bytes())
    with zipfile.ZipFile(path / files[1]) as archive:
        if sorted(archive.namelist()) != sorted([
                "GitLuneo.exe", "README.txt", "LICENSE.txt", "THIRD-PARTY-NOTICES.txt"]):
            raise ValueError("Unexpected portable payload")
        for entry in archive.namelist():
            verify(entry, archive.read(entry))
        check_exe(archive.read("GitLuneo.exe"))
    sums = "".join(f"{hashlib.sha256((path / file).read_bytes()).hexdigest()}  {file}\n" for file in files)
    (path / "SHA256SUMS.txt").write_bytes(sums.encode("ascii"))

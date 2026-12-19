"""Build a test-only old client and signed fixtures. No production key or network."""
import hashlib
import io
import json
from pathlib import Path
import shutil
import sys
import tomllib
import zipfile

from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey


root = Path(__file__).resolve().parents[1]
test = Path(sys.argv[1])
client = test / "client"
shutil.copytree(root / "src", client / "src")
shutil.copyfile(root / "build.rs", client / "build.rs")
cargo = (root / "Cargo.toml").read_text(encoding="utf-8")
version = tomllib.loads(cargo)["package"]["version"]
tag = "v" + version
for name in ("Cargo.toml", "Cargo.lock"):
    s = (root / name).read_text(encoding="utf-8")
    find = f'name = "gitluneo"\nversion = "{version}"'
    assert s.count(find) == 1
    (client / name).write_text(s.replace(find, 'name = "gitluneo"\nversion = "0.0.0"'), encoding="utf-8")

# Use a throwaway key in the old copy, never a configurable key in the shipped app.
key = Ed25519PrivateKey.generate()
pub = key.public_key().public_bytes(serialization.Encoding.Raw, serialization.PublicFormat.Raw)
(client / "src/update/public-key.hex").write_text(pub.hex(), encoding="ascii")
main = client / "src/main.rs"
code = main.read_text(encoding="utf-8")
assert code.count("fn main() {") == 1
main.write_text(code.replace("fn main() {", '''fn main() {
    if std::env::args_os().nth(1).as_deref()==Some(std::ffi::OsStr::new("--test-feed")) {
        if let Err(e)=update::test_feed() {eprintln!("{e:#}"); std::process::exit(2)}
        return
    }'''), encoding="utf-8")
with (client / "src/update/mod.rs").open("a", encoding="utf-8") as file:
    file.write(r'''
pub fn test_feed()->Result<()>{
    let release: Release=serde_json::from_slice(&std::fs::read("release.json")?)?;
    let offer=release.discover(CURRENT,PUBLIC_KEY,|_,_|Ok(std::fs::read(MANIFEST)?))?.unwrap();
    let mut last=0;
    let data=receive(std::fs::File::open(ZIP)?,&offer,|n|{last=n;true})?;
    ensure!(last==offer.size,"No final progress");
    let ticket=install::prepare(&offer,&data)?;
    ticket.approve()
}
''')

name = "GitLuneo-Portable-x64.zip"
manifest = "GitLuneo-update.json"
original = (root / "dist" / name).read_bytes()
for scenario in ["upgrade", "rollback", "corrupt"]:
    folder = test / scenario
    folder.mkdir()
    data = original
    if scenario == "rollback":
        # A correctly signed, but unlaunchable package must restore the old app.
        buf = io.BytesIO()
        with zipfile.ZipFile(buf, "w", zipfile.ZIP_DEFLATED) as z:
            for file in ("GitLuneo.exe", "LICENSE.txt", "README.txt", "THIRD-PARTY-NOTICES.txt"):
                z.writestr(file, b"cannot start")
        data = buf.getvalue()
    size = len(data)
    sha = hashlib.sha256(data).hexdigest()
    message = f"GitLuneo/windows-x64/1\n{tag}\n{size}\n{sha}\n".encode()
    doc = json.dumps(dict(tag=tag, size=size, sha256=sha, signature=key.sign(message).hex())).encode()
    if scenario == "corrupt":
        data = bytes([data[0] ^ 1]) + data[1:]
    (folder / name).write_bytes(data)
    (folder / manifest).write_bytes(doc)
    assets = [dict(name=name, state="uploaded", size=size),
              dict(name=manifest, state="uploaded", size=len(doc))]
    (folder / "release.json").write_text(json.dumps(dict(
        tag_name=tag, draft=False, prerelease=False, assets=assets)), encoding="ascii")

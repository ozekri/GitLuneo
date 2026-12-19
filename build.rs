#[path = "src/moon.rs"]
mod moon;
fn main() {
    println!("cargo:rerun-if-changed=src/moon.rs");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let n = 128usize;
    let mut ico = vec![0, 0, 1, 0, 1, 0, n as u8, n as u8, 0, 0, 1, 0, 32, 0];
    let len = (40 + n * n * 4 + n * n / 8) as u32;
    for x in [
        len,
        22,
        40,
        n as u32,
        2 * n as u32,
        0x200001,
        0,
        0,
        0,
        0,
        0,
        0,
    ] {
        ico.extend(x.to_le_bytes());
    }
    for line in moon::pixels(n).chunks_exact(n * 4).rev() {
        for p in line.as_chunks::<4>().0 {
            ico.extend([p[2], p[1], p[0], p[3]]);
        }
    }
    ico.resize(22 + len as usize, 0);
    let path = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("lune.ico");
    std::fs::write(&path, ico).unwrap();
    let mut rc = winresource::WindowsResource::new();
    rc.set_icon(path.to_str().unwrap())
        .set("ProductName", "GitLuneo")
        .set("FileDescription", "GitLuneo");
    if let Err(e) = rc.compile() {
        println!("cargo:warning=Windows icon: {e}");
    }
}

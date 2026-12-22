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
    let image = moon::icon(n, false);
    ico.extend((image.len() as u32).to_le_bytes());
    ico.extend(22u32.to_le_bytes());
    ico.extend(image);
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

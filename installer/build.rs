use std::path::PathBuf;
fn main() {
    // The finished studio program is packed into the setup program.
    let exe = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../target/release/OpenBroadcastPro.exe");
    println!("cargo:rerun-if-changed={}", exe.display());
    let data = std::fs::read(&exe).expect("build the studio first: cargo build --release in app/");
    let packed = miniz_oxide::deflate::compress_to_vec(&data, 9);
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    std::fs::write(out.join("payload.bin"), packed).unwrap();
    std::fs::write(out.join("payload.len"), data.len().to_string()).unwrap();
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=../assets/icon.ico");
        let mut r = winresource::WindowsResource::new();
        r.set_icon("../assets/icon.ico");
        r.set_manifest_file("../assets/app.manifest");
        r.set("ProductName", "Open Broadcast Pro");
        r.set("FileDescription", "Open Broadcast Pro Setup");
        if let Err(e) = r.compile() {
            println!("cargo:warning=icon not added: {e}");
        }
    }
}

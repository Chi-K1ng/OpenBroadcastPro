fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/icon.ico");
        println!("cargo:rerun-if-changed=assets/app.manifest");
        let mut r = winresource::WindowsResource::new();
        r.set_icon("assets/icon.ico");
        r.set_manifest_file("assets/app.manifest");
        r.set("ProductName", "Open Broadcast Pro");
        r.set("FileDescription", "Open Broadcast Pro");
        if let Err(e) = r.compile() {
            println!("cargo:warning=icon and manifest not added: {e}");
        }
    }
}

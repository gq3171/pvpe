fn main() {
    // Re-run when the icon changes.
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=assets/icon.png");

    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        // Multi-size ICO used by Explorer / taskbar / Alt-Tab.
        res.set_icon("assets/icon.ico");
        if let Err(err) = res.compile() {
            // Don't fail the whole build if the resource compiler is missing;
            // window icon can still be set at runtime from PNG.
            eprintln!("cargo:warning=winresource failed (exe icon skipped): {err}");
        }
    }
}

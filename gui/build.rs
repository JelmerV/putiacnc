// Embeds the app icon in the Windows executable (Explorer, taskbar, Alt-Tab).
fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../assets/patiocnc.ico");
        res.set("ProductName", "PatioCNC");
        res.set("FileDescription", "PatioCNC");
        if let Err(e) = res.compile() {
            println!("cargo:warning=could not embed the icon: {e}");
        }
    }
    println!("cargo:rerun-if-changed=../assets/patiocnc.ico");
}

//! Puts the app's icon and name into the Windows executable, so Explorer,
//! the Start menu, and the taskbar show Beresta. Other systems take the icon
//! from their bundle or desktop entry, and nothing is done for them.

fn main() {
    #[cfg(windows)]
    windows_resources();
    println!("cargo::rerun-if-changed=icon/icon.ico");
}

/// Builds the icon and the name into the executable, when it is for Windows.
#[cfg(windows)]
fn windows_resources() {
    let is_windows = std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows");
    if is_windows {
        let mut resource = winresource::WindowsResource::new();
        resource
            .set_icon("icon/icon.ico")
            .set("ProductName", "Beresta")
            .set("FileDescription", "Beresta");
        // A build without the Windows SDK's resource compiler still runs,
        // with the default icon.
        if let Err(error) = resource.compile() {
            println!("cargo::warning=the icon is not built in: {error}");
        }
    }
}

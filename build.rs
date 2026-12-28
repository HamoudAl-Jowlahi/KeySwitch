fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=icons/icon.ico");
    println!("cargo:rerun-if-changed=assets/ai_model.gz");
    println!("cargo:rerun-if-changed=permissions");

    let mut attributes = tauri_build::Attributes::new();
    if std::env::var("PROFILE").as_deref() == Ok("release") {
        let mut manifest = include_str!("app.manifest").to_owned();
        if cfg!(feature = "store") {
            manifest = manifest.replace("requireAdministrator", "asInvoker");
        }
        let windows = tauri_build::WindowsAttributes::new().app_manifest(manifest);
        attributes = attributes.windows_attributes(windows);
    }
    tauri_build::try_build(attributes).expect("failed to run tauri-build");
}

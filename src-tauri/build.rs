fn main() {
    // Without this, a new icon never gets into a program that was built before.
    println!("cargo:rerun-if-changed=icons/icon.ico");
    tauri_build::build()
}

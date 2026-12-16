fn main() {
    // Changing the package version instead would throw away the incremental cache.
    println!("cargo::rerun-if-env-changed=ROALT_QA_VERSION");
    if let Ok(version) = std::env::var("ROALT_QA_VERSION") {
        println!("cargo::rustc-env=CARGO_PKG_VERSION={version}");
    }
    tauri_build::build()
}

fn main() {
    println!("cargo:rerun-if-changed=assets/gpuroute.rc");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=assets/third-party/NOTICES.txt");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        assert!(
            std::env::var("CARGO_CFG_TARGET_FEATURE")
                .unwrap_or_default()
                .split(',')
                .any(|feature| feature == "crt-static"),
            "Windows candidate requires the configured static CRT; check overriding RUSTFLAGS"
        );
        assert_eq!(
            env!("CARGO_PKG_VERSION"),
            "1.1.3",
            "Update PE resources with package version"
        );
        embed_resource::compile("assets/gpuroute.rc", embed_resource::NONE)
            .manifest_required()
            .expect("Windows version/icon resources are required");
    }
}

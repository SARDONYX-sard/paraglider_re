//! Version information of the DLL (file properties > Details) and linker flags.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    // `cstd` of CommonLib-SkyrimLib has `#[link(name = "msvcrt")]`, which brings
    // the Visual C++ Redistributable back in spite of `crt-static`. This library
    // of the same name is found first and uses the static C runtime instead.
    println!("cargo:rerun-if-changed=msvcrt.c");
    cc::Build::new()
        .file("msvcrt.c")
        .cargo_metadata(false)
        .compile("msvcrt");
    let out_dir = std::env::var("OUT_DIR").expect("set by cargo");
    println!("cargo:rustc-link-search=native={out_dir}");

    // File and product version come from `Cargo.toml` by themselves.
    winresource::WindowsResource::new()
        .set("FileDescription", env!("CARGO_PKG_DESCRIPTION"))
        .set("ProductName", env!("CARGO_PKG_NAME"))
        .set("OriginalFilename", "Paraglider.dll")
        .set("InternalName", env!("CARGO_PKG_NAME"))
        .set("CompanyName", env!("CARGO_PKG_AUTHORS"))
        .set(
            "LegalCopyright",
            concat!(
                "Copyright (C) 2026 ",
                env!("CARGO_PKG_AUTHORS"),
                ", ",
                env!("CARGO_PKG_LICENSE"),
                ". Based on the original plugin, Copyright (c) 2022 Loki, MIT"
            ),
        )
        .set("Comments", env!("CARGO_PKG_REPOSITORY"))
        .compile()
        .expect("the Windows SDK (rc.exe) is needed for the version information");
}

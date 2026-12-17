//! `cargo xtask build [--release] [DEST]`: builds the plugin and lays it out
//! as a Mod Organizer mod (default: `./build/mods/paraglider_re`), together
//! with the files in `mod/`.

use std::{
    error::Error,
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};

const NAME: &str = "paraglider_re";
/// Same name as the DLL of the original and the NG version, so that this mod
/// replaces it instead of running next to it.
const DLL: &str = "Paraglider.dll";

fn main() -> Result<(), Box<dyn Error>> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) != Some("build") {
        return Err("usage: cargo xtask build [--release] [DEST]".into());
    }
    args.remove(0);
    let release = args.iter().any(|arg| arg == "--release");
    let dest = args.iter().find(|arg| !arg.starts_with("--"));
    let dest = dest.map_or_else(|| PathBuf::from("build/mods").join(NAME), PathBuf::from);

    let mut cargo = Command::new("cargo");
    cargo.args(["build", "--locked", "-p", NAME]);
    if release {
        cargo.arg("--release");
    }
    if !cargo.status()?.success() {
        return Err("cargo build failed".into());
    }

    let plugins = dest.join("SKSE/Plugins");
    fs::create_dir_all(&plugins)?;
    let target = PathBuf::from("target").join(if release { "release" } else { "debug" });
    fs::copy(target.join(format!("{NAME}.dll")), plugins.join(DLL))?;
    // The DLL refers to the PDB by its original name.
    let pdb = format!("{NAME}.pdb");
    fs::copy(target.join(&pdb), plugins.join(&pdb))?;
    copy_dir(Path::new("mod"), &dest)?;
    println!("{}", dest.display());
    Ok(())
}

/// Copies `from` over `to`.
fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let (source, dest) = (entry.path(), to.join(entry.file_name()));
        if source.is_dir() {
            copy_dir(&source, &dest)?;
        } else {
            fs::copy(source, dest)?;
        }
    }
    Ok(())
}

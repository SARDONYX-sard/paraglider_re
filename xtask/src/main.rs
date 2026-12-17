//! Tasks of this repository, see [`USAGE`].

use std::{
    error::Error,
    fs, io,
    ops::Range,
    path::{self, Path},
    process::Command,
};

use semver::Version;

const USAGE: &str = "\
usage:
  cargo xtask build [--release] [DIR]
      Build the mod into DIR (default: build/mods/paraglider_re).
  cargo install-bin <DIR>
      Same as `cargo xtask build --release <DIR>`. DIR is the mod folder, such
      as \"D:/MO2/mods/paraglider_re\". Existing settings are kept.
  cargo release <VERSION | --major | --minor | --patch> [--no-push]
      Test, set the version, commit, tag `vVERSION` and push both, which makes
      CI publish a GitHub release. VERSION is like 0.0.1 or v0.1.1-beta.1.
      The options raise that part of the current version; 0.2.0-beta.1 becomes
      0.2.0 with --minor or --patch.";

const NAME: &str = "paraglider_re";
/// Same name as the DLL of the original and the NG version, so that this mod
/// replaces it instead of running next to it.
const DLL: &str = "Paraglider.dll";
const BRANCH: &str = "main";

type Result<T = ()> = std::result::Result<T, Box<dyn Error>>;

fn main() {
    if let Err(error) = run() {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("xtask has no parent folder")?;
    // Relative to where the user is, not to the repository.
    let dir = |dir: &str| path::absolute(dir);
    let default_dir = || root.join("build").join("mods").join(NAME);

    let is_value = |arg: &str| !arg.is_empty() && !arg.starts_with('-');
    match args[..] {
        ["build"] => build(root, false, &default_dir()),
        ["build", "--release"] => build(root, true, &default_dir()),
        ["build", to] if is_value(to) => build(root, false, &dir(to)?),
        ["build", "--release", to] | ["build", to, "--release"] | ["install-bin", to]
            if is_value(to) =>
        {
            build(root, true, &dir(to)?)
        }
        ["release", ref options @ ..] => {
            let push = !options.contains(&"--no-push");
            let mut rest = options.iter().filter(|option| **option != "--no-push");
            match (rest.next(), rest.next()) {
                (Some(version), None) => release(root, version, push),
                _ => Err(USAGE.into()),
            }
        }
        _ => Err(USAGE.into()),
    }
}

/// Builds the plugin and lays it out as a Mod Organizer mod, together with the
/// files in `mod/`.
fn build(root: &Path, release: bool, dest: &Path) -> Result {
    let mut args = vec!["build", "--locked", "-p", NAME];
    if release {
        args.push("--release");
    }
    exec(root, "cargo", &args)?;

    let target = root
        .join("target")
        .join(if release { "release" } else { "debug" });
    let dll = target.join(format!("{NAME}.dll"));
    // Would need the Visual C++ Redistributable, see `.cargo/config.toml`.
    let bytes = fs::read(&dll)?;
    if bytes.windows(12).any(|name| name == b"VCRUNTIME140") {
        return Err("the C runtime is not linked statically".into());
    }

    let plugins = dest.join("SKSE/Plugins");
    fs::create_dir_all(&plugins)?;
    fs::copy(&dll, plugins.join(DLL))
        .map_err(|error| format!("could not write {DLL} (is the game running?): {error}"))?;
    // The DLL refers to the PDB by its original name.
    let pdb = format!("{NAME}.pdb");
    fs::copy(target.join(&pdb), plugins.join(&pdb))?;
    copy_dir(&root.join("mod"), dest)?;
    println!("{}", dest.display());
    Ok(())
}

fn release(root: &Path, version: &str, push: bool) -> Result {
    let path = root.join("Cargo.toml");
    let manifest = fs::read_to_string(&path)?;
    let range = version_range(&manifest)?;
    let current = Version::parse(&manifest[range.clone()])?;
    let version = next_version(&current, version)?;
    let tag = format!("v{version}");

    // Everything that can fail comes before the first change.
    if output(root, &["branch", "--show-current"])? != BRANCH {
        return Err(format!("releases are made from the `{BRANCH}` branch").into());
    }
    if !output(root, &["status", "--porcelain"])?.is_empty() {
        return Err("commit or stash your changes first".into());
    }
    if !output(root, &["tag", "--list", &tag])?.is_empty() {
        return Err(format!("tag {tag} already exists").into());
    }
    exec(root, "cargo", &["test", "--workspace", "--locked"])?;

    if version != current {
        let mut manifest = manifest;
        manifest.replace_range(range, &version.to_string());
        fs::write(&path, manifest)?;
        // Only writes the new version of the own crates to Cargo.lock.
        exec(root, "cargo", &["update", "--workspace", "--offline"])?;
        let message = format!("chore: release {tag}");
        let files = ["Cargo.toml", "Cargo.lock"];
        exec(
            root,
            "git",
            &["commit", "-m", &message, "--", files[0], files[1]],
        )?;
    }
    exec(root, "git", &["tag", "-a", &tag, "-m", &tag])?;

    let push_args = ["push", "--atomic", "origin", BRANCH, &tag];
    if push {
        exec(root, "git", &push_args)?;
        println!("Released {tag}");
    } else {
        println!("Tagged {tag}, to publish: git {}", push_args.join(" "));
    }
    Ok(())
}

/// `--major`, `--minor`, `--patch` or the version itself.
fn next_version(current: &Version, wanted: &str) -> Result<Version> {
    let Version {
        major,
        minor,
        patch,
        ..
    } = *current;
    // 0.2.0-beta.1 comes before 0.2.0, so that one is the next minor version.
    let pre = !current.pre.is_empty();
    Ok(match wanted {
        "--major" if pre && (minor, patch) == (0, 0) => Version::new(major, 0, 0),
        "--major" => Version::new(major + 1, 0, 0),
        "--minor" if pre && patch == 0 => Version::new(major, minor, 0),
        "--minor" => Version::new(major, minor + 1, 0),
        "--patch" if pre => Version::new(major, minor, patch),
        "--patch" => Version::new(major, minor, patch + 1),
        option if option.starts_with('-') => return Err(USAGE.into()),
        version => Version::parse(version.strip_prefix('v').unwrap_or(version))
            .map_err(|error| format!("`{version}` is not a version like 0.0.1: {error}"))?,
    })
}

/// Where the version in `[workspace.package]` is.
fn version_range(manifest: &str) -> Result<Range<usize>> {
    let find = || {
        let section = manifest.find("[workspace.package]")?;
        let key = section + manifest[section..].find("\nversion")?;
        let start = key + manifest[key..].find('"')? + 1;
        let end = start + manifest[start..].find('"')?;
        Some(start..end)
    };
    Ok(find().ok_or("no version in [workspace.package] of Cargo.toml")?)
}

fn exec(root: &Path, program: &str, args: &[&str]) -> Result {
    let status = Command::new(program)
        .args(args)
        .current_dir(root)
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("`{program} {}` failed", args.join(" ")).into())
    }
}

/// What a git command prints.
fn output(root: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git").args(args).current_dir(root).output()?;
    if !output.status.success() {
        let error = String::from_utf8_lossy(&output.stderr);
        return Err(format!("`git {}` failed: {error}", args.join(" ")).into());
    }
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_own_version() {
        let manifest = "[workspace.package]\nrust-version = \"1.99\"\nversion      = \"0.1.0\"\n\n\
                        [workspace.dependencies]\nserde = { version = \"1.0\" }\n";
        assert_eq!(&manifest[version_range(manifest).unwrap()], "0.1.0");
        assert!(version_range("[package]").is_err());
    }

    #[test]
    fn next_versions() {
        let next = |current: &str, wanted: &str| {
            next_version(&Version::parse(current).unwrap(), wanted)
                .map(|version| version.to_string())
                .ok()
        };
        for (current, wanted, expected) in [
            ("0.1.2", "--major", "1.0.0"),
            ("0.1.2", "--minor", "0.2.0"),
            ("0.1.2", "--patch", "0.1.3"),
            ("0.2.0-beta.1", "--patch", "0.2.0"),
            ("0.2.0-beta.1", "--minor", "0.2.0"),
            ("0.2.0-beta.1", "--major", "1.0.0"),
            ("0.2.1-beta.1", "--minor", "0.3.0"),
            ("1.0.0-rc.1", "--major", "1.0.0"),
            ("0.1.2", "v0.1.1-beta.1", "0.1.1-beta.1"),
        ] {
            assert_eq!(next(current, wanted).as_deref(), Some(expected), "{wanted}");
        }
        assert_eq!(next("0.1.2", "--huge"), None);
        assert_eq!(next("0.1.2", "abc"), None);
    }
}

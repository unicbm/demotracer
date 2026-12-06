use std::{env, fs, io, path::Path, process::Command};

fn copy_source(source: &Path, destination: &Path) -> io::Result<()> {
    fs::create_dir_all(destination)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let path = entry.path();
        let target = destination.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_source(&path, &target)?;
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            // The public submodule may be checked out with CRLF on Windows.
            fs::write(target, fs::read_to_string(path)?.replace("\r\n", "\n"))?;
        } else {
            fs::copy(path, target)?;
        }
    }
    Ok(())
}

fn main() -> io::Result<()> {
    let source = Path::new("../../../third_party/demoparser/src/parser/src");
    let patch = Path::new("parallel-player-columns.patch");
    println!("cargo:rerun-if-changed={}", source.display());
    println!("cargo:rerun-if-changed={}", patch.display());

    let out = env::var_os("OUT_DIR").expect("Cargo sets OUT_DIR");
    let out = Path::new(&out);
    let generated = out.join("parser-src");
    if generated.exists() {
        fs::remove_dir_all(&generated)?;
    }
    copy_source(source, &generated)?;

    // Apply relative to this generated tree even when Cargo's target is inside a Git checkout.
    let status = Command::new("git")
        .current_dir(&generated)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env("GIT_CEILING_DIRECTORIES", out)
        .args(["apply", "--whitespace=nowarn"])
        .stdin(fs::File::open(patch)?)
        .status()?;
    if !status.success() {
        return Err(io::Error::other(
            "failed to apply parallel-player-columns.patch to the pinned parser",
        ));
    }
    Ok(())
}

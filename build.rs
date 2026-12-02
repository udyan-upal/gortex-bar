use std::env;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

fn collect_files(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_files(root, &path, out);
        } else if path.is_file()
            && let Ok(rel) = path.strip_prefix(root)
        {
            let posix = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            out.push((posix, path));
        }
    }
}

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let web_dir = manifest_dir.join("build").join("web");
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let dest = out_dir.join("bundled_web.rs");

    println!("cargo:rerun-if-changed=build/web");
    println!("cargo:rerun-if-changed=build/web/index.html");

    let mut files = Vec::new();
    if web_dir.join("index.html").is_file() {
        collect_files(&web_dir, &web_dir, &mut files);
        files.sort_by(|a, b| a.0.cmp(&b.0));
    }

    let file = File::create(&dest).expect("failed to create bundled_web.rs");
    let mut w = BufWriter::new(file);
    writeln!(w, "/// Static web dashboard files embedded at compile time from `build/web/`.").unwrap();
    writeln!(w, "pub static BUNDLED_WEB_FILES: &[(&str, &[u8])] = &[").unwrap();
    for (rel, abs) in &files {
        let abs_str = abs.canonicalize().unwrap_or_else(|_| abs.clone());
        writeln!(
            w,
            "    ({rel:?}, include_bytes!({:?})),",
            abs_str.to_string_lossy()
        )
        .unwrap();
    }
    writeln!(w, "];").unwrap();
    w.flush().unwrap();
}

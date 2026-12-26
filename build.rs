// Keep editable shots and the installed binary's preset library in sync.
use std::{env, fs, path::PathBuf};

fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=examples");
    let mut presets = Vec::new();
    for entry in fs::read_dir("examples")? {
        let path = entry?.path();
        if path.extension().is_some_and(|ext| ext == "fx") && path.is_file() {
            let id = path
                .file_stem()
                .and_then(|s| s.to_str())
                .expect("UTF-8 preset name");
            presets.push(format!("({id:?}, include_str!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/examples/\", {id:?}, \".fx\")))"));
        }
    }
    presets.sort();
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(
        out.join("presets.rs"),
        format!("&[{}]", presets.join(",\n")),
    )
}

use std::fs;
use std::path::PathBuf;

fn main() {
    tauri_build::build();
    generate_locale_data();
}

/// Embeds every locales/<code>/*.json file into the Rust binary. Adding a
/// language therefore only needs a new directory under `locales/`; no Rust
/// source edit is required.
fn generate_locale_data() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let locales_dir = manifest.join("..").join("locales");
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed={}", locales_dir.display());

    let mut entries: Vec<(String, PathBuf)> = Vec::new();
    if let Ok(locale_dirs) = fs::read_dir(&locales_dir) {
        for locale_entry in locale_dirs.flatten() {
            let locale_path = locale_entry.path();
            if !locale_path.is_dir() {
                continue;
            }
            let code = locale_entry.file_name().to_string_lossy().to_string();
            if let Ok(files) = fs::read_dir(&locale_path) {
                let mut json_files: Vec<PathBuf> = files
                    .flatten()
                    .map(|entry| entry.path())
                    .filter(|path| {
                        path.extension()
                            .and_then(|ext| ext.to_str())
                            .map(|ext| ext.eq_ignore_ascii_case("json"))
                            .unwrap_or(false)
                    })
                    .collect();
                json_files.sort();
                for path in json_files {
                    println!("cargo:rerun-if-changed={}", path.display());
                    entries.push((code.clone(), path));
                }
            }
        }
    }

    let mut generated = String::from("pub static LOCALE_FILES: &[(&str, &str)] = &[\n");
    for (code, path) in entries {
        let path = path.to_string_lossy().replace('\\', "/");
        generated.push_str(&format!(
            "    ({code:?}, include_str!(r\"{path}\")),\n"
        ));
    }
    generated.push_str("];\n");

    let output = out_dir.join("locale_files.rs");
    fs::write(&output, generated).expect("failed to write generated locale data");
}

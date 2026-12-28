use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let ui_dir = manifest_dir.join("../../ui");
    let manifest_path = ui_dir.join("manifest.txt");
    println!("cargo:rerun-if-changed={}", manifest_path.display());
    let manifest = fs::read_to_string(&manifest_path).expect("read ui/manifest.txt");
    let mut index = Vec::new();
    let mut style = Vec::new();
    let mut app = Vec::new();
    for line in manifest.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<_> = line.split_whitespace().collect();
        assert_eq!(parts.len(), 2, "invalid ui manifest line: {line}");
        let (kind, relative) = (parts[0], parts[1]);
        let path = Path::new(relative);
        assert!(
            !path.is_absolute() && !path.components().any(|c| c.as_os_str() == ".."),
            "ui manifest path must stay inside ui/: {relative}"
        );
        let source = ui_dir.join(path);
        assert!(source.is_file(), "ui manifest entry missing: {relative}");
        println!("cargo:rerun-if-changed={}", source.display());
        match kind {
            "index" => index.push(relative),
            "style" => style.push(relative),
            "app" => app.push(relative),
            other => panic!("unknown ui manifest kind: {other}"),
        }
    }
    assert_eq!(index.len(), 1, "exactly one UI index is required");
    assert!(!style.is_empty() && !app.is_empty());
    let mut generated = String::new();
    generated.push_str("pub(crate) const INDEX_HTML: &str = include_str!(concat!(\n    env!(\"CARGO_MANIFEST_DIR\"),\n    \"/../../ui/");
    generated.push_str(index[0]);
    generated.push_str("\"\n));\n\n");
    for (name, entries) in [("STYLE_CSS_PARTS", style), ("APP_JS_PARTS", app)] {
        generated.push_str(&format!("const {name}: &[&str] = &[\n"));
        for entry in entries {
            generated.push_str("    include_str!(concat!(\n        env!(\"CARGO_MANIFEST_DIR\"),\n        \"/../../ui/");
            generated.push_str(entry);
            generated.push_str("\"\n    )),\n");
        }
        generated.push_str("];\n\n");
    }
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    fs::write(out_dir.join("ui_assets.rs"), generated).expect("write generated ui assets");
}

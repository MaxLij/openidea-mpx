use std::fs;
use std::path::{Path, PathBuf};

use openidea_plugin::syntax::SyntaxProvider;
use openidea_plugin_ybentech_mpx::Mpx;

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().and_then(|n| n.to_str()) == Some("node_modules") {
                continue;
            }
            collect(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("mpx") {
            out.push(path);
        }
    }
}

#[test]
fn parses_every_repo_mpx_file() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../mini-programs");
    if !root.exists() {
        return;
    }
    let mut files = Vec::new();
    collect(&root, &mut files);
    assert!(!files.is_empty());
    let mut plugin = Mpx::default();
    for file in files {
        let src = fs::read_to_string(&file).unwrap();
        let tokens = plugin.highlights("mpx", &src);
        let mut prev_end = 0;
        for t in &tokens {
            assert!(t.range.start < t.range.end, "{file:?} {t:?}");
            assert!(t.range.end <= src.len(), "{file:?} {t:?}");
            assert!(t.range.start >= prev_end, "overlap in {file:?} at {t:?}");
            assert!(src.is_char_boundary(t.range.start) && src.is_char_boundary(t.range.end));
            prev_end = t.range.end;
        }
        let _ = plugin.outline("mpx", &src);
        let _ = plugin.folding("mpx", &src);
    }
}

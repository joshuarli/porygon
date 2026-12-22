//! Embeds the built frontend and the source revision.

use std::env;
use std::fs;
use std::path::Path;
use std::process::Command;

fn main() {
    println!("cargo::rustc-env=PORYGON_PLAY_REVISION={}", git(&["rev-parse", "--short=12", "HEAD"]).as_deref().unwrap_or("unknown"));
    if let Some(log) = git(&["rev-parse", "--path-format=absolute", "--git-path", "logs/HEAD"]) {
        println!("cargo::rerun-if-changed={log}");
    }
    let dist = Path::new(&env::var("CARGO_MANIFEST_DIR").expect("cargo sets it")).join("web/dist");
    println!("cargo::rerun-if-changed=web/dist");
    let mut files: Vec<_> = fs::read_dir(&dist)
        .map(|entries| entries.map(|entry| entry.expect("a readable web/dist").path()).collect())
        .unwrap_or_default();
    files.sort();
    if !files.contains(&dist.join("index.html")) {
        println!("cargo::error=web/dist is missing: run `make play-build` in the repository root");
        return;
    }
    let mut table = String::from("const ASSETS: &[Asset] = &[\n");
    for file in files {
        let name = file.file_name().and_then(|name| name.to_str()).expect("asset names are UTF-8");
        let content_type = match file.extension().and_then(|extension| extension.to_str()) {
            Some("html") => "text/html; charset=utf-8",
            Some("js") => "text/javascript; charset=utf-8",
            Some("css") => "text/css; charset=utf-8",
            Some("svg") => "image/svg+xml",
            Some("txt") => "text/plain; charset=utf-8",
            _ => panic!("no content type for {name}"),
        };
        table.push_str(&format!(
            "    Asset {{ path: {:?}, content_type: {content_type:?}, body: include_bytes!({:?}) }},\n",
            format!("/{name}"),
            file.to_str().expect("asset paths are UTF-8"),
        ));
    }
    table.push_str("];\n");
    let output = Path::new(&env::var("OUT_DIR").expect("cargo sets it")).join("assets.rs");
    fs::write(output, table).expect("OUT_DIR is writable");
}

/// A source tree without git still builds.
fn git(arguments: &[&str]) -> Option<String> {
    let output = Command::new("git").args(arguments).output().ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    output.status.success().then(|| text.trim().to_owned())
}

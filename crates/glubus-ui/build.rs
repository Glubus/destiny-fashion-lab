//! Writes each component's styles, minified, to OUT_DIR (`<folder>.min.css`) for the component's `SHEET`. The `.css` files stay readable; an invalid one stops the
//! build here. The same few lines are in the site's `build.rs`.

#[path = "build/gpui_tokens/mod.rs"]
mod gpui_tokens;

use lightningcss::stylesheet::{MinifyOptions, ParserOptions, PrinterOptions, StyleSheet};
use std::{
    collections::HashMap,
    env, fs,
    path::{Path, PathBuf},
};

fn minify(name: &str, css: &str) -> String {
    let options = ParserOptions { filename: name.to_owned(), ..ParserOptions::default() };
    let mut sheet = StyleSheet::parse(css, options).unwrap_or_else(|error| panic!("{name} is not CSS: {error}"));
    sheet.minify(MinifyOptions::default()).unwrap_or_else(|error| panic!("{name} does not minify: {error}"));
    sheet.to_css(PrinterOptions { minify: true, ..PrinterOptions::default() }).unwrap_or_else(|error| panic!("{name} does not print: {error}")).code
}

/// Walks `dir` for `.css` files. `seen` maps each component folder's name to its file: the name is the key of `OUT_DIR` and of the `SHEET`, so a second
/// folder (in another kind) or a second file in the same folder with it would overwrite the first.
fn walk(dir: &Path, out: &Path, seen: &mut HashMap<String, PathBuf>) {
    for entry in fs::read_dir(dir).expect("the source folder reads").flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, out, seen);
        } else if path.extension().is_some_and(|extension| extension == "css") {
            let folder = path.parent().and_then(Path::file_name).expect("a css file has a folder").to_string_lossy().into_owned();
            if let Some(first) = seen.insert(folder.clone(), path.clone()) {
                panic!("{} and {} share the component name `{folder}`: it names the minified sheet, so a component's folder name must be unique across kinds", first.display(), path.display());
            }
            let css = fs::read_to_string(&path).expect("the css file reads");
            fs::write(out.join(format!("{folder}.min.css")), minify(&path.display().to_string(), &css)).expect("OUT_DIR is writable");
        }
    }
}

fn main() {
    let out = env::var_os("OUT_DIR").expect("cargo sets OUT_DIR");
    walk(Path::new("src"), Path::new(&out), &mut HashMap::new());
    let base = fs::read_to_string("style/base.css").expect("style/base.css reads");
    fs::write(Path::new(&out).join("base.min.css"), minify("style/base.css", &base)).expect("OUT_DIR is writable");
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=style");
    println!("cargo:rerun-if-changed=build");
    if env::var_os("CARGO_FEATURE_GPUI").is_some() {
        gpui_tokens::generate();
    }
}

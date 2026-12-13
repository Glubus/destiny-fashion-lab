//! Writes each component's styles, minified, to OUT_DIR (`<folder>.min.css`) for the component's `SHEET`. The `.css` files stay readable; an invalid one stops the
//! build here. The same few lines are in the site's `build.rs`.

use lightningcss::stylesheet::{MinifyOptions, ParserOptions, PrinterOptions, StyleSheet};
use std::{env, fs, path::Path};

fn minify(name: &str, css: &str) -> String {
    let options = ParserOptions { filename: name.to_owned(), ..ParserOptions::default() };
    let mut sheet = StyleSheet::parse(css, options).unwrap_or_else(|error| panic!("{name} is not CSS: {error}"));
    sheet.minify(MinifyOptions::default()).unwrap_or_else(|error| panic!("{name} does not minify: {error}"));
    sheet.to_css(PrinterOptions { minify: true, ..PrinterOptions::default() }).unwrap_or_else(|error| panic!("{name} does not print: {error}")).code
}

fn walk(dir: &Path, out: &Path) {
    for entry in fs::read_dir(dir).expect("the source folder reads").flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, out);
        } else if path.extension().is_some_and(|extension| extension == "css") {
            let folder = path.parent().and_then(Path::file_name).expect("a css file has a folder").to_string_lossy().into_owned();
            let css = fs::read_to_string(&path).expect("the css file reads");
            fs::write(out.join(format!("{folder}.min.css")), minify(&path.display().to_string(), &css)).expect("OUT_DIR is writable");
        }
    }
}

fn main() {
    let out = env::var_os("OUT_DIR").expect("cargo sets OUT_DIR");
    walk(Path::new("src"), Path::new(&out));
    let base = fs::read_to_string("style/base.css").expect("style/base.css reads");
    fs::write(Path::new(&out).join("base.min.css"), minify("style/base.css", &base)).expect("OUT_DIR is writable");
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=style");
}

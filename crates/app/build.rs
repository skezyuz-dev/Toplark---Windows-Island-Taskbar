//! Embeds the icon, version info and manifest into toplark.exe.
fn main() {
    println!("cargo:rerun-if-changed=res");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_WINDOWS").is_err() {
        return;
    }
    let v = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
    let mut n = v.split(['.', '-']).filter_map(|p| p.parse::<u16>().ok()).chain(std::iter::repeat(0));
    let quad = [n.next(), n.next(), n.next(), Some(0)].map(|p| p.unwrap_or(0).to_string()).join(",");
    let out = std::env::var("OUT_DIR").unwrap_or_default();
    // A header rather than macros on the command line, whose quotes windres and rc read differently.
    let header = format!("#define TOPLARK_VERSION {quad}\n#define TOPLARK_VERSION_STR \"{v}\"\n");
    std::fs::write(std::path::Path::new(&out).join("version.h"), header).expect("cannot write version.h");
    // Optional so that `cargo check` for MSVC works on machines without a resource compiler.
    embed_resource::compile("res/toplark.rc", embed_resource::ParamsIncludeDirs([out]))
        .manifest_optional()
        .expect("resource compiler failed");
}

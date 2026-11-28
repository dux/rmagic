// rs-vips links `vips` by name only. On macOS/Linux pkg-config adds the search path (Homebrew is
// not on the default linker path); on Windows VIPS_DIR points at libvips' own Windows build.
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-env-changed=VIPS_DIR");
        let dir = std::env::var("VIPS_DIR")
            .expect("set VIPS_DIR to an unpacked vips-dev-x64-all zip from github.com/libvips/build-win64-mxe");
        println!("cargo:rustc-link-search=native={dir}/lib");
        // rs-vips calls GObject directly but links only libvips on Windows
        println!("cargo:rustc-link-lib=dylib=libgobject-2.0");
        println!("cargo:rustc-link-lib=dylib=libglib-2.0");
        return;
    }
    pkg_config::Config::new()
        .atleast_version("8.15")
        .probe("vips")
        .expect("libvips >= 8.15 not found (macOS: brew install vips, Debian/Ubuntu: apt install libvips-dev)");
}

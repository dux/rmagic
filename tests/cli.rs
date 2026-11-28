// The contract callers rely on: `info` for upload size checks, `convert` for AVIF originals
// (shrink into 1600x1600 under a pixel limit) and for AVIF/JPEG width variants, `doctor`.

use std::path::Path;
use std::process::{Command, Output};
use std::sync::Once;

use rs_vips::{Vips, VipsImage};
use tempfile::TempDir;

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");

/// Common upload formats; all fixtures are 64x48. libvips' Windows build has no HEVC decoder.
#[cfg(not(windows))]
const UPLOAD_FORMATS: [&str; 7] = ["jpg", "png", "gif", "webp", "tiff", "heic", "avif"];
#[cfg(windows)]
const UPLOAD_FORMATS: [&str; 6] = ["jpg", "png", "gif", "webp", "tiff", "avif"];

fn fixture(name: &str) -> String {
    format!("{FIXTURES}/{name}")
}

fn rmagic(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rmagic")).args(args).output().expect("run rmagic")
}

fn convert(args: &[&str]) {
    let out = rmagic(&[&["convert"][..], args].concat());
    assert!(out.status.success(), "convert {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

fn open(path: &str) -> VipsImage {
    static INIT: Once = Once::new();
    INIT.call_once(|| Vips::init("rmagic-test").expect("init libvips"));
    VipsImage::new_from_file(path).expect("open image")
}

fn size(image: &VipsImage) -> (i32, i32) {
    (image.get_width(), image.get_height())
}

fn loader(image: &VipsImage) -> String {
    image.get_string("vips-loader").expect("vips-loader")
}

fn has_exif(image: &VipsImage) -> bool {
    image.get_typeof("exif-data").expect("typeof") != 0
}

fn pixel(path: &str, x: i32, y: i32) -> Vec<f64> {
    open(path).getpoint(x, y).expect("getpoint")
}

fn tmp_path(dir: &TempDir, name: &str) -> String {
    dir.path().join(name).to_str().unwrap().to_string()
}

/// base.jpg turned on its side by an EXIF orientation tag (6: rotate 90 to display).
fn rotated_jpeg(dir: &TempDir) -> String {
    let path = tmp_path(dir, "rotated.jpg");
    let mut image = open(&fixture("base.jpg")).copy().unwrap();
    image.set_int("orientation", 6).unwrap();
    image.jpegsave(&path).unwrap();
    let saved = open(&path);
    assert_eq!(saved.get_orientation(), 6);
    assert!(has_exif(&saved));
    path
}

#[test]
fn info_prints_size_of_every_upload_format() {
    for ext in UPLOAD_FORMATS {
        let out = rmagic(&["info", &fixture(&format!("base.{ext}"))]);
        assert!(out.status.success(), "{ext}: {}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(String::from_utf8_lossy(&out.stdout), "64x48\n", "{ext}");
    }
}

#[test]
fn info_prints_upright_size_of_rotated_photo() {
    let dir = TempDir::new().unwrap();
    let out = rmagic(&["info", &rotated_jpeg(&dir)]);
    assert_eq!(String::from_utf8_lossy(&out.stdout), "48x64\n");
}

#[test]
fn converts_every_upload_format_to_avif_without_enlarging() {
    let dir = TempDir::new().unwrap();
    for ext in UPLOAD_FORMATS {
        let out = tmp_path(&dir, &format!("{ext}.avif"));
        convert(&[&fixture(&format!("base.{ext}")), &out, "-r", "1600x1600", "-q", "85", "--max-pixels", "64000000"]);
        let image = open(&out);
        assert_eq!(loader(&image), "heifload", "{ext}");
        assert_eq!(image.get_string("heif-compression").unwrap(), "av1", "{ext}");
        assert_eq!(size(&image), (64, 48), "{ext}");
    }
}

#[test]
fn resize_fits_box_keeping_aspect_ratio() {
    let dir = TempDir::new().unwrap();
    for (i, (fit, want)) in [("32x32", (32, 24)), ("16", (16, 12)), ("x12", (16, 12)), ("300", (64, 48))].into_iter().enumerate() {
        // libvips caches opened files by name: one output path per case
        let out = tmp_path(&dir, &format!("out{i}.avif"));
        convert(&[&fixture("base.jpg"), &out, "-r", fit]);
        assert_eq!(size(&open(&out)), want, "-r {fit}");
    }
}

#[test]
fn cuts_avif_and_jpeg_width_variants_from_avif_original() {
    let dir = TempDir::new().unwrap();
    for (ext, want_loader) in [("avif", "heifload"), ("jpg", "jpegload")] {
        let out = tmp_path(&dir, &format!("variant.{ext}"));
        convert(&[&fixture("base.avif"), &out, "-r", "32", "-q", "85"]);
        let image = open(&out);
        assert_eq!(loader(&image), want_loader);
        assert_eq!(size(&image), (32, 24), "{ext}");
    }
}

#[test]
fn keeps_transparency_in_avif_and_flattens_it_onto_white_in_jpeg() {
    let dir = TempDir::new().unwrap();
    // 8-bit and 16-bit PNG: left half opaque red, right half transparent
    for src in ["alpha.png", "alpha16.png"] {
        let avif = tmp_path(&dir, &format!("{src}.avif"));
        convert(&[&fixture(src), &avif]);
        assert_eq!(pixel(&avif, 50, 24)[3], 0.0, "{src} avif alpha");

        let jpg = tmp_path(&dir, &format!("{src}.jpg"));
        convert(&[&fixture(src), &jpg]);
        let clear = pixel(&jpg, 50, 24);
        assert!(clear.iter().all(|&v| v >= 250.0), "{src} transparent -> {clear:?}");
        let red = pixel(&jpg, 10, 24);
        assert!(red[0] >= 240.0 && red[1] <= 15.0 && red[2] <= 15.0, "{src} red -> {red:?}");
    }
}

#[test]
fn auto_rotates_and_strips_exif() {
    let dir = TempDir::new().unwrap();
    let src = rotated_jpeg(&dir);
    for ext in ["avif", "jpg"] {
        let out = tmp_path(&dir, &format!("upright.{ext}"));
        convert(&[&src, &out]);
        let image = open(&out);
        assert_eq!(size(&image), (48, 64), "{ext}");
        assert!(!has_exif(&image), "{ext} kept EXIF");
    }
}

#[test]
fn refuses_input_over_max_pixels_with_exit_3() {
    let dir = TempDir::new().unwrap();
    let out = tmp_path(&dir, "out.avif");
    let refused = rmagic(&["convert", &fixture("base.png"), &out, "--max-pixels", "3071"]);
    assert_eq!(refused.status.code(), Some(3));
    assert!(!Path::new(&out).exists());

    convert(&[&fixture("base.png"), &out, "--max-pixels", "3072"]);
    assert_eq!(size(&open(&out)), (64, 48));
}

#[test]
fn fails_on_input_that_is_not_an_image() {
    let dir = TempDir::new().unwrap();
    let (broken, out) = (fixture("broken.jpg"), tmp_path(&dir, "out.avif"));
    for cmd in [&["info", broken.as_str()][..], &["convert", broken.as_str(), out.as_str()][..]] {
        let res = rmagic(cmd);
        assert_eq!(res.status.code(), Some(1), "{cmd:?}");
        assert!(String::from_utf8_lossy(&res.stderr).starts_with("rmagic: "), "{cmd:?}");
    }
    assert!(!Path::new(&out).exists());
}

#[test]
fn doctor_checks_every_format() {
    let res = rmagic(&["doctor"]);
    let report = String::from_utf8_lossy(&res.stdout);
    for name in ["jpeg", "png", "webp", "gif", "tiff", "avif"] {
        assert!(report.contains(&format!("ok       {name}\n")), "{name}:\n{report}");
    }
    if cfg!(windows) {
        assert!(report.contains("missing  heic"), "{report}");
        assert_eq!(res.status.code(), Some(1));
    } else {
        assert!(report.contains("ok       heic"), "{report}");
        assert!(res.status.success(), "{report}");
    }
}

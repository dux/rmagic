use std::path::Path;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use rs_vips::enums::{ForeignHeifCompression, ForeignKeep, Interpretation, Size};
use rs_vips::voption::{Setter, VOption};
use rs_vips::{Vips, VipsImage};

/// Exit code for an input over --max-pixels, so callers can tell it from a broken image.
const EXIT_TOO_LARGE: u8 = 3;

/// libvips' largest coordinate: an unbounded side of the resize box.
const MAX_COORD: i32 = 10_000_000;

/// JPEG has no alpha: transparent pixels flatten onto white, not black.
const WHITE: [f64; 1] = [255.0];

/// A tiny HEIC for the doctor: libvips has no HEVC encoder to make one at runtime.
const HEIC_SAMPLE: &[u8] = include_bytes!("../tests/fixtures/base.heic");

/// Resize and convert images, on libvips.
#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Print WIDTHxHEIGHT as displayed (EXIF orientation applied), read from the header only
    Info { input: String },
    /// Write INPUT as OUTPUT, in the format of OUTPUT's extension (avif, jpg, png, webp).
    /// Auto-rotates by EXIF orientation and strips metadata except the ICC profile.
    Convert {
        input: String,
        output: String,
        /// Shrink to fit W, WxH or xH (aspect ratio kept, never enlarges)
        #[arg(short, long, value_parser = parse_fit)]
        resize: Option<Fit>,
        /// Quality for avif, jpg and webp
        #[arg(short, long, default_value_t = 85, value_parser = clap::value_parser!(i32).range(1..=100))]
        quality: i32,
        /// Refuse an input with more pixels than this, before decoding it (exit 3)
        #[arg(long)]
        max_pixels: Option<u64>,
    },
    /// Check that this libvips reads and writes every format rmagic handles (exit 1 if not)
    Doctor,
}

#[derive(Clone, Copy)]
struct Fit {
    width: i32,
    height: i32,
}

fn parse_fit(s: &str) -> Result<Fit, String> {
    let side = |v: &str| -> Result<i32, String> {
        if v.is_empty() {
            return Ok(MAX_COORD);
        }
        match v.parse::<i32>() {
            Ok(n) if n > 0 => Ok(n),
            _ => Err(format!("bad size {v:?}, expected W, WxH or xH")),
        }
    };
    let (w, h) = s.split_once('x').unwrap_or((s, ""));
    let (width, height) = (side(w)?, side(h)?);
    if width == MAX_COORD && height == MAX_COORD {
        return Err("empty size, expected W, WxH or xH".into());
    }
    Ok(Fit { width, height })
}

struct Failure {
    code: u8,
    message: String,
}

impl From<rs_vips::error::Error> for Failure {
    fn from(err: rs_vips::error::Error) -> Self {
        // the libvips error buffer ends in newlines
        Failure { code: 1, message: err.to_string().trim_end().to_string() }
    }
}

fn fail(message: String) -> Failure {
    Failure { code: 1, message }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    if let Err(err) = Vips::init("rmagic") {
        eprintln!("rmagic: {err}");
        return ExitCode::FAILURE;
    }
    // no ImageMagick or other untrusted loaders behind libvips: uploads are hostile input
    unsafe { rs_vips::bindings::vips_block_untrusted_set(1) };

    let result = match cli.command {
        Command::Info { input } => info(&input),
        Command::Convert { input, output, resize, quality, max_pixels } => {
            convert(&input, &output, resize, quality, max_pixels)
        }
        Command::Doctor => doctor(),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("rmagic: {}", err.message);
            ExitCode::from(err.code)
        }
    }
}

fn doctor() -> Result<(), Failure> {
    println!("rmagic {}, libvips {}", env!("CARGO_PKG_VERSION"), Vips::version_string()?);
    // black is "multiband", which some libvips heifsave versions (8.16) refuse: tag it sRGB like a photo
    let sample = VipsImage::black_with_opts(16, 16, VOption::new().set("bands", 3))?
        .copy_with_opts(VOption::new().set("interpretation", Interpretation::Srgb as i32))?;
    let checks = [
        ("jpeg", sample.jpegsave_buffer_with_opts(VOption::new())),
        ("png", sample.pngsave_buffer()),
        ("webp", sample.webpsave_buffer()),
        ("gif", sample.gifsave_buffer()),
        ("tiff", sample.tiffsave_buffer()),
        ("avif", sample.heifsave_buffer_with_opts(VOption::new().set("compression", ForeignHeifCompression::Av1 as i32))),
        ("heic (read only)", Ok(HEIC_SAMPLE.to_vec())),
    ];
    let mut missing = 0;
    for (name, encoded) in checks {
        // avg reads every pixel: a header that parses is not proof the decoder is there
        match encoded.and_then(|bytes| VipsImage::new_from_buffer(&bytes, "")?.avg()) {
            Ok(_) => println!("ok       {name}"),
            Err(err) => {
                missing += 1;
                println!("missing  {name}: {}", err.to_string().trim_end().replace('\n', "; "));
            }
        }
    }
    if missing > 0 {
        return Err(fail(format!("{missing} format(s) missing, install libvips with libheif (aom, dav1d, libde265)")));
    }
    Ok(())
}

fn info(input: &str) -> Result<(), Failure> {
    let image = VipsImage::new_from_file(input)?;
    let (w, h) = (image.get_width(), image.get_height());
    // orientations 5-8 turn the image a quarter, swapping its sides
    if (5..=8).contains(&image.get_orientation()) {
        println!("{h}x{w}");
    } else {
        println!("{w}x{h}");
    }
    Ok(())
}

fn convert(input: &str, output: &str, resize: Option<Fit>, quality: i32, max_pixels: Option<u64>) -> Result<(), Failure> {
    if let Some(max) = max_pixels {
        // opening reads the header only: a decompression bomb is refused before it decodes
        let header = VipsImage::new_from_file(input)?;
        let pixels = header.get_width() as u64 * header.get_height() as u64;
        if pixels > max {
            return Err(Failure {
                code: EXIT_TOO_LARGE,
                message: format!("{input}: {pixels} pixels, more than --max-pixels {max}"),
            });
        }
    }
    let target = resize.unwrap_or(Fit { width: MAX_COORD, height: MAX_COORD });
    // thumbnail shrinks while decoding where the format allows it, and auto-rotates
    let image = VipsImage::thumbnail_with_opts(
        input,
        target.width,
        VOption::new().set("height", target.height).set("size", Size::Down as i32),
    )?;
    save(image, output, quality)
}

fn save(image: VipsImage, output: &str, quality: i32) -> Result<(), Failure> {
    let ext = Path::new(output).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let keep = ForeignKeep::Icc as i32;
    match ext.as_str() {
        "avif" => to_8bit(image)?.heifsave_with_opts(
            output,
            VOption::new()
                .set("Q", quality)
                .set("compression", ForeignHeifCompression::Av1 as i32)
                .set("keep", keep),
        )?,
        "jpg" | "jpeg" => to_8bit(image)?.jpegsave_with_opts(
            output,
            VOption::new().set("Q", quality).set("background", &WHITE).set("keep", keep),
        )?,
        "webp" => to_8bit(image)?.webpsave_with_opts(output, VOption::new().set("Q", quality).set("keep", keep))?,
        "png" => image.pngsave_with_opts(output, VOption::new().set("keep", keep))?,
        _ => return Err(fail(format!("{output}: unknown output format, use .avif, .jpg, .png or .webp"))),
    }
    Ok(())
}

/// Web lossy formats are 8-bit: 16-bit input comes down first, so JPEG's white background and
/// AVIF's bit depth work on 8-bit values.
fn to_8bit(image: VipsImage) -> Result<VipsImage, Failure> {
    Ok(match image.get_interpretation()? {
        Interpretation::Rgb16 => image.colourspace(Interpretation::Srgb)?,
        Interpretation::Grey16 => image.colourspace(Interpretation::BW)?,
        _ => image,
    })
}

# rmagic

Fast image resize and convert CLI on [libvips](https://www.libvips.org/).
A small, safe alternative to ImageMagick for the everyday job: take any photo, turn it upright, shrink it and write AVIF, JPEG, PNG or WebP.

## Install

macOS and Linux:

```sh
curl -fsSL https://github.com/dux/rmagic/releases/latest/download/install.sh | sh
```

Windows (PowerShell):

```powershell
irm https://github.com/dux/rmagic/releases/latest/download/install.ps1 | iex
```

The installer picks the binary for your OS and CPU, checks its SHA-256 and runs `rmagic doctor`.
Run the same command again to upgrade.

* macOS and Linux: installs libvips if missing (`brew install vips`, or the `libvips42t64` and libheif plugin packages with apt), then puts `rmagic` in `~/.local/bin`.
* Windows: unpacks `rmagic.exe` with the libvips DLLs into `%LOCALAPPDATA%\rmagic` and adds it to your PATH.
* `RMAGIC_INSTALL_DIR` changes the install directory, `RMAGIC_NO_DEPS=1` skips installing libvips.

| Platform | Binary | Needs |
|---|---|---|
| macOS arm64 | `aarch64-apple-darwin` | Homebrew `vips` |
| Linux x86_64 | `x86_64-unknown-linux-gnu` | glibc 2.39+, libvips 8.15+ (Debian 13, Ubuntu 24.04 or newer) |
| Linux arm64 | `aarch64-unknown-linux-gnu` | same as Linux x86_64 |
| Windows x64 | `x86_64-pc-windows-msvc` | nothing, libvips is bundled (no HEIC: its Windows build has no HEVC decoder) |

## Usage

```sh
rmagic info photo.heic                        # 3024x4032, read from the header only
rmagic convert photo.heic photo.avif          # convert, format from the output extension
rmagic convert photo.jpg thumb.avif -r 300    # shrink to 300px wide
rmagic convert photo.jpg card.jpg -r 600x400 -q 80
rmagic convert upload.png out.avif -r 1600x1600 --max-pixels 64000000
rmagic doctor                                 # which formats this libvips handles
```

* `-r W`, `-r WxH`, `-r xH` fits the image inside the box, keeping its aspect ratio.
  It never enlarges.
* `-q` sets the quality for AVIF, JPEG and WebP (1-100, default 85).
* `--max-pixels N` refuses a larger image from its header, before decoding it (a decompression bomb).

What `convert` always does:

* turns the image upright by its EXIF orientation;
* strips metadata (EXIF, GPS, XMP) but keeps the ICC color profile;
* brings 16-bit images to 8-bit for AVIF, JPEG and WebP;
* flattens transparency onto white for JPEG;
* takes the first frame of an animated GIF.

Formats read: JPEG, PNG, GIF, WebP, TIFF, HEIC, AVIF and whatever else your libvips trusts.
Formats written: AVIF, JPEG, PNG, WebP.
Loaders libvips marks as untrusted (ImageMagick, PDF and other rarely used ones) are disabled, so hostile uploads only reach the mainstream decoders.

Exit codes:

| Code | Meaning |
|---|---|
| 0 | ok |
| 1 | error (unreadable image, unknown output format, missing codec) |
| 2 | bad arguments |
| 3 | input over `--max-pixels` |

## Build from source

Needs Rust and libvips 8.15+ with its headers (`brew install vips`, or `apt install libvips-dev` plus the `libheif-plugin-*` packages).
On macOS, if pkg-config reports `Package 'libarchive' ... not found`, run `export PKG_CONFIG_PATH=$(brew --prefix libarchive)/lib/pkgconfig` first.

```sh
cargo build --release
cargo test
```

On Windows, unpack `vips-dev-x64-all-*.zip` from [libvips/build-win64-mxe](https://github.com/libvips/build-win64-mxe/releases) and point `VIPS_DIR` at it.

`tests/fixtures/generate.sh` regenerates the test images (needs ImageMagick).

## Releases

Bump `version` in `Cargo.toml`, commit, then tag and push:

```sh
git tag v0.2.0 && git push origin main v0.2.0
```

GitHub Actions builds and tests every platform, publishes the release and deletes the previous ones, so only the latest release exists.

## License

MIT.
The Windows zip bundles the libvips DLLs, which are LGPL-2.1 (see `LICENSE-libvips.txt` in the zip).

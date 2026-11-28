#!/usr/bin/env bash
# Regenerates the committed test fixtures (needs ImageMagick with HEIC/AVIF encoders).
set -euo pipefail
cd "$(dirname "$0")"

magick -size 64x48 gradient:red-blue -depth 8 base.png
for ext in jpg gif webp tiff heic avif; do
  magick base.png "base.$ext"
done
# left half opaque red, right half transparent
magick -size 64x48 xc:none -fill red -draw 'rectangle 0,0 31,47' alpha.png
magick alpha.png PNG64:alpha16.png
printf 'not an image' > broken.jpg

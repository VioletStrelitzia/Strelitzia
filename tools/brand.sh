#!/bin/sh
# Compile the desktop icon and wordmark from the two source drawings.
set -eu
cd "$(dirname "$0")/../assets"
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
export INKSCAPE_PROFILE_DIR="$tmp" XDG_CACHE_HOME="$tmp"
# Keep the complete SVG drawing, including paint definitions for the F+ folds.
symbol_body() {
    sed -e '1d' -e '/^  <title>/d' -e '$d' "$1"
}
for size in normal small; do
    case "$size" in
        normal) symbol=brand/strelitzia.svg; placement='translate(38 29) scale(2)';;
        small) symbol=brand/strelitzia-small.svg; placement='translate(18 14) scale(9.16667)';;
    esac
    {
        echo '<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 256 256">'
        echo '  <title>Strelitzia · K1-A 引颈</title>'
        echo '  <rect x="4" y="4" width="248" height="248" rx="57" fill="#141516" stroke="#303134" stroke-width="2.5"/>'
        echo "  <g transform=\"$placement\">"
        symbol_body "$symbol"
        echo '  </g></svg>'
    } > "$tmp/$size.svg"
done
{
    echo '<svg xmlns="http://www.w3.org/2000/svg" width="340" height="96" viewBox="0 0 340 96">'
    echo '  <title>Strelitzia · 鹤望兰</title>'
    echo '  <g transform="translate(7 4) scale(.89)">'
    symbol_body brand/strelitzia.svg
    echo '  </g>'
    echo '  <text x="106" y="65" fill="currentColor" font-family="Anthropic Serif Web,Liberation Serif,DejaVu Serif,Cambria,Times New Roman,serif" font-size="54" letter-spacing="0.2">Strelitzia</text></svg>'
} > "$tmp/wordmark.svg"
node ../tools/brand-preview.mjs "$tmp"
inkscape "$tmp/f-plus.svg" -o "$tmp/f-plus.png"
inkscape brand/controls.svg -b '#FAF9F5' -o "$tmp/controls.png"
set --
for n in 16 20 24 32 40 48 64 128 256; do
    if [ "$n" -lt 32 ]; then svg=small; else svg=normal; fi
    inkscape "$tmp/$svg.svg" -w "$n" -o "$tmp/$n.png"
    set -- "$@" "$tmp/$n.png"
done
# Retain BMP masks for classic small icons, and store the large sizes
# as their native PNGs to keep the PE resources compact.
magick "$@" -strip "$tmp/dib.ico"
node --input-type=module - "$tmp" <<'JS'
import {readFileSync,writeFileSync} from 'node:fs'
const dir=process.argv[2]
const ico=readFileSync(dir+'/dib.ico')
const count=ico.readUInt16LE(4)
let offset=6+16*count
const header=Buffer.from(ico.subarray(0,offset))
const frames=[header]
for(let i=0;i<count;i++){
  const entry=6+16*i
  const width=header[entry] || 256
  const at=ico.readUInt32LE(entry+12)
  const len=ico.readUInt32LE(entry+8)
  const bytes=width>=64 ? readFileSync(dir+'/'+width+'.png') : ico.subarray(at,at+len)
  header.writeUInt32LE(bytes.length,entry+8)
  header.writeUInt32LE(offset,entry+12)
  frames.push(bytes)
  offset+=bytes.length
}
writeFileSync(dir+'/violet.ico',Buffer.concat(frames))
JS
publish_artwork() {
    cmp -s "$tmp/$1" "$2" || cp "$tmp/$1" "$2"
}
publish_artwork normal.svg violet.svg
publish_artwork 256.png brand/strelitzia.png
publish_artwork violet.ico violet.ico
publish_artwork wordmark.svg brand/strelitzia-wordmark.svg
publish_artwork f-plus.svg ../docs/brand/f-plus.svg
publish_artwork f-plus.png ../docs/brand/f-plus.png
publish_artwork controls.png ../docs/brand/controls.png
for mark in papercut papercut-white symbolic b3-papercut b3-papercut-white; do
    publish_artwork "$mark.svg" "brand/strelitzia-$mark.svg"
done
for scene in cover dual-marks anatomy paper-crane; do
    case "$scene" in
        cover) width=2160 ;;
        *) width=1120 ;;
    esac
    inkscape "$tmp/$scene.svg" -w "$width" -o "$tmp/$scene.png"
    publish_artwork "$scene.svg" "../docs/brand/$scene.svg"
    publish_artwork "$scene.png" "../docs/brand/$scene.png"
done

#!/bin/sh
# Compile the desktop icon and wordmark from the two source drawings.
set -eu
cd "$(dirname "$0")/../assets"
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
export INKSCAPE_PROFILE_DIR="$tmp" XDG_CACHE_HOME="$tmp"
for size in normal small; do
    case "$size" in
        normal) symbol=brand/strelitzia.svg; scale=2.25;;
        small) symbol=brand/strelitzia-small.svg; scale=9;;
    esac
    {
        echo '<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 256 256">'
        echo '  <title>Strelitzia</title>'
        echo '  <rect x="4" y="4" width="248" height="248" rx="56" fill="#262624" stroke="#484842" stroke-width="3"/>'
        echo "  <g transform=\"translate(20 20) scale($scale)\">"
        grep '<path ' "$symbol"
        echo '  </g></svg>'
    } > "$tmp/$size.svg"
done
{
    echo '<svg xmlns="http://www.w3.org/2000/svg" width="340" height="96" viewBox="0 0 340 96">'
    echo '  <title>Strelitzia · 鹤望兰</title>'
    grep '<path ' brand/strelitzia.svg
    echo '  <text x="106" y="65" fill="currentColor" font-family="Georgia,serif" font-size="54" letter-spacing="0.2">Strelitzia</text></svg>'
} > brand/strelitzia-wordmark.svg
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
cp "$tmp/normal.svg" violet.svg
cp "$tmp/256.png" brand/strelitzia.png
cp "$tmp/violet.ico" violet.ico

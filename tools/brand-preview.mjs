// Called by brand.sh from assets/. Keep editable examples tied to the shipping marks.
import { readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

const read = path => readFileSync(path, 'utf8')
function drawing(path) {
  const svg = read(path)
  const body = svg.match(/<\/title>\s*\n([\s\S]*?)\n?\s*<\/svg>\s*$/)
  if (!body) throw Error(`Cannot find the drawing in ${path}`)
  return body[1]
}
const dir = process.argv[2]
const standard = drawing('brand/strelitzia.svg')
const small = drawing('brand/strelitzia-small.svg')
const wordmark = drawing(join(dir, 'wordmark.svg'))
const desktop = drawing(join(dir, 'normal.svg'))
const compact = drawing(join(dir, 'small.svg'))
function reference(source, body, id) {
  if (!source.includes(body)) throw Error(`Missing ${id} artwork`)
  return source.replace(body, `<use xlink:href="#${id}"/>`)
}

const sizes = [16, 20, 24, 32, 40, 48, 64]
let left = 34
const icons = sizes.map(px => {
  const icon = px < 32 ? 'compact' : 'desktop'
  const transform = `translate(${left} ${324 - px / 2}) scale(${px / 256})`
  left += px + 12
  return `  <use xlink:href="#${icon}" transform="${transform}"/>`
})
const sheet = `<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="864" height="384" viewBox="0 0 864 384">
  <title>Strelitzia · F+ 高角延伸 · 桌面、深色与浅色字标</title>
  <defs>
    <g id="standard">
${standard}
    </g>
    <g id="small">
${small}
    </g>
    <g id="desktop">
${reference(desktop, standard, 'standard')}
    </g>
    <g id="compact">
${reference(compact, small, 'small')}
    </g>
    <g id="wordmark">
${reference(wordmark, standard, 'standard')}
    </g>
  </defs>
  <path fill="#30302E" d="M0 0H384V384H0Z"/>
  <path fill="#20201E" d="M384 0H864V192H384Z"/>
  <path fill="#FAF9F5" d="M384 192H864V384H384Z"/>
  <use xlink:href="#desktop" x="64" y="24"/>
${icons.join('\n')}
  <use xlink:href="#wordmark" x="454" y="48" color="#ECEAE3"/>
  <use xlink:href="#wordmark" x="454" y="240" color="#2C2B27"/>
</svg>
`
writeFileSync(join(dir, 'f-plus.svg'), sheet)

// Keep the four layout drawings standalone, with just the symbols each one uses.
const controls = new Map()
const atlas = read('brand/controls.svg')
for (const [, name, paths] of atlas.matchAll(/<g id="(\w+)" transform="[^"]+">([\s\S]*?)<\/g>/g)) {
  controls.set(name, paths.replaceAll('#2C2B27', 'currentColor'))
}
for (const scene of ['writing', 'table', 'remote', 'source']) {
  const path = `../docs/brand/${scene}.svg`
  const svg = read(path)
  const group = /(<g id="app-mark" [^>]+>)[\s\S]*?<\/g>/
  const defs = /<defs id="controls">[\s\S]*?<\/defs>/
  if (!group.test(svg) || !defs.test(svg)) throw Error(`Missing artwork in ${path}`)
  const used = new Set([...svg.matchAll(/xlink:href="#icon-(\w+)"/g)].map(m => m[1]))
  const symbols = [...used].map(name => {
    if (!controls.has(name)) throw Error(`Unknown icon ${name}`)
    return `<g id="icon-${name}" fill="none" stroke="currentColor" stroke-width="1.8" stroke-miterlimit="3">${controls.get(name)}</g>`
  })
  const updated = svg.replace(group, (_, open) => `${open}\n${small}\n</g>`)
    .replace(defs, () => `<defs id="controls">\n${symbols.join('\n')}\n</defs>`)
  if (svg !== updated) writeFileSync(path, updated)
}

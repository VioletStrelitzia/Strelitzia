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
  <title>Strelitzia · K1-A 引颈 · 桌面、深色与浅色字标</title>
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

// Keep four filled planes from the K1-A review. A single nonzero path
// joins overlapping folds without hairlines at print resolution.
const planes = standard.match(/<path [^>]+\/>/g)
if (planes.length !== 7) throw Error('Check the K1-A plane order')
const contours = [0, 1, 3, 4].map(i => planes[i].match(/ d="([^"]+)"/)[1]).join('')
const view = read('brand/strelitzia.svg').split('\n')[0]
for (const [name, fill] of Object.entries({
  'papercut': '#242422', 'papercut-white': '#FFFFFF', 'symbolic': 'currentColor',
})) {
  writeFileSync(join(dir, name + '.svg'), `${view}
  <title>Strelitzia · K1-A · 剪纸飞鹤</title>
  <path fill="${fill}" fill-rule="nonzero" d="${contours}"/>
</svg>
`)
}

const dark = drawing('brand/strelitzia-b3-dark.svg')
const light = drawing('brand/strelitzia-b3-light.svg')
const compactOutline = [...dark.matchAll(/ d="([^"]+)"/g)].map(m => m[1])
if (compactOutline.length !== 2) throw Error('Check the two B3+ strokes')
const compactView = read('brand/strelitzia-b3-dark.svg').split('\n')[0]
for (const [name, fill] of [['papercut', '#242422'], ['papercut-white', '#FFFFFF']]) {
  writeFileSync(join(dir, 'b3-' + name + '.svg'), `${compactView}
  <title>Strelitzia · B3+ · 轻羽剪影</title>
  <path fill="${fill}" fill-rule="nonzero" d="${compactOutline.join('')}"/>
</svg>
`)
}

function updateScene(name, parts) {
  let src = read('../docs/brand/' + name + '.svg')
  if (name === 'anatomy') {
    const gradients = standard.match(/<defs>([\s\S]*?)<\/defs>/)[1].replace('id="fold"', 'id="fold-color"')
    src = src.replace(/<defs>[\s\S]*?<g id="fold">/, '<defs>' + gradients + '  <g id="fold">')
  }
  for (const [id, paths] of Object.entries(parts)) {
    const part = new RegExp('(<g id="' + id + '"[^>]*>)[\\s\\S]*?</g>')
    if (!part.test(src)) throw Error('Missing ' + id + ' in ' + name)
    src = src.replace(part, (_, open) => open + '\n' + paths + '\n  </g>')
  }
  writeFileSync(join(dir, name + '.svg'), src)
}
updateScene('cover', {'cover-bird': standard})
updateScene('dual-marks', {bird: standard, 'compact-dark': dark, 'compact-light': light})
const [petal, slash] = dark.trim().split('\n')
updateScene('anatomy', {
  fold: planes[0].replace('#fold)', '#fold-color)'),
  body: planes.slice(1, 3).join('\n'),
  wings: planes.slice(3).join('\n'),
  petal, slash,
})

// Same outline on all three grounds, including the detached upper feather.
const crane = `<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="1120" height="366" viewBox="0 0 1120 366">
  <title>K1-A · 鹤望兰与剪纸飞鹤 / Flower and paper crane</title>
  <defs>
    <g id="flower">
${standard}
    </g>
    <path id="crane" d="${contours}"/>
  </defs>
  <rect width="1120" height="366" fill="#FAF8F1"/>
  <path fill="#20201E" d="M746 0H1120V366H746Z"/>
  <path stroke="#D9D7CC" d="M373 40V326"/>
  <use xlink:href="#flower" transform="translate(75 44) scale(2.45)"/>
  <use xlink:href="#crane" fill="#242422" transform="translate(449 44) scale(2.45)"/>
  <use xlink:href="#crane" fill="#FFFFFF" transform="translate(823 44) scale(2.45)"/>
  <g text-anchor="middle" font-family="DejaVu Sans, sans-serif" font-size="15" letter-spacing="2.5" fill="#615E55">
    <text x="186" y="315">K1-A  ·  COLOR</text>
    <text x="560" y="315">PAPER CUT</text>
    <text x="934" y="315" fill="#DFDED8">REVERSE</text>
  </g>
</svg>
`
writeFileSync(join(dir, 'paper-crane.svg'), crane)

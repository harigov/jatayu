// The invented page beside Jatayu's side panel: a neighbourhood pool in Lisbon,
// its painting on the left and the two lesson times on the right.

/** Wide enough to be seen whole, narrow enough to leave the words the room. */
export const ART_W = 208

const W = ART_W
const H = 430
// Same picture every time.
let seed = 7
const rnd = (a = 0, b = 1) => a + (b - a) * ((seed = (seed * 16807) % 2147483647) / 2147483647)
const n = (v) => v.toFixed(1)

/** The water begins here; everything in it runs to one point above the wall. */
const FAR = 128
const EYE = { x: 118, y: 40 }
/** Where a line from the eye through x at the foot of the picture is, at height y. */
const at = (x, y) => EYE.x + ((x - EYE.x) * (y - EYE.y)) / (H - EYE.y)

const arch = (x, y, w, h) => `M${x} ${y + h}V${y + w / 2}a${w / 2} ${w / 2} 0 0 1 ${w} 0V${y + h}Z`

const windows = [14, 80, 146].map((x) => `
  <path d="${arch(x - 4, 16, 56, 80)}" fill="#e2b685"/>
  <path d="${arch(x, 20, 48, 76)}" fill="url(#sky)"/>
  <path d="M${x} 70c10-9 16-3 22-10s18-6 26 2v34H${x}Z" fill="#8fae6e" opacity=".85"/>
  <path d="M${x} 82c12-10 24 0 30-6s12-4 18 0v20H${x}Z" fill="#5f8a5c"/>
  <path d="M${x + 24} 20V96M${x} 56H${x + 48}" stroke="#fff6e4" stroke-width="2.6"/>`).join('')

/** A lane line painted on the bottom, broken up by the water over it. */
const line = (x) => {
  const side = (off) => Array.from({ length: 30 }, (_, i) => {
    const y = FAR + 26 + (i * (H - FAR - 52)) / 29
    const k = (y - EYE.y) / (H - EYE.y)
    return `${n(at(x + off, y) + Math.sin(y / 9 + x) * 3.2 * k)} ${n(y)}`
  })
  return `<path d="M${side(-7).join('L')}L${side(7).reverse().join('L')}Z" fill="#0f5f78" opacity=".5"/>`
}

/** A lane rope: its cable and its floats, smaller the further off they are. */
const rope = (x) => {
  const out = [`<path d="M${n(at(x, FAR + 3))} ${FAR + 3}L${n(at(x, H))} ${H}" stroke="#f4ead2" stroke-width="1.2" opacity=".8"/>`]
  for (let y = FAR + 6, i = 0; y < H + 10; i++) {
    const k = (y - EYE.y) / (H - EYE.y)
    const [cx, r] = [at(x, y), 7.4 * k]
    const colour = y < FAR + 36 || y > H - 40 ? '#e4573d' : i % 6 < 3 ? '#f6efdc' : '#2f7fb4'
    out.push(`<ellipse cx="${n(cx + 1.6 * k)}" cy="${n(y + 3.4 * k)}" rx="${n(r)}" ry="${n(r * 0.7)}" fill="#0b4c63" opacity=".35"/>
      <ellipse cx="${n(cx)}" cy="${n(y)}" rx="${n(r)}" ry="${n(r * 0.78)}" fill="${colour}"/>
      <ellipse cx="${n(cx - r * 0.3)}" cy="${n(y - r * 0.3)}" rx="${n(r * 0.42)}" ry="${n(r * 0.22)}" fill="#fff" opacity=".6"/>`)
    y += 13.4 * k
  }
  return out.join('')
}

/** The net of light on the water: short curved strokes, wider apart near by. */
const net = () => {
  const out = []
  for (let y = FAR + 8; y < H; y += 5 + (y - FAR) * 0.04) {
    const k = (y - EYE.y) / (H - EYE.y)
    for (let x = rnd(-30, 0); x < W; x += rnd(24, 40) * k + 4) {
      const [w, h] = [rnd(14, 30) * k + 3, rnd(2.4, 5.6) * k]
      out.push(`<path d="M${n(x)} ${n(y + rnd(-3, 3))}q${n(w / 2)} ${n(rnd() < 0.5 ? -h : h)} ${n(w)} ${n(rnd(-2, 2))}" stroke="#d9fbf0" stroke-width="${n(rnd(0.6, 1.9) * k + 0.3)}" opacity="${n(rnd(0.14, 0.5))}"/>`)
    }
  }
  return out.join('')
}

/** Where the windows lie on the water: broken bars of warm light. */
const shine = [34, 100, 168].map((x) => Array.from({ length: 16 }, (_, i) => {
  const y = FAR + 6 + i * (4.2 + i * 0.5)
  const w = rnd(16, 40) * (1 - i / 26)
  return `<rect x="${n(x - w / 2 + rnd(-8, 8) - i * 1.2)}" y="${n(y)}" width="${n(w)}" height="${n(rnd(1.4, 3.4))}" rx="1.6" fill="#fff3cf" opacity="${n(0.66 * (1 - i / 17))}"/>`
}).join('')).join('')

const brush = () => Array.from({ length: 240 }, () => {
  const y = rnd(FAR, H)
  return `<ellipse cx="${n(rnd(0, W))}" cy="${n(y)}" rx="${n(rnd(5, 18))}" ry="${n(rnd(0.8, 2.6))}" fill="${rnd() < 0.5 ? '#eafff6' : '#0a5570'}" opacity="${n(rnd(0.05, 0.13))}"/>`
}).join('')

export const PAINTING = `<svg viewBox="0 0 ${W} ${H}" preserveAspectRatio="xMidYMid slice" style="display:block;width:100%;height:100%">
<defs>
  <linearGradient id="wall" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#f6d9ab"/><stop offset="1" stop-color="#fbeacb"/></linearGradient>
  <linearGradient id="sky" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#bfe3ee"/><stop offset="1" stop-color="#fdf3d8"/></linearGradient>
  <linearGradient id="water" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#8fd6cc"/><stop offset=".35" stop-color="#3fb3bd"/><stop offset="1" stop-color="#137f9d"/></linearGradient>
  <filter id="wet" x="-5%" y="-5%" width="110%" height="110%"><feTurbulence type="fractalNoise" baseFrequency=".035 .09" numOctaves="2" seed="4"/><feDisplacementMap in="SourceGraphic" scale="6" xChannelSelector="R" yChannelSelector="G"/></filter>
  <filter id="grain"><feTurbulence type="fractalNoise" baseFrequency=".55" numOctaves="3" seed="9"/><feColorMatrix values="0 0 0 0 .5  0 0 0 0 .36  0 0 0 0 .2  0 0 0 .6 -.18"/></filter>
</defs>
<rect width="${W}" height="${FAR}" fill="url(#wall)"/>
${windows}
<rect y="96" width="${W}" height="14" fill="#2f8f97"/>
${Array.from({ length: 22 }, (_, i) => `<rect x="${i * 10}" y="96" width="9" height="6.4" fill="${i % 2 ? '#eaf6ee' : '#f2b453'}"/>`).join('')}
<rect y="110" width="${W}" height="${FAR - 110}" fill="#ecd3a9"/>
<rect y="${FAR - 4}" width="${W}" height="4" fill="#fff4dc"/>
<rect y="${FAR}" width="${W}" height="${H - FAR}" fill="url(#water)"/>
<g filter="url(#wet)">
  ${[-52, 72, 196, 320].map(line).join('')}
  <g>${brush()}</g>
  <g fill="none" stroke-linecap="round">${net()}</g>
  ${shine}
</g>
<rect y="${FAR}" width="${W}" height="7" fill="#0d6178" opacity=".28"/>
${[10, 134, 258].map(rope).join('')}
<!-- a child in the middle lane, kicking along behind a yellow float -->
<g transform="translate(98 262)">
  <g fill="#f2fffb"><circle cx="-8" cy="52" r="4" opacity=".85"/><circle cx="9" cy="56" r="4.6" opacity=".8"/><circle cx="1" cy="63" r="3" opacity=".7"/><circle cx="-13" cy="61" r="2" opacity=".7"/><circle cx="15" cy="67" r="2" opacity=".6"/><circle cx="-3" cy="73" r="1.6" opacity=".55"/></g>
  <path d="M-6 26L-9 50M6 26L9 52" stroke="#c98d6c" stroke-width="5.4" stroke-linecap="round" opacity=".6"/>
  <path d="M-10 7Q0 1 10 7L7 30Q0 34 -7 30Z" fill="#d9573b" opacity=".78"/>
  <path d="M-9 8C-16 -3 -13 -16 -8 -23M9 8C16 -3 13 -16 8 -23" fill="none" stroke="#d99a72" stroke-width="5.4" stroke-linecap="round"/>
  <path d="M-12 -20V-36q0 -11 12 -11t12 11v16q-12 4 -24 0Z" fill="#f7b93e"/>
  <path d="M-7 -40q7 -5 14 0" stroke="#ffe7a6" stroke-width="2.6" fill="none" stroke-linecap="round"/>
  <circle cy="-22" r="3.2" fill="#d99a72" cx="-8"/><circle cy="-22" r="3.2" fill="#d99a72" cx="8"/>
  <circle r="10.5" fill="#f2b453"/><path d="M-10.5 0a10.5 10.5 0 0 0 21 0" fill="#e89a3c"/>
  <path d="M0 -10.5V10.5" stroke="#fff3d6" stroke-width="2.4"/>
  <g fill="none" stroke="#e8fff8" stroke-linecap="round">
    <path d="M-20 6q-10 14 -14 34M20 6q10 14 14 34" stroke-width="1.8" opacity=".6"/>
    <path d="M-30 4q-14 22 -18 52M30 4q14 22 18 52" stroke-width="1.3" opacity=".36"/>
  </g>
</g>
<!-- sunlight falling across from the windows -->
<g fill="#fff1c4" opacity=".13"><path d="M14 96H62L40 430H-70Z"/><path d="M146 96H194L190 430H104Z"/></g>
<rect width="${W}" height="${H}" filter="url(#grain)" opacity=".5"/>
</svg>`

const card = (day, time, tint) => `<section style="--tint:${tint}"><div><h2>${day}</h2><b>${time}</b></div><button type="button">Choose</button></section>`

export const PAGE = `<!doctype html><html lang="en"><head><meta charset="utf-8"><title>Piscina do Campo</title>
<link rel="stylesheet" href="/src/styles/fonts.css"><style>
* { box-sizing: border-box; margin: 0; padding: 0 } html { scrollbar-width: none }
body { height: 100vh; overflow: hidden; display: flex; background: #fff9ee; color: #173f4a; font: 400 16px/1.4 "Source Sans 3 Variable", "Source Sans 3", sans-serif; -webkit-font-smoothing: antialiased }
figure { width: ${ART_W}px; flex: none; height: 100% }
main { flex: 1; min-width: 0; padding: 20px 22px 0 24px }
header { display: flex; align-items: center; gap: 9px; font-weight: 700; font-size: 15px; color: #0f6c7d }
header svg { width: 28px; height: 28px }
h1 { margin-top: 22px; font: 750 31px/1.08 "Source Sans 3 Variable", sans-serif; letter-spacing: -.022em }
p { margin-top: 10px; font-size: 16px; color: #52686c }
section { margin-top: 14px; display: flex; align-items: center; justify-content: space-between; padding: 12px 14px 12px 18px; border-radius: 14px; background: #fff; border: 1px solid #ecdfc6; box-shadow: 0 6px 18px rgba(120,85,30,.09), inset 4px 0 0 var(--tint) }
p + section { margin-top: 20px }
h2 { font: 650 16px/1.2 "Source Sans 3 Variable", sans-serif; color: #52686c }
section b { display: block; font: 750 28px/1.15 "Source Sans 3 Variable", sans-serif; letter-spacing: -.02em }
button { border: 0; border-radius: 20px; padding: 9px 18px; background: #d9573b; color: #fff; font: 700 15.5px "Source Sans 3 Variable", sans-serif }
</style></head><body>
<figure>${PAINTING}</figure>
<main>
  <header><svg viewBox="0 0 28 28"><circle cx="14" cy="14" r="14" fill="#0f7f93"/><circle cx="14" cy="9" r="3.6" fill="#ffd072"/><path d="M4 16q3.3-3 6.6 0t6.6 0t6.8 0M6 21q2.7-2.6 5.4 0t5.4 0t5.4 0" fill="none" stroke="#fff" stroke-width="1.8" stroke-linecap="round"/></svg>Piscina do Campo</header>
  <h1>Swimming lessons for children</h1>
  <p>Ages 6 to 9. Two places left in each.</p>
  ${card('Wednesday', '5:30 pm', '#f2a93b')}
  ${card('Saturday', '10 am', '#2a9fae')}
</main></body></html>`

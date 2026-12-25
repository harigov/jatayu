// Sam's Files: a small, lived-in folder. The studio's paperwork, the book they
// are making, the one they are reading, receipts, reference pictures and a
// recording from the pier. Every file has its words written here, because a
// lesson is about how Jatayu reads a file and answers from it.
//
// Ids other parts may point at: file-contract, file-license, file-manuscript,
// file-letters, file-walk (also file-ferry, file-cover, file-invoice,
// file-pier, file-lantern, file-passport).
//
// Dates are days before the page's own "now", so a later lesson still works.

// ── Words read out of the documents ─────────────────────────────────────
// A page is a list of blocks: ['h', level, text] or ['p', text].

const CONTRACT = [
  [
    ['h', 1, 'Publishing agreement: The Lantern Keeper'],
    ['p', 'Between Tidewick Press (the publisher) and Sam Weatherby (the illustrator), for a picture book of 24 spreads and a cover.'],
    ['h', 2, 'What the illustrator delivers'],
    ['p', 'The finished cover by December 10, at noon. All 24 finished spreads by January 29.'],
    ['h', 2, 'Payment'],
    ['p', 'An advance of €3,000 in three parts of €1,000: on signing, on delivery of the cover, and on delivery of the last spread.'],
    ['p', 'After the advance is earned, a royalty of 6% of the net price of each copy sold.'],
  ],
  [
    ['h', 2, 'Rights'],
    ['p', 'The publisher may print and sell the book in all languages for ten years. The illustrator keeps the original drawings.'],
    ['p', 'The illustrator may show up to six spreads in a portfolio after the book is published.'],
    ['h', 2, 'Changes'],
    ['p', 'Two rounds of changes to the cover and to each spread are included in the fee.'],
    ['h', 2, 'Signed'],
    ['p', 'Petra Raman, for Tidewick Press, November 6, 2026.'],
    ['p', 'Sam Weatherby, November 7, 2026.'],
  ],
]

const LICENSE = [
  [
    ['h', 1, 'License terms: calendar prints'],
    ['p', 'Between Ledger & Lark (the publisher of the calendar) and Sam Weatherby (the artist).'],
    ['h', 2, 'What is licensed'],
    ['p', 'Twelve harbor and lantern drawings, one for each month of a printed wall calendar.'],
    ['h', 2, 'How long and where'],
    ['p', 'Two years from the date of signing, in Europe only.'],
    ['h', 2, 'Originals and credit'],
    ['p', 'The artist keeps the original drawings. Each month carries the line “Drawing by Sam Weatherby.”'],
    ['h', 2, 'Fee'],
    ['p', '€600, paid within 30 days of signing, and ten copies of the calendar.'],
    ['h', 2, 'Signature'],
    ['p', 'Please sign and return by Friday, December 11. Not yet signed.'],
  ],
]

const MANUSCRIPT = [
  [
    ['h', 1, 'The Lantern Keeper'],
    ['p', 'A picture book. Words and pictures by Sam Weatherby. Draft for Tidewick Press.'],
  ],
  [
    ['h', 2, 'Spreads 1 to 3'],
    ['p', 'At the end of the long pier there is a lantern, and the lantern has a keeper. She is not very tall. She has to stand on a crate.'],
    ['p', 'Every evening, when the gulls go quiet, she climbs up and lights it.'],
    ['p', '“Good night, boats,” she says. “I am here.”'],
  ],
  [
    ['h', 2, 'Spreads 10 to 12'],
    ['p', 'One night the fog came in so thick that she could not see the water, or the town, or her own two boots.'],
    ['p', 'She could not see the boats. But she thought, perhaps they can see me.'],
    ['p', 'So she turned the wick up, held the lantern high, and waited. It was a long wait. She sang to pass it.'],
  ],
  [
    ['h', 2, 'Spreads 22 to 24'],
    ['p', 'In the morning there were boats all along the quay, blue ones and green ones and one with a patched sail.'],
    ['p', 'Nobody had to tell her. She blew out the flame, gave the glass a wipe with her sleeve, and went home to bed.'],
  ],
]

const INVOICE = [
  [
    ['h', 1, 'Invoice 0142'],
    ['p', 'From Sam Weatherby, Graça, Lisbon. To Nadia Osei, Osei Maps.'],
    ['p', 'Date: November 17, 2026. Due: December 1, 2026.'],
    ['h', 2, 'Work'],
    ['p', 'Four illustrated maps, at €220 each.'],
    ['p', 'Total: €880. Not yet paid.'],
  ],
]

const receipt = (shop, date, lines, total) => [
  [['h', 1, shop], ['p', `Receipt, ${date}`], ...lines.map((l) => ['p', l]), ['p', `Total: ${total}. Paid by card.`]],
]

// Seneca, Moral Letters to Lucilius, translated by Richard M. Gummere (1917).
const LETTERS = [
  [
    ['h', 1, 'Letters from a Stoic'],
    ['p', 'Seneca. Translated by Richard M. Gummere, 1917.'],
  ],
  [
    ['h', 1, 'Letter 1. On saving time'],
    ['p', 'Greetings from Seneca to his friend Lucilius.'],
    ['p', 'Continue to act thus, my dear Lucilius—set yourself free for your own sake; gather and save your time, which till lately has been forced from you, or filched away, or has merely slipped from your hands. Make yourself believe the truth of my words,—that certain moments are torn from us, that some are gently removed, and that others glide beyond our reach. The most disgraceful kind of loss, however, is that due to carelessness. Furthermore, if you will pay close heed to the problem, you will find that the largest portion of our life passes while we are doing ill, a goodly share while we are doing nothing, and the whole while we are doing that which is not to the purpose.'],
    ['p', 'What man can you show me who places any value on his time, who reckons the worth of each day, who understands that he is dying daily? For we are mistaken when we look forward to death; the major portion of death has already passed. Whatever years lie behind us are in death’s hands. Therefore, Lucilius, do as you write me that you are doing: hold every hour in your grasp. Lay hold of to-day’s task, and you will not need to depend so much upon to-morrow’s. While we are postponing, life speeds by.'],
    ['p', 'Nothing, Lucilius, is ours, except time. We were entrusted by nature with the ownership of this single thing, so fleeting and slippery that anyone who will can oust us from possession. What fools these mortals be! They allow the cheapest and most useless things, which can easily be replaced, to be charged in the reckoning, after they have acquired them; but they never regard themselves as in debt when they have received some of that precious commodity,—time! And yet time is the one loan which even a grateful recipient cannot repay.'],
    ['p', 'You may desire to know how I, who preach to you so freely, am practising. I confess frankly: my expense account balances, as you would expect from one who is free-handed but careful. I cannot boast that I waste nothing, but I can at least tell you what I am wasting, and the cause and manner of the loss; I can give you the reasons why I am a poor man. My situation, however, is the same as that of many who are reduced to slender means through no fault of their own: every one forgives them, but no one comes to their rescue.'],
    ['p', 'What is the state of things, then? It is this: I do not regard a man as poor, if the little which remains is enough for him. I advise you, however, to keep what is really yours; and you cannot begin too early. For, as our ancestors believed, it is too late to spare when you reach the dregs of the cask. Of that which remains at the bottom, the amount is slight, and the quality is vile. Farewell.'],
  ],
  [
    ['h', 1, 'Letter 2. On discursiveness in reading'],
    ['p', 'Judging by what you write me, and by what I hear, I am forming a good opinion regarding your future. You do not run hither and thither and distract yourself by changing your abode; for such restlessness is the sign of a disordered spirit. The primary indication, to my thinking, of a well-ordered mind is a man’s ability to remain in one place and linger in his own company.'],
  ],
]

/** What was said on the pier: [ms, heading or paragraph]. */
const WALK = [
  [0, 'h', 'On the pier'],
  [3000, 'p', 'Right, I’m walking out to the end of the pier. It’s almost five and the light is going. I want to remember this for the book.'],
  [31000, 'p', 'The water isn’t blue at all. It’s gray with a sort of green underneath, and the lamp at the end puts one long yellow stripe on it that keeps breaking up.'],
  [64000, 'h', 'The lamp'],
  [66000, 'p', 'The glass on the lamp is salty. The glow is soft at the edges, not a hard circle. That’s what I keep getting wrong on the cover. Soft edge, warm yellow, no foil.'],
  [101000, 'p', 'There’s a crate here someone has been using as a seat. She could stand on it. That solves how she reaches.'],
  [128000, 'h', 'Sounds'],
  [130000, 'p', 'Rope knocking on a mast. Two gulls. A man calling a dog. Almost nothing else. Spread eleven should be that quiet.'],
]
const WALK_MS = 168000

// ── Drawings ────────────────────────────────────────────────────────────

const svg = (w, h, body) => `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}">${body}</svg>`
const sky = (w, h, top, bottom, id = 's') => `<defs><linearGradient id="${id}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${top}"/><stop offset="1" stop-color="${bottom}"/></linearGradient></defs><rect width="${w}" height="${h}" fill="url(#${id})"/>`
const ripples = (y0, y1, color, x0 = 0, x1 = 960) =>
  Array.from({ length: 26 }, (_, i) => {
    const y = y0 + ((y1 - y0) * i) / 26
    const x = x0 + ((i * 263) % (x1 - x0 - 120))
    return `<path d="M${x} ${y}q30 -7 60 0t60 0" fill="none" stroke="${color}" stroke-width="3" stroke-linecap="round" opacity=".55"/>`
  }).join('')
const boat = (x, y, s, hull, sail) =>
  `<g transform="translate(${x} ${y}) scale(${s})"><path d="M-70 0H70L46 30H-46Z" fill="${hull}"/><path d="M0 -4V-110" stroke="#4a4038" stroke-width="5"/>${sail ? `<path d="M6 -106L58 -14H6Z" fill="${sail}"/>` : ''}<path d="M-64 8H64" stroke="#f3ead8" stroke-width="4"/></g>`
const lantern = (x, y, s, glow = true) =>
  `<g transform="translate(${x} ${y}) scale(${s})">${glow ? '<circle r="120" fill="#ffd36b" opacity=".16"/><circle r="72" fill="#ffd36b" opacity=".26"/>' : ''}<path d="M-18 -58a18 18 0 0 1 36 0" fill="none" stroke="#3b332b" stroke-width="7"/><path d="M-40 -40L-26 -58H26L40 -40Z" fill="#3b332b"/><rect x="-32" y="-40" width="64" height="78" rx="8" fill="#ffe39a" stroke="#3b332b" stroke-width="7"/><path d="M0 -18c16 18 12 34 0 38c-12-4-16-20 0-38Z" fill="#ef8a2b"/><rect x="-42" y="38" width="84" height="14" rx="5" fill="#3b332b"/></g>`
const houses = (y) =>
  ['#e8c07a', '#d98a6c', '#f1e4cc', '#9fb6b0', '#e3a35f', '#f1e4cc', '#c97762', '#e8c07a']
    .map((c, i) => {
      const x = 20 + i * 118
      const h = 90 + ((i * 47) % 80)
      return `<rect x="${x}" y="${y - h}" width="108" height="${h}" fill="${c}"/><path d="M${x - 6} ${y - h}L${x + 54} ${y - h - 34}L${x + 114} ${y - h}Z" fill="#a8503c"/>` +
        [0, 1].map((n) => `<rect x="${x + 22 + n * 44}" y="${y - h + 22}" width="20" height="28" rx="3" fill="#3f5566"/>`).join('')
    })
    .join('')
const pierDeck = (y) =>
  `<path d="M0 ${y}H620V${y + 34}H0Z" fill="#7c6450"/>` + Array.from({ length: 12 }, (_, i) => `<rect x="${20 + i * 52}" y="${y + 30}" width="12" height="${90 + (i % 3) * 14}" fill="#5c4a3c"/>`).join('')
const girl = (x, y, s) =>
  `<g transform="translate(${x} ${y}) scale(${s})"><path d="M-34 0L0 -96L34 0Z" fill="#c4533f"/><circle cy="-108" r="24" fill="#e9b893"/><path d="M-26 -112a26 26 0 0 1 52 0q-26 -14 -52 0Z" fill="#5a3b2a"/><rect x="-20" y="0" width="13" height="28" fill="#2f3d52"/><rect x="7" y="0" width="13" height="28" fill="#2f3d52"/><path d="M10 -70L48 -104" stroke="#e9b893" stroke-width="10" stroke-linecap="round"/></g>`

const DRAW = {
  harborMorning: svg(960, 720, sky(960, 720, '#a9c6d8', '#f4dcc0') + '<circle cx="740" cy="160" r="54" fill="#fbeecb"/>' + houses(430) + '<rect y="430" width="960" height="290" fill="#5f8c99"/>' + ripples(450, 700, '#d8ece9') + boat(210, 540, 1.2, '#2f5f7a', '#f6efe0') + boat(520, 600, 1.4, '#b8503d') + boat(800, 510, 0.9, '#4f7a55', '#efe3c4')),
  harborDusk: svg(960, 720, sky(960, 720, '#2f3f66', '#e9957a') + '<circle cx="250" cy="330" r="62" fill="#ffd9a0"/><path d="M0 420Q200 340 420 420T960 380V450H0Z" fill="#3b3550"/><rect y="430" width="960" height="290" fill="#36486a"/>' + ripples(450, 700, '#f0b08a') + boat(620, 520, 1.3, '#1f2a40') + boat(830, 590, 1, '#1f2a40') + pierDeck(560) + lantern(590, 505, 0.8)),
  boats: svg(960, 720, '<rect width="960" height="720" fill="#6f9aa3"/>' + ripples(30, 700, '#e3f0ec') + boat(250, 260, 2.1, '#2f5f7a') + boat(640, 380, 2.4, '#d0a043') + boat(330, 560, 2.2, '#b8503d') + '<path d="M250 260C360 200 520 220 640 380" fill="none" stroke="#f1e4cc" stroke-width="4"/>'),
  pier: svg(960, 720, sky(960, 720, '#8fa0ae', '#d9d4c8') + '<rect y="410" width="960" height="310" fill="#6d8482"/>' + ripples(430, 700, '#d8e0da') + pierDeck(440) + '<rect x="596" y="250" width="14" height="194" fill="#3b332b"/>' + lantern(603, 222, 0.9) + '<rect x="492" y="392" width="58" height="48" fill="#a98561" stroke="#6d5440" stroke-width="5"/>'),
  lanternStudy: svg(720, 960, '<rect width="720" height="960" fill="#efe7d6"/>' + lantern(360, 500, 3.4) + '<path d="M80 800H640" stroke="#b9ab90" stroke-width="4"/><text x="80" y="860" font-family="serif" font-style="italic" font-size="34" fill="#6b5d48">soft edge, warm yellow</text>'),
  lanternNight: svg(720, 960, sky(720, 960, '#151d38', '#34466b') + '<rect x="348" y="0" width="14" height="260" fill="#0d1224"/>' + lantern(355, 420, 2.7) + '<rect y="720" width="720" height="240" fill="#1c2a45"/>' + ripples(740, 940, '#e9b75c', 180, 560)),
  shopLantern: svg(960, 720, '<rect width="960" height="720" fill="#e3d3bb"/><rect x="100" y="60" width="760" height="600" fill="#f4ede0"/><path d="M480 60V150" stroke="#3b332b" stroke-width="8"/>' + lantern(480, 350, 2.6) + '<rect x="100" y="600" width="760" height="60" fill="#8a6d50"/>'),
  tilesBlue: svg(960, 960, '<rect width="960" height="960" fill="#f2efe6"/>' + Array.from({ length: 16 }, (_, i) => { const x = (i % 4) * 240, y = Math.floor(i / 4) * 240; return `<g transform="translate(${x} ${y})"><rect x="4" y="4" width="232" height="232" fill="#fbf9f2" stroke="#c9c4b4" stroke-width="3"/><circle cx="120" cy="120" r="46" fill="#2d5c94"/><circle cx="120" cy="120" r="18" fill="#e3b449"/><path d="M120 16Q146 74 120 90Q94 74 120 16ZM120 224Q146 166 120 150Q94 166 120 224ZM16 120Q74 94 90 120Q74 146 16 120ZM224 120Q166 94 150 120Q166 146 224 120Z" fill="#3f77b0"/><path d="M4 4Q70 8 70 70Q8 70 4 4ZM236 4Q170 8 170 70Q232 70 236 4ZM4 236Q70 232 70 170Q8 170 4 236ZM236 236Q170 232 170 170Q232 170 236 236Z" fill="#2d5c94"/></g>` }).join('')),
  tilesWall: svg(960, 720, '<rect width="960" height="720" fill="#dcd5c5"/>' + Array.from({ length: 48 }, (_, i) => { const x = (i % 8) * 120, y = Math.floor(i / 8) * 120, c = ['#4f7a55', '#d8a441', '#4f7a55', '#b8603f'][(i + Math.floor(i / 8)) % 4]; return `<rect x="${x + 3}" y="${y + 3}" width="114" height="114" fill="#f6f1e2"/><path d="M${x + 60} ${y + 14}L${x + 106} ${y + 60}L${x + 60} ${y + 106}L${x + 14} ${y + 60}Z" fill="${c}"/><circle cx="${x + 60}" cy="${y + 60}" r="14" fill="#f6f1e2"/>` }).join('')),
  ferry: svg(960, 720, sky(960, 720, '#e58f6a', '#f8d596') + '<circle cx="640" cy="360" r="80" fill="#fff0c2"/><path d="M0 420Q240 370 470 420T960 410V450H0Z" fill="#8a5a62"/><rect y="430" width="960" height="290" fill="#9a6670"/>' + ripples(450, 700, '#ffdca6') + '<path d="M180 500H560L520 570H220Z" fill="#c9702f"/><rect x="250" y="440" width="220" height="60" rx="8" fill="#f4e6cd"/>' + [0, 1, 2, 3].map((i) => `<rect x="${268 + i * 50}" y="456" width="30" height="24" fill="#5b3f4a"/>`).join('') + '<rect x="420" y="396" width="34" height="46" fill="#8c3b2c"/><path d="M0 660H960" stroke="#3d2a30" stroke-width="12"/>' + Array.from({ length: 9 }, (_, i) => `<path d="M${40 + i * 110} 660V720" stroke="#3d2a30" stroke-width="9"/>`).join('')),
  cafe: svg(720, 960, '<rect width="720" height="960" fill="#e9d9bd"/><rect x="80" y="90" width="560" height="420" fill="#9fc0c6"/><path d="M360 90V510M80 300H640" stroke="#f6efe0" stroke-width="18"/><rect y="640" width="720" height="320" fill="#8a6048"/><ellipse cx="250" cy="680" rx="120" ry="34" fill="#f6efe0"/><path d="M190 600h120l-14 76h-92Z" fill="#f6efe0"/><ellipse cx="250" cy="602" rx="58" ry="14" fill="#5a3b2a"/><ellipse cx="500" cy="760" rx="120" ry="34" fill="#f6efe0"/><circle cx="500" cy="744" r="50" fill="#d8a441"/>'),
  coverB: svg(720, 960, sky(720, 960, '#1b2547', '#4b6a8c') + '<text x="360" y="120" text-anchor="middle" font-family="serif" font-size="66" fill="#ffe39a">The Lantern</text><text x="360" y="196" text-anchor="middle" font-family="serif" font-size="66" fill="#ffe39a">Keeper</text><rect y="700" width="720" height="260" fill="#263a58"/>' + ripples(730, 940, '#e9b75c', 90, 660) + '<path d="M0 690H520V724H0Z" fill="#6d5440"/>' + girl(320, 660, 2) + lantern(432, 448, 1.25) + '<text x="360" y="920" text-anchor="middle" font-family="serif" font-size="30" fill="#f4ede0">Sam Weatherby</text>'),
  spread: svg(960, 720, '<rect width="960" height="720" fill="#d5d8d6"/><path d="M480 0V720" stroke="#b9bdbb" stroke-width="3"/>' + ripples(470, 700, '#8f9c9c') + pierDeck(440) + girl(330, 414, 1.3) + lantern(410, 275, 0.9) + '<rect y="120" width="960" height="150" fill="#eef0ee" opacity=".55"/><rect y="330" width="960" height="90" fill="#eef0ee" opacity=".45"/>'),
  letters: svg(600, 780, '<rect width="600" height="780" fill="#efe6d2"/><rect x="40" y="40" width="520" height="700" fill="none" stroke="#7a2f22" stroke-width="6"/><text x="300" y="250" text-anchor="middle" font-family="serif" font-size="52" fill="#3a2f22">Letters from</text><text x="300" y="316" text-anchor="middle" font-family="serif" font-size="52" fill="#3a2f22">a Stoic</text><path d="M240 380H360" stroke="#7a2f22" stroke-width="4"/><text x="300" y="460" text-anchor="middle" font-family="serif" font-size="34" fill="#3a2f22">Seneca</text>'),
}

// ── The files ───────────────────────────────────────────────────────────
// d: days before now. kb: size. Photos carry what was read out of them.

const doc = (id, path, d, kb, pages, extra = {}) => ({ id, path, d, kb, pages, ...extra })
const DOCS = [
  doc('file-contract', 'Studio/Lantern Keeper/lantern-keeper-contract.pdf', 30, 372, CONTRACT, { from: 'mail', caption: 'Signed by both of us', tags: ['lantern keeper', 'contract'], fav: true, title: 'Publishing agreement: The Lantern Keeper' }),
  doc('file-manuscript', 'Studio/Lantern Keeper/The Lantern Keeper manuscript.pdf', 12, 486, MANUSCRIPT, { caption: 'The words, as sent to Petra and Yuki', tags: ['lantern keeper', 'draft'], fav: true, title: 'The Lantern Keeper' }),
  doc('file-license', 'Studio/Licensing/license-terms.pdf', 1.7, 209, LICENSE, { from: 'mail', caption: 'Ledger & Lark calendar. Sign before Friday', tags: ['licensing', 'to sign'], title: 'License terms: calendar prints' }),
  doc('file-invoice', 'Studio/Invoices/invoice-0142.pdf', 20, 94, INVOICE, { caption: 'Four maps for Osei Maps', tags: ['invoice', 'unpaid'], title: 'Invoice 0142' }),
  doc('file-r-paper', 'Receipts/papelaria-central-brushes.pdf', 1, 62, receipt('Papelaria Central', 'December 6, 2026', ['Two round brushes: €18.40', 'Cotton paper pad, A3: €14.00'], '€32.40'), { from: 'mail', tags: ['receipt', 'supplies'], title: 'Receipt: Papelaria Central' }),
  doc('file-r-print', 'Receipts/oficina-mendes-test-prints.pdf', 11, 71, receipt('Oficina Mendes', 'November 26, 2026', ['Test prints, three papers: €24.00'], '€24.00'), { tags: ['receipt', 'prints'], title: 'Receipt: Oficina Mendes' }),
  doc('file-r-ledger', 'Receipts/ledgerly-solo.pdf', 2.1, 48, receipt('Ledgerly', 'December 5, 2026', ['Ledgerly Solo, one month: €12.00'], '€12.00'), { from: 'mail', tags: ['receipt'], title: 'Receipt: Ledgerly' }),
  doc('file-r-frame', 'Receipts/frames-for-the-stall.pdf', 6, 66, receipt('Casa das Molduras', 'December 1, 2026', ['Six plain frames, A4: €43.50'], '€43.50'), { tags: ['receipt', 'market stall'], title: 'Receipt: Casa das Molduras' }),
  doc('file-passport', 'passport-scan.pdf', 300, 902, [[['h', 1, 'Passport scan'], ['p', 'Sam Weatherby. Renew in January.']]], { sealed: true, caption: 'Renew in January', tags: ['identity'], title: 'Passport scan' }),
  doc('file-draft', 'Studio/price-list-first-try.pdf', 9, 38, [[['h', 1, 'Price list, first try'], ['p', 'Prints, cards and originals.']]], { trashed: 3, title: 'Price list, first try' }),
]

const pic = (id, path, d, at, draw, caption, extra = {}) => ({ id, path, d, at, draw, caption, ...extra })
const PHOTOS = [
  pic('file-ferry', 'Photos/Weekend/ferry-sunset.jpg', 1, '17:05', 'ferry', 'The ferry back, just before the sun went', { from: 'mail', people: ['Tom Fenwick'], tags: ['boats', 'sunset'], place: 'Cacilhas, Almada', cam: 'Pocket camera', fav: true, text: 'An orange ferry with a cream cabin crosses a pink river at sunset. A railing runs along the bottom of the picture.' }),
  pic('file-cafe', 'Photos/Weekend/coffee-by-the-window.jpg', 1, '11:20', 'cafe', 'Coffee with Tom before the ferry', { people: ['Tom Fenwick'], tags: ['weekend'], place: 'Cacilhas, Almada', text: 'A cup of coffee and a round pastry on a wooden table under a tall window.' }),
  pic('file-pier', 'Photos/Harbors/pier-end-lamp.jpg', 8, '16:52', 'pier', 'The lamp at the end, and a crate she could stand on', { tags: ['harbor', 'lantern', 'reference'], place: 'Belém, Lisbon', fav: true, text: 'A wooden pier over gray water, with a lantern on a post at its end and a wooden crate beside the post.' }),
  pic('file-dusk', 'Photos/Harbors/harbor-dusk.jpg', 8, '17:14', 'harborDusk', 'The same pier, twenty minutes later', { tags: ['harbor', 'reference'], place: 'Belém, Lisbon', text: 'A lamp glows at the edge of a pier while the sky turns from blue to coral. Two small boats are moored beyond it.' }),
  pic('file-morning', 'Photos/Harbors/harbor-morning.jpg', 36, '09:10', 'harborMorning', 'Morning at Setúbal. For spread 22', { tags: ['harbor', 'boats', 'reference'], place: 'Setúbal', fav: true, text: 'Painted houses with red roofs stand along a harbor, with three small boats on green water.' }),
  pic('file-boats', 'Photos/Harbors/three-boats.jpg', 36, '09:32', 'boats', 'Three boats on one rope', { tags: ['boats', 'reference'], place: 'Setúbal', text: 'Three small boats, blue, yellow and red, seen from the quay and tied to each other with a pale rope.' }),
  pic('file-lantern', 'Photos/Lanterns/lantern-at-night.jpg', 15, '19:40', 'lanternNight', 'How the glow sits on the water', { tags: ['lantern', 'reference'], place: 'Graça, Lisbon', fav: true, text: 'A lantern hangs from a dark post at night. Its light breaks into short gold lines on the water below.' }),
  pic('file-shop', 'Photos/Lanterns/old-lantern-in-a-window.jpg', 22, '12:05', 'shopLantern', 'In the window of a junk shop', { tags: ['lantern', 'reference'], place: 'Alfama, Lisbon', text: 'An old hurricane lantern hangs in a shop window above a wooden sill.' }),
  pic('file-study', 'Photos/Lanterns/lantern-study-3.jpg', 27, '15:30', 'lanternStudy', 'Lantern, study 3', { tags: ['lantern', 'sketch'], text: 'A drawing of a lantern with a warm yellow glow on cream paper.', words: 'soft edge, warm yellow', cam: null }),
  pic('file-tiles', 'Photos/Tiles/blue-flower-tiles.jpg', 44, '14:02', 'tilesBlue', 'For the balcony, maybe', { tags: ['tiles', 'balcony'], place: 'Graça, Lisbon', text: 'A square of sixteen blue and white tiles, each with a flower that has a yellow center.' }),
  pic('file-tiles2', 'Photos/Tiles/green-and-ochre-tiles.jpg', 44, '14:09', 'tilesWall', '', { tags: ['tiles'], place: 'Graça, Lisbon', text: 'A wall of cream tiles with green, ochre and brick-red diamonds.' }),
  pic('file-cover', 'Studio/Lantern Keeper/cover-b-girl-with-lantern.png', 4, '18:10', 'coverB', 'Cover B, the one they picked', { tags: ['lantern keeper', 'cover'], cam: null, fav: true, text: 'A book cover at night: a girl in a red coat holds a lantern on a pier.', words: 'The Lantern Keeper\nSam Weatherby' }),
  pic('file-spread', 'Studio/Lantern Keeper/spread-11-fog.png', 5, '16:00', 'spread', 'Spread 11, the fog', { tags: ['lantern keeper', 'spread'], cam: null, text: 'A girl with a lantern waits on a pier while bands of fog cross the page.' }),
]

const WALK_FILE = { id: 'file-walk', path: 'Recordings/Walk on the pier.m4a', d: 8, at: '16:48', kb: 2710, caption: 'Notes for the book, talked through', tags: ['lantern keeper', 'reference'], place: 'Belém, Lisbon' }
const BOOK_FILE = { id: 'file-letters', path: 'Books/Letters from a Stoic.epub', d: 58, at: '21:15', kb: 412, caption: 'One letter before bed', tags: ['books'] }

const ALBUMS = [
  { id: 'album-harbors', name: 'Harbors for the book', description: 'Water, boats and the pier.', cover: 'file-morning', members: ['file-morning', 'file-boats', 'file-pier', 'file-dusk'] },
  { id: 'album-lanterns', name: 'Lanterns', description: 'How a lamp looks at different hours.', cover: 'file-lantern', members: ['file-lantern', 'file-shop', 'file-study', 'file-pier'] },
  { id: 'album-weekend', name: 'Weekend with Tom', description: '', cover: 'file-ferry', members: ['file-ferry', 'file-cafe'] },
]

/** "Used in": [file, kind, id of the record, its title, days ago]. */
const USES = [
  ['file-walk', 'note', 'note-pier', 'Light at the end of the pier', 8],
  ['file-pier', 'note', 'note-pier', 'Light at the end of the pier', 8],
  ['file-cover', 'note', 'note-cover', 'The Lantern Keeper: cover notes', 4],
  ['file-manuscript', 'note', 'note-nov25', 'Call with Petra and Yuki, November 25', 12],
]

// What Recently deleted holds for the other apps.
const TRASH = [
  { id: 'trash-1', kind: 'note', recordId: 'note-gone-1', title: 'Stall layout, first try', d: 2 },
  { id: 'trash-2', kind: 'project', recordId: 'proj-gone-1', title: 'Autumn print swap', detail: 'with 3 tasks', d: 11 },
  { id: 'trash-3', kind: 'shelf', recordId: 'shelf-gone-1', title: 'To sort', detail: 'with 2 items', d: 19 },
]

// ── PDFs, built here so pdf.js has real pages to draw ───────────────────

const WIN = { '’': '\\222', '‘': '\\221', '“': '\\223', '”': '\\224', '—': '\\227', '€': '\\200', 'ç': '\\347', 'ú': '\\372', 'é': '\\351' }
const pdfText = (t) => t.replace(/[()\\]/g, '\\$&').replace(/[^\x20-\x7e]/g, (c) => WIN[c] ?? '?')
const wrap = (text, max) => text.split(' ').reduce((lines, word) => {
  const last = lines.at(-1)
  if (last && `${last} ${word}`.length <= max) lines[lines.length - 1] = `${last} ${word}`
  else lines.push(word)
  return lines
}, [])

// A lantern on a pier, in PDF path operators, under the words of a manuscript page.
const PAGE_ART = '0.86 0.90 0.91 rg 72 72 468 150 re f 0.45 0.58 0.62 rg 72 72 468 52 re f 0.45 0.35 0.28 rg 72 118 300 12 re f 96 76 8 44 re f 180 76 8 44 re f 264 76 8 44 re f 348 76 8 44 re f 1 0.9 0.62 rg 326 150 34 44 re f 0.23 0.2 0.17 rg 322 194 42 8 re f 322 144 42 6 re f 340 130 6 14 re f 0.77 0.33 0.25 rg 270 130 m 290 184 l 310 130 l f 0.91 0.72 0.58 rg 282 180 16 18 re f'

function pdfFile(pages, art) {
  const streams = pages.map((blocks, n) => {
    let y = 718
    let out = n > 0 && art ? `q 1 0 0 1 0 250 cm ${PAGE_ART} Q ` : ''
    out += '0.13 0.12 0.11 rg '
    for (const b of blocks) {
      const head = b[0] === 'h'
      const size = head ? (b[1] === 1 ? 20 : 14) : art ? 14 : 11.5
      if (head && y < 718) y -= 12
      for (const line of wrap(head ? b[2] : b[1], Math.floor(468 / (size * 0.5)))) {
        out += `BT /F${head ? 2 : art ? 3 : 1} ${size} Tf 72 ${y} Td (${pdfText(line)}) Tj ET\n`
        y -= size * 1.55
      }
      y -= 8
    }
    return out
  })
  const font = (name) => `<< /Type /Font /Subtype /Type1 /BaseFont /${name} /Encoding /WinAnsiEncoding >>`
  const objects = ['<< /Type /Catalog /Pages 2 0 R >>', `<< /Type /Pages /Kids [${streams.map((_, i) => `${6 + i * 2} 0 R`).join(' ')}] /Count ${streams.length} >>`, font('Helvetica'), font('Helvetica-Bold'), font('Times-Roman')]
  streams.forEach((s, i) => {
    objects.push(`<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents ${7 + i * 2} 0 R /Resources << /Font << /F1 3 0 R /F2 4 0 R /F3 5 0 R >> >> >>`)
    objects.push(`<< /Length ${s.length} >>\nstream\n${s}\nendstream`)
  })
  let pdf = '%PDF-1.4\n'
  const offsets = objects.map((body, i) => {
    const at = pdf.length
    pdf += `${i + 1} 0 obj\n${body}\nendobj\n`
    return at
  })
  const xref = pdf.length
  pdf += `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n${offsets.map((o) => `${String(o).padStart(10, '0')} 00000 n \n`).join('')}trailer\n<< /Size ${objects.length + 1} /Root 1 0 R >>\nstartxref\n${xref}\n%%EOF\n`
  return Buffer.from(pdf, 'latin1').toString('base64')
}

// ── Glue: runs in the page, at the end of each mock module ──────────────

/** End of `mock-files.ts`: empty the catalog and put Sam's files in it. */
function filesGlue(D) {
  const s = db()
  const now = Date.now()
  const ago = (d, at) => {
    const t = new Date(now - d * 86400000)
    if (at) t.setHours(+at.slice(0, 2), +at.slice(3), 0, 0)
    return t.toISOString()
  }
  const local = (iso) => {
    const t = new Date(iso)
    return new Date(t - t.getTimezoneOffset() * 60000).toISOString().slice(0, 19)
  }
  const urls = new Map()
  const entry = (f, at, media, origin = 'files') => {
    const name = baseName(f.path)
    const mime = mimeOf(name)
    const e = {
      id: f.id,
      storage: f.sealed ? { kind: 'sealed', blob: 'blob-' + f.id } : { kind: 'plain', path: f.trashed ? '.jatayu/trash/' + f.id + '/' + name : f.path },
      name, kind: kindOf(mime, name), mime, size: f.kb * 1024, hash: hexHash('content:' + f.path),
      modifiedAt: at, addedAt: at, updatedAt: at, origin,
      status: f.trashed ? { state: 'trashed', at: ago(f.trashed), from: parentOf(f.path) } : { state: 'present' },
      media, caption: f.caption ?? '', favourite: !!f.fav, hidden: false,
    }
    if (f.tags) e.tags = [...f.tags]
    if (f.people) e.people = [...f.people]
    if (f.place) e.place = f.place
    s.files.push(e)
    return e
  }
  s.files.length = 0
  for (const f of D.docs) {
    entry(f, ago(f.d, '10:30'), { pages: f.count }, f.from ?? 'files')
    urls.set(f.id, 'data:application/pdf;base64,' + f.pdf)
  }
  for (const f of D.photos) {
    const at = ago(f.d, f.at)
    const [w, h] = f.wh
    const media = { width: w, height: h, takenAt: at, takenLocal: local(at) }
    if (f.cam !== null) Object.assign(media, { cameraModel: f.cam ?? 'Phone', fNumber: 1.8, exposureTime: '1/250', iso: 100, focalLengthMm: 6 })
    const kb = 420 + (hash(f.id) % 480)
    entry({ ...f, kb }, at, media, f.from ?? 'files')
    made.set(f.id, D.draw[f.draw])
  }
  entry(D.walk, ago(D.walk.d, D.walk.at), { durationMs: D.walkMs, codec: 'aac' })
  entry(D.book, ago(D.book.d, D.book.at), {})
  made.set(D.book.id, D.draw.letters)

  // The recording plays: soft water, made on first use.
  let water = ''
  const wav = () => {
    const rate = 8000, n = (D.walkMs / 1000) * rate
    const b = new Uint8Array(44 + n)
    const v = new DataView(b.buffer)
    const str4 = (at, t) => [...t].forEach((c, i) => (b[at + i] = c.charCodeAt(0)))
    str4(0, 'RIFF'); v.setUint32(4, 36 + n, true); str4(8, 'WAVEfmt '); v.setUint32(16, 16, true); v.setUint16(20, 1, true); v.setUint16(22, 1, true)
    v.setUint32(24, rate, true); v.setUint32(28, rate, true); v.setUint16(32, 1, true); v.setUint16(34, 8, true); str4(36, 'data'); v.setUint32(40, n, true)
    const rand = prng(7)
    let low = 0
    for (let i = 0; i < n; i++) {
      low = low * 0.97 + (rand() - 0.5) * 0.03
      b[44 + i] = 128 + Math.round(low * 90 * (1.2 + Math.sin(i / rate)))
    }
    let out = ''
    for (let i = 0; i < b.length; i += 32768) out += String.fromCharCode(...b.subarray(i, i + 32768))
    return 'data:audio/wav;base64,' + btoa(out)
  }
  const drawn = mockFileUrl
  mockFileUrl = (id) => (id === D.walk.id ? (water ||= wav()) : (urls.get(id) ?? drawn(id)))

  s.albums.length = 0
  s.members.clear()
  for (const a of D.albums) {
    s.albums.push({ id: a.id, name: a.name, description: a.description, cover: a.cover, createdAt: ago(30), updatedAt: ago(2) })
    s.members.set(a.id, [...a.members])
  }
  s.uses.clear()
  for (const [file, kind, id, title, d] of D.uses) s.uses.set(file, [...(s.uses.get(file) ?? []), { owner: { kind, id }, title, when: ago(d) }])
  s.unused.clear()
  s.emptyFolders.clear()
  s.wasAt.clear()
  s.wasAt.set('file-passport', 'passport-scan.pdf')
  const home = '/home/sam/Jatayu'
  s.folder = { state: s.folder.state, path: home, ...(s.folder.state === 'notSetUp' ? { suggested: home } : {}), ...(s.folder.reason ? { reason: s.folder.reason } : {}) }
  if (s.settings.folder) s.settings.folder = home
  s.lastScan = new Date(now - 4 * 60000).toISOString()
  s.lastReport = { added: 0, changed: 0, moved: 0, missing: 0, returned: 0, get unchanged() { return s.files.filter(isPlainLive).length } }
}

/** End of `mock-documents.ts`: what was read out of each of those files. */
function documentsGlue(D) {
  const laid = (format, meta, pages) => {
    const chapters = pages.map((blocks) => blocks.map((b) => (b[0] === 'h' ? h(b[1], b[2]) : p(b[1]))))
    const out = lay(format, { ...NO_META, ...meta }, chapters, pages.map((_, i) => (format === 'epub' ? 'part' + i + '.xhtml' : '')))
    if (format === 'pdf') {
      let i = 0
      pages.forEach((blocks, n) => blocks.forEach(() => Object.assign(out.blocks[i++], { page: n + 1, html: '' })))
      for (const sec of out.sections) sec.page = out.blocks[sec.block].page
      out.pages = pages.length
      out.chapters = []
    }
    return out
  }
  const picture = (file, f) => {
    const sources = [p(f.text)]
    if (f.words) sources.push(h(2, 'Words in the picture'), { kind: 'code', raw: f.words })
    const out = lay('image', { ...NO_META, title: file.name.replace(/\.[^.]*$/, ''), description: f.text, subjects: f.tags ?? [] }, [sources], [''])
    for (const b of out.blocks) b.page = 1
    for (const sec of out.sections) sec.page = 1
    out.pages = 1
    out.media = { kind: 'picture', complete: true, doneMs: 0, picture: f.draw === 'coverB' || f.draw === 'spread' || f.draw === 'lanternStudy' ? 'illustration' : 'photo', people: 0, source: 'Described by Heron 2' }
    return out
  }
  const mine = (file) => {
    const d = D.docs.find((x) => x.id === file.id)
    if (d) return laid('pdf', { title: d.title, language: 'en' }, d.pages)
    if (file.id === D.book.id) return laid('epub', { title: 'Letters from a Stoic', authors: ['Seneca'], language: 'en', published: '1917', description: 'Seneca’s letters to his friend Lucilius, translated by Richard M. Gummere.', subjects: ['Philosophy'] }, D.letters)
    const f = D.photos.find((x) => x.id === file.id)
    if (f) return picture(file, f)
    if (file.id === D.walk.id) {
      const out = transcript(file, 'recording', D.said.map(([ms, k, text]) => at(ms, k === 'h' ? h(1, text) : p(text))), D.walkMs, D.walkMs)
      out.media.source = 'Transcribed by Harbor 3'
      return out
    }
    return null
  }
  const cache = new Map()
  const was = documentOf
  documentOf = (file) => {
    if (!cache.has(file.id)) cache.set(file.id, mine(file))
    return cache.get(file.id) ?? was(file)
  }
  const plans = planOf
  planOf = (file, format) =>
    D.photos.some((x) => x.id === file.id) || file.id === D.walk.id
      ? { state: 'ready', kind: kindOfMedia(file, format), totalMs: file.media.durationMs ?? 0, doneMs: file.media.durationMs ?? 0 }
      : plans(file, format)
  const stat = status
  status = () => ({ ...stat(), lastPass: new Date(Date.now() - 4 * 60000).toISOString() })
}

/** End of `mock-trash.ts`. */
function trashGlue(list) {
  entries = list.map(({ d, ...t }) => ({ ...t, deletedAt: ago(d), purgeAt: inDays(30 - d) }))
}

export const part = () => {
  const docs = DOCS.map(({ pages, ...f }) => ({ ...f, pages, count: pages.length, pdf: pdfFile(pages, f.id === 'file-manuscript') }))
  const photos = PHOTOS.map((f) => ({ ...f, wh: /width="(\d+)" height="(\d+)"/.exec(DRAW[f.draw]).slice(1).map((n) => n * 2) }))
  const data = { docs, photos, draw: DRAW, walk: WALK_FILE, walkMs: WALK_MS, said: WALK, book: BOOK_FILE, letters: LETTERS, albums: ALBUMS, uses: USES }
  const json = JSON.stringify(data)
  return {
    append: {
      'mock-files.ts': `;(${filesGlue})(${json});`,
      'mock-documents.ts': `;(${documentsGlue})(${json});`,
      'mock-trash.ts': `;(${trashGlue})(${JSON.stringify(TRASH)});`,
    },
    answers: {},
    rewrites: [],
  }
}

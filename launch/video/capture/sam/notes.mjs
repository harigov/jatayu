// Sam's notes, journal and library. See README.md for what is true of Sam.
//
// Dates are [days from the Monday of the page's week, 'HH:MM'], so a lesson set
// later in the week keeps every entry on its own weekday, and in a week set on
// Monday 7 December, -12 is Wednesday 25 November.
//
// A note is a list of blocks: ['h', heading], ['p', text], ['todo', [[done,
// text]]], ['ul' | 'ol', [text]], ['table', [header, ...rows]], ['quote',
// text], ['pic', name, caption]. The app has no link from one note to another,
// so a note names the other one.

const goal = (id) => ({ type: 'goal', id })

const NOTES = [
  {
    id: 'note-cover', title: 'The Lantern Keeper: cover notes', tags: ['lantern'], pinned: true, purpose: goal('goal-lantern'), made: [-12, '16:10'], changed: [0, '08:05'],
    body: [
      ['p', 'Sales picked B, the girl with the lantern, without the gold foil. A warm yellow does the glow instead. The finished cover goes to Petra on Thursday at noon, and the printer locks the file on Friday.'],
      ['h', 'Before it goes'],
      ['todo', [[false, 'Raise the title'], [false, 'Leave 12 mm for the spine'], [false, 'Warm yellow in place of the foil, then check it on Rita’s cream stock'], [false, 'Export for the printer on Wednesday'], [true, 'Redraw the hand on the lantern handle'], [true, 'Quiet the waves behind the title']]],
      ['h', 'The three ideas'],
      ['table', [['Idea', 'What it is', 'Where it stands'], ['A', 'The lighthouse at night', 'Keep for a print'], ['B', 'The girl holding the lantern', 'Picked'], ['C', 'The harbor map', 'Maybe the endpapers']]],
      ['h', 'Color'],
      ['ul', ['Sky: deep blue, almost green at the horizon', 'Lantern: warm yellow, the only bright thing on the page', 'Coat: brick red, so the girl reads from across a shop']],
      ['p', 'From the earlier talk: see “Call with Petra and Yuki, November 25”.'],
    ],
  },
  {
    id: 'note-nov25', title: 'Call with Petra and Yuki, November 25', tags: ['lantern', 'meeting'], origin: 'meeting', purpose: goal('goal-lantern'), made: [-12, '15:34'], changed: [-12, '15:52'],
    body: [
      // The app writes this at the top of every meeting note (template.rs, details_block).
      ['facts', [['When', 'Wednesday, November 25, 2026, 15:00–15:31 (Europe/Lisbon)'], ['Calendar', 'Tidewick Press'], ['Organizer', 'Petra Raman'], ['Spoke', 'Sam Weatherby, Petra Raman, Yuki Tanaka'], ['Join link', 'https://meet.tidewick.example.com/lantern']]],
      ['h', 'Summary'],
      ['p', 'A half hour on where the book stands. The interior is on schedule. The cover needs to be settled early in December so the printer can have it before the holidays.'],
      ['h', 'Decisions'],
      ['ul', ['The finished cover is due Thursday, December 10, at noon.', 'Chapter five can wait until after the cover.', 'Yuki keeps the schedule and sends changes by mail.']],
      ['h', 'To do'],
      ['todo', [[true, 'Sam: finish sketching chapter four'], [true, 'Sam: send three cover ideas before Sales meets'], [true, 'Petra: take the ideas to Sales'], [false, 'Yuki: send the spine width once the paper is chosen']]],
    ],
  },
  {
    id: 'note-paper', title: 'Paper samples from Rita', tags: ['print'], purpose: goal('goal-prints'), made: [-4, '12:20'], changed: [-1, '17:45'],
    body: [
      ['p', 'Four sheets from Oficina Mendes, each with the same test print of the lantern. To decide with Rita on Wednesday at 10.'],
      ['table', [['Paper', 'Weight', 'How the yellow looks', 'For'], ['Cream, uncoated', '300 gsm', 'Warm and soft', 'Prints'], ['Bright white, smooth', '250 gsm', 'Sharp, a bit cold', 'Price list'], ['Cotton, cold pressed', '300 gsm', 'Lovely, eats fine lines', 'Large prints'], ['Recycled gray', '270 gsm', 'Dull', 'No']]],
      ['h', 'Ask Rita'],
      ['todo', [[false, 'Price for 40 cards on the cream'], [false, 'Can they be ready by December 15?'], [false, 'Does the cotton take a second pass of blue?']]],
    ],
  },
  {
    id: 'note-packing', title: 'Packing list for the stall', tags: ['market'], made: [-6, '20:05'], changed: [-1, '19:30'],
    body: [
      ['p', 'Riverside winter market, Saturday, December 19. Stall 14, the corner one by the café, if I say yes. 40 euros for the day.'],
      ['h', 'Bring'],
      ['todo', [[false, 'Folding table from Harold'], [true, 'The blue cloth'], [false, 'Prints in sleeves, backed with card'], [false, '40 cards (order by the 15th)'], [false, 'Price list, two copies'], [true, 'Cash box and small change'], [false, 'Clips and tape'], [false, 'Flask, gloves, the warm hat']]],
      ['h', 'Prices, first guess'],
      ['table', [['What', 'Price'], ['Small print', '15 euros'], ['Large print', '35 euros'], ['Card', '3 euros'], ['Four cards', '10 euros']]],
    ],
  },
  {
    id: 'note-sourdough', title: 'Sourdough, the version that works', tags: ['recipes', 'baking'], made: [-58, '10:40'], changed: [-8, '09:15'],
    body: [
      ['p', 'One loaf. Mix in the afternoon, bake the next morning.'],
      ['table', [['Ingredient', 'Amount'], ['Bread flour', '400 g'], ['Whole wheat flour', '100 g'], ['Water', '360 g'], ['Starter, lively', '100 g'], ['Salt', '10 g']]],
      ['ol', ['Mix flour and water. Rest 40 minutes.', 'Add the starter, then the salt.', 'Fold every half hour, four times.', 'Leave on the counter until it has grown by half.', 'Shape, then overnight in the fridge.', 'Bake in the pot: 20 minutes with the lid, 22 without.']],
      ['quote', 'The kitchen is cold in December. Give it an extra hour.'],
    ],
  },
  {
    id: 'note-wall', title: 'Casa do Livro: the wall', tags: ['ideas'], made: [0, '07:40'], changed: [0, '07:48'],
    body: [
      ['p', 'Elena Duarte runs a bookshop in Setúbal and asks for one painted wall in spring. Saw the lighthouse drawings. Answer after Thursday.'],
      ['h', 'Ask before saying yes'],
      ['todo', [[false, 'How big is the wall, and what is on it now?'], [false, 'Inside or facing the street?'], [false, 'Which weeks in spring?'], [false, 'What can they pay, paint included?']]],
      ['h', 'First thought'],
      ['p', 'A pier that runs the length of the wall, one lamp lit at the end, and books stacked where the bollards would be.'],
    ],
  },
  {
    id: 'note-pier', title: 'Light at the end of the pier (for the book)', tags: ['lantern', 'ideas'], purpose: goal('goal-lantern'), made: [-9, '18:10'], changed: [-2, '18:40'],
    body: [
      ['p', 'Walked out at dusk to look at how the lamp actually behaves.'],
      ['pic', 'pier', 'The pier a little after five'],
      ['ul', ['The light on the water is broken into short strokes, never one line.', 'Stone nearest the lamp turns orange. Two steps away it is blue again.', 'Faces lit from below look older. Light the girl from the side.', 'Fog makes a ring. Use it for the spread where she waits.']],
      ['p', 'For spread 16: the lamp small, the sea very large.'],
    ],
  },
]

// The journal. 'j-travel' and 'j-notes' keep the demo's ids under Sam's names.
const JOURNALS = {
  'j-daily': { description: 'A few lines at the end of the day', shownTrackers: [] },
  'j-travel': { name: 'Sketch walks', icon: '\u{270f}\u{fe0f}', description: 'What I saw with a pencil in hand' },
  'j-notes': { name: 'Reading', description: 'Books, and what they left behind' },
}

/** [journal, date, title, paragraphs, extra]. */
const ENTRIES = [
  ['j-daily', [0, '07:55'], 'Cover week', ['Rain on the skylight. Petra wrote before eight: they picked B. I read it twice.', 'This morning is clear until one. Title first, spine second, coffee before either.'], { tags: ['lantern'], starred: true }],
  ['j-daily', [-1, '22:50'], 'Called Dad', ['The spare bed is already made up, seventeen days early. Dad wants to see the lantern drawings, all of them.', 'In bed late again. I keep saying 11:30.'], { tags: ['family'], place: 'Graça' }],
  ['j-daily', [-2, '19:30'], 'Eight kilometers', ['Longest yet. The last one was mostly stubbornness. Legs fine, left shoe not.', 'Two left to find before March.'], { tags: ['running'], starred: true, place: 'Ribeira das Naus' }],
  ['j-travel', [-2, '17:20'], 'Lamps on the pier', ['Stood at the end until my fingers stopped working. The lamp is not yellow where it hits the water. It is almost pink.'], { tags: ['harbor'], place: 'Cais do Ginjal' }],
  ['j-daily', [-3, '23:40'], 'Spread 15', ['Inked it. That is fifteen of twenty-four. The gulls took longer than the girl.'], { tags: ['lantern'] }],
  ['j-daily', [-5, '21:15'], 'Lunch with Ana', ['Ate on the studio stairs because the heater upstairs is loud. Ana looked at the cover sketches and liked the girl with the lantern best. I needed somebody to say it.'], { tags: ['friends'], place: 'The studio' }],
  ['j-notes', [-6, '22:30'], 'Seneca, letter two', ['He says reading everything is the same as reading nothing. I have six books open. Point taken, mostly.'], { tags: ['books'] }],
  ['j-daily', [-7, '18:45'], 'Slow start', ['Nothing went on the page until three. Then the whole of chapter four’s storm in an hour. I should stop being surprised by this.'], { tags: ['lantern'] }],
  ['j-daily', [-8, '20:00'], 'Bread', ['Second good loaf in a row. Wrote the amounts down properly this time.'], { tags: ['home'] }],
  ['j-travel', [-9, '13:00'], 'Tiles on Rua da Voz', ['Drew one doorway three times. The pattern repeats every four tiles, except where somebody mended it with the wrong blue. The wrong blue is the best part.'], { tags: ['tiles'], place: 'Graça', pic: 'tiles', caption: 'The mended corner' }],
  ['j-daily', [-10, '22:10'], 'Invoice', ['Sent Nadia nothing again. The maps were good work and it is fine to ask to be paid for them. Ask next week.'], { tags: ['work'] }],
  ['j-daily', [-12, '21:00'], 'The call', ['Petra and Yuki, half an hour, kind and exact. December 10 for the cover. I said yes before counting the days, then counted. It works.'], { tags: ['lantern'] }],
  ['j-daily', [-13, '23:55'], 'Late one', ['Redrew the harbor wall until midnight. It was fine at ten.'], { tags: ['sleep'] }],
  ['j-daily', [-14, '19:20'], 'Balcony', ['The door sticks again. Two planters would hide the worst of the railing. Something that survives me: rosemary.'], { tags: ['home'] }],
]

// What the assistant leaves itself, in its own journal. Not counted with Sam's.
ENTRIES.push(
  ['j-assistant', [0, '06:00'], 'Monday', ['The cover is due Thursday at noon and this morning is clear until one, so it goes first. Marcus needs an answer about stall 14 by tonight. Rain until lunch.']],
  ['j-assistant', [-1, '21:00'], 'For the week', ['Wednesday has Rita at 10 and the cover review at 3. Keep the export for after the review. The dentist is on Friday morning.']],
)

// The plans pages: [n, period, first day, agreed, reviewed, title, lines].
const PLANS = [
  [1, 'week', -7, -8, -1, 'The week', ['Ink spreads 14 and 15. Three runs. Lunch with Ana.', 'How it went: both spreads inked, three runs, and the long one reached 8 km. Bed was late four nights out of five.']],
  [2, 'week', 0, -1, null, 'The week', ['The cover first: finished and sent by Thursday at noon. Mornings are for drawing.', 'Three runs, the tile museum on Sunday, and lights out by 11:30 on weeknights.']],
  [3, 'month', -6, -6, null, 'December', ['Deliver the cover, stand at the winter market on the 19th, and fly to Bristol on the 23rd without work in the bag.']],
]

// The library. Books are out of copyright; everything else is invented or
// ordinary. No pictures: the app letters each cover itself.
const ITEMS = [
  { id: 'i-middlemarch', kindId: 'k-book', title: 'Middlemarch', creator: 'George Eliot', year: 1871, status: 'active', progress: [312, 880, 'page'], started: -36, added: 40, summary: 'A provincial town, its marriages and its ambitions, seen with great patience.', notes: 'A chapter before sleep. Some nights three.', tags: ['novel'], facts: { author: 'George Eliot', pages: '880' }, favourite: true },
  { id: 'i-letters', kindId: 'k-book', title: 'Letters from a Stoic', creator: 'Seneca', status: 'active', progress: [64, 254, 'page'], started: -13, added: 14, summary: 'Short letters on time, friendship, and how to live with less worry.', tags: ['philosophy'], facts: { author: 'Seneca', pages: '254' }, files: ['file-letters'] },
  { id: 'i-odyssey', kindId: 'k-book', title: 'The Odyssey', creator: 'Homer', status: 'done', rating: 90, started: -92, finished: -51, added: 95, summary: 'The long way home from Troy.', notes: 'Read for the sea. Stayed for the dog.', tags: ['poetry', 'sea'], facts: { author: 'Homer', pages: '442' }, favourite: true },
  { id: 'i-moby', kindId: 'k-book', title: 'Moby-Dick', creator: 'Herman Melville', year: 1851, status: 'wishlist', added: 9, summary: 'A whaling voyage and one captain’s grudge.', tags: ['sea'], facts: { author: 'Herman Melville', pages: '625' } },

  { id: 'i-keeper-tide', kindId: 'k-film', title: 'The Tide Keeper', creator: 'Inês Valadas', year: 2019, status: 'done', rating: 80, progress: [88, 88, 'minute'], finished: -16, added: 30, summary: 'A year with the last family minding a tide mill.', notes: 'The winter light is worth it alone.', facts: { director: 'Inês Valadas', runtime: '88' } },
  { id: 'i-paper-boats', kindId: 'k-film', title: 'Paper Boats', creator: 'Oren Vale', year: 2022, status: 'wishlist', added: 12, summary: 'Two sisters clear out their mother’s print shop.', facts: { director: 'Oren Vale', runtime: '102' } },
  { id: 'i-night-ferry', kindId: 'k-film', title: 'Night Ferry', creator: 'Rosa Meireles', year: 2017, status: 'wishlist', added: 4, summary: 'One crossing, told by the people who cannot sleep.', facts: { director: 'Rosa Meireles', runtime: '94' } },

  { id: 'i-lamplight', kindId: 'k-game', title: 'Lamplight Harbor', creator: 'Small Hours', year: 2024, status: 'active', progress: [7, 12, 'hour'], started: -20, added: 22, summary: 'Keep a harbor’s lamps lit through one long winter.', facts: { developer: 'Small Hours', platform: 'Computer' } },
  { id: 'i-mosaic', kindId: 'k-game', title: 'Mosaic Yard', creator: 'Two Kettles', year: 2023, status: 'done', rating: 80, finished: -44, added: 60, summary: 'A quiet puzzle about laying tiles.', facts: { developer: 'Two Kettles', platform: 'Phone' } },

  { id: 'i-slow-harbor', kindId: 'k-music', title: 'Harbor Hours', creator: 'The Lowland Trio', year: 2021, status: 'done', rating: 90, finished: -6, added: 70, summary: 'Piano, bass and brushes. Good for inking.', facts: { artist: 'The Lowland Trio' }, favourite: true },
  { id: 'i-small-rooms', kindId: 'k-music', title: 'Small Rooms', creator: 'Marta Leal', year: 2025, status: 'active', started: -5, added: 6, summary: 'Nine songs with one guitar.', facts: { artist: 'Marta Leal' } },
  { id: 'i-rain-studies', kindId: 'k-music', title: 'Rain Studies', creator: 'Teo Brandt', year: 2020, status: 'wishlist', added: 3, facts: { artist: 'Teo Brandt' } },

  { id: 'i-cafe-graca', kindId: 'k-restaurant', title: 'Café da Graça', status: 'done', rating: 80, finished: -23, added: 120, summary: 'Soup, toast and a table by the window.', notes: 'Lunch with Tom on Monday at 1.', facts: { cuisine: 'Café', address: 'Graça, Lisbon' }, favourite: true },
  { id: 'i-tasca', kindId: 'k-restaurant', title: 'Tasca do Farol', status: 'wishlist', added: 18, summary: 'Ana says the grilled sardines are the thing.', facts: { cuisine: 'Portuguese', address: 'Alfama, Lisbon' } },
  { id: 'i-noodle', kindId: 'k-restaurant', title: 'Little Lantern Noodles', status: 'wishlist', added: 7, facts: { cuisine: 'Noodles', address: 'Anjos, Lisbon' } },

  { id: 'i-sourdough', kindId: 'k-recipe', title: 'Sourdough', status: 'done', rating: 90, finished: -8, added: 58, summary: 'One loaf, mixed in the afternoon and baked the next morning.', tags: ['baking'], favourite: true,
    facts: { course: 'Baking', serves: '8', time: '75', ingredients: '400 g bread flour\n100 g whole wheat flour\n360 g water\n100 g starter\n10 g salt', method: 'Mix flour and water and rest 40 minutes.\nAdd the starter, then the salt.\nFold every half hour, four times.\nShape and leave overnight in the fridge.\nBake in the pot, 20 minutes covered and 22 open.' } },
  { id: 'i-caldo', kindId: 'k-recipe', title: 'Caldo verde', status: 'done', rating: 90, finished: -4, added: 80, summary: 'Potato and greens soup for a wet evening.', tags: ['soup'],
    facts: { course: 'Main', cuisine: 'Portuguese', serves: '4', time: '40', ingredients: '600 g potatoes\n1 onion\n2 garlic cloves\n200 g collard greens, sliced very thin\n1.5 l water\nOlive oil and salt', method: 'Simmer the potatoes, onion and garlic until soft.\nMash in the pot.\nAdd the greens and cook for 5 minutes.\nFinish with olive oil.' } },

  { id: 'i-negroni', kindId: 'k-drink', title: 'Negroni', status: 'done', rating: 80, finished: -30, added: 90, summary: 'Equal parts, stirred, with orange.',
    facts: { type: 'Cocktail', ingredients: '30 ml gin\n30 ml red bitter\n30 ml sweet vermouth\nOrange peel', method: 'Stir over ice.\nStrain over one large cube.\nTwist the peel on top.' } },

  { id: 'i-tile-museum', kindId: 'k-place', title: 'Tile museum', status: 'wishlist', added: 2, summary: 'A new show on until January.', notes: 'Sunday at 11 with Ana, lunch after.', facts: { type: 'Museum', country: 'Portugal', address: 'Lisbon' } },
  { id: 'i-setubal', kindId: 'k-place', title: 'Setúbal harbor', status: 'wishlist', added: 1, summary: 'Fishing boats, and Casa do Livro nearby.', facts: { type: 'Park', country: 'Portugal', address: 'Setúbal' } },
  { id: 'i-cabo', kindId: 'k-place', title: 'The lighthouse walk', status: 'done', rating: 100, finished: -43, added: 50, summary: 'Cliff path out to the lamp and back.', notes: 'Where idea A came from.', facts: { type: 'Hike', country: 'Portugal' }, favourite: true },
]

// [id, name, relationship, circle, email, role, about, extra facts]
const PEOPLE = [
  ['i-ana', 'Ana Ferreira', 'Friend', 'Inner circle', 'ana@ferreira.example.com', 'Designer', 'Friend, in the same studio building. Likes strong coffee and bad puns.', { birthday: '1993-12-20' }],
  ['i-tom', 'Tom Fenwick', 'Friend', 'Inner circle', 'tom.fenwick@example.com', 'Photographer', 'Old friend. Takes photographs. Ask about the ferry pictures.'],
  ['i-dad', 'Dad', 'Family', 'Inner circle', 'dad@weatherby.example.com', 'Bristol', 'Sunday calls. Flying over on December 23.'],
  ['i-harold', 'Harold Finch', 'Friend', 'Occasional', 'harold@boatclub.example.com', 'Boat club', 'Has a folding table to lend for the market.'],
  ['i-petra', 'Petra Raman', 'Colleague', '', 'petra@tidewick.example.com', 'Art director, Tidewick Press', 'Art director for The Lantern Keeper.'],
  ['i-yuki', 'Yuki Tanaka', 'Colleague', '', 'yuki.tanaka@example.com', 'Book designer, Tidewick Press', 'Keeps the schedule for the book.'],
  ['i-marcus', 'Marcus Webb', 'Colleague', '', 'marcus@riversidemarket.example.com', 'Riverside winter market', 'Holds stall 14 until tonight.'],
  ['i-sofia', 'Sofia Alonso', 'Colleague', '', 'sofia@ledgerandlark.example.com', 'Ledger & Lark', 'Licenses prints for calendars.'],
  ['i-nadia', 'Nadia Osei', 'Colleague', '', 'nadia@oseimaps.example.com', 'Osei Maps', 'Four maps. Invoice 0142 is still open.'],
  ['i-rita', 'Rita Mendes', 'Colleague', '', 'rita@oficinamendes.example.com', 'Printer, Oficina Mendes', 'Paper samples on Wednesday at 10.'],
  ['i-elena', 'Elena Duarte', 'Colleague', '', 'elena@casadolivro.example.com', 'Casa do Livro, Setúbal', 'New. Asked about a painted wall in spring.'],
]

/** [item, event, date, note, how] */
const LOGS = [
  ['i-middlemarch', 'started', -36, 'A long one for the dark months.'],
  ['i-middlemarch', 'progress', -3, '', 312],
  ['i-letters', 'started', -13, ''],
  ['i-odyssey', 'started', -92, ''],
  ['i-odyssey', 'finished', -51, 'Home at last.'],
  ['i-keeper-tide', 'finished', -16, ''],
  ['i-mosaic', 'finished', -44, ''],
  ['i-lamplight', 'started', -20, ''],
  ['i-slow-harbor', 'finished', -6, ''],
  ['i-small-rooms', 'started', -5, ''],
  ['i-cafe-graca', 'finished', -23, 'Pumpkin soup.'],
  ['i-sourdough', 'finished', -8, 'Best crust so far.'],
  ['i-caldo', 'finished', -4, ''],
  ['i-negroni', 'finished', -30, ''],
  ['i-cabo', 'finished', -43, 'Windy. Drew the lamp from below.'],
  ['i-ana', 'contact', -5, 'Lunch on the studio stairs.', 'inPerson'],
  ['i-tom', 'contact', -2, 'On the ferry, taking pictures.', 'inPerson'],
  ['i-tom', 'contact', -18, 'Sent each other pictures.', 'message'],
  ['i-dad', 'contact', -1, 'Spare bed is ready.', 'call'],
  ['i-harold', 'contact', -41, 'Saw them at the club.', 'inPerson'],
]

// Two small drawings of Sam's own, for the pages that have a picture.
const svg = (body) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 900 540" width="900" height="540">${body}</svg>`
const strokes = [[596, 372, 90], [628, 398, 54], [586, 424, 110], [640, 452, 44], [600, 482, 76]].map(([x, y, w]) => `<rect x="${x}" y="${y}" width="${w}" height="9" rx="4" fill="#f3b35a" opacity=".85"/>`).join('')
const tile = (x, y, c) => `<g transform="translate(${x} ${y})"><rect width="174" height="174" fill="#f4efe2"/><path d="M87 14 160 87 87 160 14 87Z" fill="${c}"/><circle cx="87" cy="87" r="34" fill="#f4efe2"/><circle cx="87" cy="87" r="15" fill="#d99a35"/><path d="M0 0h38A38 38 0 0 1 0 38ZM174 0v38A38 38 0 0 1 136 0ZM174 174h-38a38 38 0 0 1 38-38ZM0 174v-38a38 38 0 0 1 38 38Z" fill="${c}"/></g>`
const PICS = {
  pier: { blob: '9'.repeat(64), name: 'pier-at-dusk.svg', svg: svg(`<rect width="900" height="330" fill="#3d5a80"/><rect y="200" width="900" height="130" fill="#98739a"/><rect y="270" width="900" height="60" fill="#e79a76"/><rect y="330" width="900" height="210" fill="#24405f"/>${strokes}<path d="M0 372 620 326v26L0 470Z" fill="#1b2a3f"/><path d="M80 440v70M230 414v60M380 388v50M510 367v40" stroke="#1b2a3f" stroke-width="14"/><circle cx="640" cy="222" r="62" fill="#ffd27a" opacity=".3"/><path d="M640 330V236" stroke="#1b2a3f" stroke-width="10"/><rect x="622" y="204" width="36" height="40" rx="8" fill="#ffd27a"/><path d="M614 206l26-24 26 24Z" fill="#1b2a3f"/>`) },
  tiles: { blob: '8'.repeat(64), name: 'doorway-tiles.svg', svg: svg(`<rect width="900" height="540" fill="#cdbfa6"/>${[0, 1, 2, 3, 4].flatMap((i) => [0, 1, 2].map((j) => tile(9 + i * 178, 6 + j * 178, i === 3 && j === 1 ? '#3f8fb0' : '#2b4c8c'))).join('')}`) },
}

// ── Glue ──────────────────────────────────────────────────────────────

/** Helpers every appended block starts with; names are prefixed so they
 *  cannot collide with another part's. */
const HELPERS = `
  const PICS = ${JSON.stringify(PICS)};
  const monday = new Date(); monday.setHours(0, 0, 0, 0); monday.setDate(monday.getDate() - ((monday.getDay() + 6) % 7));
  const dayOf = (n) => { const d = new Date(monday); d.setDate(d.getDate() + n); return d.getFullYear() + '-' + String(d.getMonth() + 1).padStart(2, '0') + '-' + String(d.getDate()).padStart(2, '0') };
  const at = ([n, hm]) => new Date(dayOf(n) + 'T' + hm + ':00').toISOString();
  const text = (t) => t ? [{ type: 'text', text: t }] : [];
  const p = (t) => ({ type: 'paragraph', content: text(t) });
  const media = (name, caption) => ({ type: 'media', attrs: { blob: PICS[name].blob, kind: 'image', mime: 'image/svg+xml', filename: PICS[name].name, caption } });
  const attach = (name, caption) => ({ blob: PICS[name].blob, kind: 'image', mime: 'image/svg+xml', filename: PICS[name].name, byteLen: PICS[name].svg.length, width: 900, height: 540, caption });
`

const NOTE_CODE = `
  const block = ([kind, a, b]) =>
    kind === 'h' ? { type: 'heading', attrs: { level: 2 }, content: text(a) }
    : kind === 'p' ? p(a)
    : kind === 'quote' ? { type: 'blockquote', content: [p(a)] }
    : kind === 'pic' ? media(a, b)
    : kind === 'facts' ? { type: 'bulletList', content: a.map(([k, v]) => ({ type: 'listItem', content: [{ type: 'paragraph', content: [{ type: 'text', text: k + ':', marks: [{ type: 'bold' }] }, { type: 'text', text: ' ' + v }] }] })) }
    : kind === 'todo' ? { type: 'taskList', content: a.map(([checked, t]) => ({ type: 'taskItem', attrs: { checked }, content: [p(t)] })) }
    : kind === 'table' ? { type: 'table', content: a.map((row, i) => ({ type: 'tableRow', content: row.map((c) => ({ type: i ? 'tableCell' : 'tableHeader', content: [p(c)] })) })) }
    : { type: kind === 'ol' ? 'orderedList' : 'bulletList', content: a.map((t) => ({ type: 'listItem', content: [p(t)] })) };
  const made = ${JSON.stringify(NOTES)}.map((n) => ({
    id: n.id, title: n.title, body: { type: 'doc', content: n.body.map(block) }, tags: n.tags, pinned: !!n.pinned,
    purpose: n.purpose ?? null, origin: n.origin ?? 'own', createdAt: at(n.made), updatedAt: at(n.changed),
    attachments: n.body.filter((b) => b[0] === 'pic').map((b) => attach(b[1], b[2])),
  }));
`

// The demo's meeting note becomes Sam's call, its recordings in progress and
// its failed one go, and the transcript is that call.
const MEETINGS = `
;(() => {${HELPERS}${NOTE_CODE}
  Object.assign(doneNote, made.find((n) => n.id === 'note-nov25'));
  const start = at([-12, '15:00']), end = at([-12, '15:31']);
  recordings = recordings.filter((r) => r.stage.type === 'done');
  Object.assign(recordings[0], {
    title: 'Call with Petra and Yuki', startedAt: start, endedAt: end, updatedAt: end,
    event: sampleEvent({ uid: 'evt-nov25', calendarId: 'c-tandem', calendarName: 'Tidewick Press', title: 'Call with Petra and Yuki', start, end, organizer: 'petra@tidewick.example.com', attendees: ['sam@studio.weatherby.example.com', 'petra@tidewick.example.com', 'yuki.tanaka@example.com'], joinUrl: 'https://meet.tidewick.example.com/lantern' }),
  });
  const lines = [
    [1, 'Shall we start with where the inside pages are?'],
    [0, 'Chapter four is nearly sketched. I can start five after the cover.'],
    [2, 'That works. The printer needs the cover locked before the holidays.'],
    [1, 'Then let us say December 10, at noon.'],
    [0, 'December 10 is fine. I will send three ideas first.'],
  ];
  const t = transcripts.get(doneNote.id);
  Object.assign(t, {
    speakers: [{ key: 0, label: 'Sam Weatherby', how: { type: 'owner' } }, { key: 1, label: 'Petra Raman', email: 'petra@tidewick.example.com', how: { type: 'matched', score: 0.93 } }, { key: 2, label: 'Yuki Tanaka', email: 'yuki.tanaka@example.com', how: { type: 'matched', score: 0.9 } }],
    segments: lines.map(([speaker, words], i) => ({ startMs: i * 6000, endMs: i * 6000 + 5400, speaker, text: words })),
    createdAt: end, updatedAt: end,
  });
  delete t.parts;
})();
`

// Notes go in from mock.ts, which adds the demo's meeting note after mock-db
// has run. Parts gathered after this one may still add their own.
const MOCK = `
;(() => {${HELPERS}${NOTE_CODE}
  notes.length = 0; notes.push(...made);
  for (const pic of Object.values(PICS)) BLOBS[pic.blob] = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(pic.svg);
})();
`

const DB = `
;(() => {${HELPERS}
  const journalEdits = ${JSON.stringify(JOURNALS)};
  for (const j of journals) Object.assign(j, journalEdits[j.id] ?? {});

  // Only the demo's own pages go, so that another part's stay.
  const demo = (e) => /^e-/.test(e.id) || /^0198f000-0000-7000-8000-00000000000[123]$/.test(e.id);
  for (let i = entries.length - 1; i >= 0; i--) if (demo(entries[i])) entries.splice(i, 1);
  const tz = 'Europe/Lisbon';
  ${JSON.stringify(ENTRIES)}.forEach(([journalId, when, title, paras, x = {}], i) => {
    const content = paras.map(p);
    if (x?.pic) content.splice(1, 0, media(x.pic, x.caption));
    entries.push({
      id: 'sam-e-' + i, journalId, title, body: { type: 'doc', content }, localDate: dayOf(when[0]), tz,
      createdAt: at(when), updatedAt: at(when), tags: x?.tags ?? [], starred: !!x?.starred,
      attachments: x?.pic ? [attach(x.pic, x.caption)] : [],
      ...(x?.place ? { location: { latitude: 38.72, longitude: -9.13, placeName: x.place } } : {}),
    });
  });
  for (const [n, period, first, agreed, reviewed, title, lines] of ${JSON.stringify(PLANS)}) {
    const starts = period === 'month' ? dayOf(first).slice(0, 8) + '01' : dayOf(first);
    entries.push({
      id: '0198f000-0000-7000-8000-0000000005a' + n, journalId: 'j-plans', title, body: { type: 'doc', content: lines.map(p) },
      localDate: starts, tz, createdAt: at([agreed, '18:00']), updatedAt: at([reviewed ?? agreed, '18:00']), tags: [], starred: false, attachments: [],
      plan: { period, starts, agreed: dayOf(agreed), ...(reviewed === null ? {} : { reviewed: dayOf(reviewed) }) },
    });
  }

  items.length = 0; logs.length = 0;
  const seed = (i) => {
    const { progress, started, finished, added, ...rest } = i;
    items.push(seedItem({
      ...rest,
      progress: progress ? { position: progress[0], total: progress[1], unit: progress[2] } : null,
      startedOn: started === undefined ? null : dayOf(started),
      finishedOn: finished === undefined ? null : dayOf(finished),
      createdAt: at([-added, '12:00']), updatedAt: at([finished ?? started ?? -added, '12:00']),
    }));
  };
  ${JSON.stringify(ITEMS)}.forEach(seed);
  ${JSON.stringify(PEOPLE)}.forEach(([id, title, relationship, circle, email, subtitle, summary, more], i) =>
    seed({ id, kindId: 'k-contact', title, status: 'active', subtitle, summary, added: 200 - i, facts: { relationship, ...(circle ? { circle } : {}), email, ...(more ?? {}) } }));
  ${JSON.stringify(LOGS)}.forEach(([itemId, event, when, note, extra], i) => logs.push({
    id: 'sam-l-' + i, itemId, event, date: dayOf(when), tz, note, rating: null,
    position: typeof extra === 'number' ? extra : null, minutes: null, ...(typeof extra === 'string' ? { via: extra } : {}),
    createdAt: at([when, '20:00']), updatedAt: at([when, '20:00']),
  }));
})();
`

// The demo's proposed note is about its own life.
const PROPOSALS = `
;(() => { const i = proposals.findIndex((x) => x.id === 'prop-note'); if (i >= 0) proposals.splice(i, 1) })();
`

/** This part of Sam's life, as `index.mjs` gathers it. */
export const part = (o = {}) => ({
  append: { 'mock-db.ts': DB, 'mock.ts': MOCK, 'mock-meetings.ts': MEETINGS, 'mock-proposals.ts': PROPOSALS },
  answers: {},
  rewrites: [
    // Ids and a title other parts of the demo point at.
    ['n-meeting-done', 'note-nov25'],
    ['Design sync', 'Call with Petra and Yuki', /mock-(growth|meetings)\.ts/],
    ['i-dune', 'i-odyssey', /mock-feed\.ts/],
    ['i-pnin', 'i-middlemarch', /mock-feed\.ts/],
  ],
})

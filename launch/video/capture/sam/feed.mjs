// Sam's Feed: what they follow, what is worth reading, three podcasts and what
// the player reads aloud. See README.md for what is true of Sam. Every
// publication, person and show here is invented.
//
// Data first, then the code added to the end of `mock-feed.ts` and
// `mock-listen.ts`. Times are hours before the page's own clock.

// ── Pictures: flat drawn scenes, no words in them ────────────────────────

const svg = (body, w = 640, h = 320) =>
  `data:image/svg+xml;base64,${Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 640 320" preserveAspectRatio="xMidYMid slice">${body}</svg>`).toString('base64')}`
const rect = (x, y, w, h, fill, r = 0) => `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${r}" fill="${fill}"/>`
const dot = (x, y, r, fill, o = 1) => `<circle cx="${x}" cy="${y}" r="${r}" fill="${fill}" opacity="${o}"/>`
const path = (d, fill) => `<path d="${d}" fill="${fill}"/>`
const waves = (y, fill) => path(`M0 ${y} q40 -14 80 0 t80 0 t80 0 t80 0 t80 0 t80 0 t80 0 t80 0 V320 H0Z`, fill)

const tiles = () => {
  let out = rect(0, 0, 640, 320, '#e9e2d0')
  for (let x = 0; x < 8; x++)
    for (let y = 0; y < 4; y++) {
      const cx = x * 80 + 40
      const cy = y * 80 + 40
      out += rect(cx - 38, cy - 38, 76, 76, '#f6f1e3', 3) + path(`M${cx} ${cy - 30} L${cx + 30} ${cy} L${cx} ${cy + 30} L${cx - 30} ${cy}Z`, (x + y) % 2 ? '#2f5d8c' : '#d89a3c') + dot(cx, cy, 10, '#f6f1e3')
    }
  return out
}

const SCENE = {
  harbor: svg(rect(0, 0, 640, 320, '#f2c9a0') + dot(470, 120, 54, '#f7e3b5') + path('M96 230 L116 92 H150 L170 230Z', '#f6efe2') + rect(110, 68, 46, 26, '#b4533c', 4) + waves(218, '#3f6f86') + waves(262, '#2f5670') + path('M350 226 h120 l-18 26 h-82Z', '#7a3b2e') + rect(404, 176, 6, 50, '#3a2c28') + path('M410 178 L452 218 H410Z', '#f6efe2')),
  night: svg(rect(0, 0, 640, 320, '#1f2a4a') + dot(500, 80, 34, '#f4e7b8') + dot(486, 72, 30, '#1f2a4a') + dot(100, 60, 3, '#f4e7b8') + dot(220, 110, 2, '#f4e7b8') + dot(360, 46, 3, '#f4e7b8') + rect(170, 90, 190, 150, '#3a466b', 6) + rect(186, 106, 72, 118, '#f3c163') + rect(272, 106, 72, 118, '#e7a94c') + rect(0, 248, 640, 72, '#141c33')),
  lantern: svg(rect(0, 0, 640, 320, '#27415c') + dot(320, 172, 130, '#f3c163', 0.22) + dot(320, 172, 82, '#f3c163', 0.35) + path('M296 96 q24 -34 48 0', '#c9b38a') + rect(278, 100, 84, 18, '#8a5a3b', 6) + rect(290, 118, 60, 100, '#f7d27c', 8) + path('M320 140 q22 28 0 52 q-22 -24 0 -52Z', '#e8793a') + rect(278, 218, 84, 18, '#8a5a3b', 6) + waves(272, '#1b3048')),
  bench: svg(rect(0, 0, 640, 320, '#e6d6bd') + rect(0, 214, 640, 26, '#8a5a3b') + rect(46, 240, 26, 80, '#6f4730') + rect(568, 240, 26, 80, '#6f4730') + rect(96, 150, 108, 64, '#c8553d', 6) + rect(96, 138, 108, 16, '#9d3f2d', 4) + rect(236, 172, 96, 42, '#2f5d8c', 6) + rect(236, 160, 96, 16, '#224566', 4) + rect(376, 92, 16, 122, '#d89a3c', 6) + path('M376 92 h16 l-8 -34Z', '#4a3a30') + rect(412, 118, 14, 96, '#5b8a6b', 6) + rect(470, 184, 110, 30, '#f8f3e8', 3) + rect(480, 170, 110, 14, '#efe6d2', 3)),
  books: svg(rect(0, 0, 640, 320, '#dfe3d6') + rect(120, 70, 56, 200, '#2f5d8c', 4) + rect(182, 98, 44, 172, '#c8553d', 4) + rect(232, 56, 64, 214, '#d89a3c', 4) + rect(302, 112, 36, 158, '#5b8a6b', 4) + rect(344, 80, 72, 190, '#6b4a6e', 4) + path('M430 270 L478 96 L520 108 L472 282Z', '#9d3f2d') + rect(90, 270, 470, 16, '#8a5a3b')),
  stall: svg(rect(0, 0, 640, 320, '#cfe0e4') + rect(120, 96, 8, 180, '#6f4730') + rect(512, 96, 8, 180, '#6f4730') + path('M96 108 L140 60 H500 L544 108Z', '#c8553d') + path('M96 108 q28 30 56 0 t56 0 t56 0 t56 0 t56 0 t56 0 t56 0 t56 0Z', '#f6efe2') + rect(110, 214, 420, 20, '#8a5a3b') + rect(160, 164, 76, 50, '#f8f3e8', 3) + rect(256, 148, 66, 66, '#f8f3e8', 3) + rect(342, 164, 76, 50, '#f8f3e8', 3) + dot(198, 188, 14, '#2f5d8c') + dot(289, 180, 18, '#d89a3c') + dot(380, 188, 14, '#5b8a6b') + rect(0, 276, 640, 44, '#8d8a80')),
  tiles: svg(tiles()),
}

// ── What Sam follows ─────────────────────────────────────────────────────

const web = (id, title, host, folder = '') => ({ id, title, folder, kind: { type: 'web', url: `https://${host}/feed.xml` }, siteUrl: `https://${host}` })
const show = (id, title, host, author, directoryId, more = {}) => ({ ...web(id, title, host), podcast: { author, directoryId, ...more } })
const letter = (id, title, sender) => ({ id, title, kind: { type: 'mail', sender, name: title }, images: false, found: true })

const SOURCES = [
  web('src-harbour', 'The Harbour Review', 'harbourreview.example'),
  web('src-workbench', 'The Workbench Review', 'workbench.example', 'Craft'),
  web('src-maker', 'Maker Weekly', 'makerweekly.example', 'Craft'),
  letter('src-sketch', 'The Morning Sketch', 'hello@morning-sketch.example.com'),
  letter('src-short', 'The Short List', 'daily@shortlist.example.com'),
  show('src-water', 'Slow Water', 'slowwater.example', 'Beatriz Lourenço', '1450001', { download: { type: 'newest', count: 2 }, queueNew: true }),
  show('src-table', 'The Long Table', 'longtable.example', 'Jonah Ellery', '1450002'),
  show('src-repairs', 'Small Repairs', 'smallrepairs.example', 'Mira and Dot', '1450003'),
  { id: 'src-newsletters', title: 'Newsletters', kind: { type: 'newsletters' }, images: false },
]

// ── Stories ──────────────────────────────────────────────────────────────
// `p` is the text, a paragraph a string. `points` is its summary.

const STORIES = [
  {
    id: 'st-sleep', source: 'src-harbour', h: 3, author: 'Clara Voss', scene: 'night',
    title: 'Why the last hour of light matters for sleep',
    summary: 'Your body reads the evening as closely as the morning. A look at lamps, screens and the hour before bed.',
    p: [
      'Most advice about sleep starts at the pillow. It should probably start an hour or two earlier, when the room is still lit and you are doing one more thing. The body keeps its own clock, and light is what sets it. A bright ceiling lamp at ten in the evening tells that clock the day is still going.',
      'Sleep researchers have been saying a version of this for years. What matters is how bright the light is, how long you sit in it and how late it comes. A screen held close counts, but the room around you often counts for more.',
      'The fix is dull and it works. Turn off the overhead light after nine. Use one or two low lamps, the warmer the better, and keep them below eye level. Finish the close work, the kind that needs a white desk lamp, earlier in the evening.',
      'Morning light does the other half of the job. Ten minutes outside soon after waking, even under cloud, is far brighter than any kitchen. People who get it tend to feel tired at a steadier time at night.',
      'None of this needs a gadget. Pick the hour you want to be asleep, count back one, and let the flat get dim.',
    ],
    points: ['Bright light late in the evening tells your body clock it is still day.', 'After nine, use one or two low, warm lamps instead of the ceiling light.', 'Ten minutes outside in the morning helps you feel tired at a steady time.'],
  },
  {
    id: 'st-inks', source: 'src-workbench', h: 5, author: 'Hugo Sand', scene: 'bench',
    title: 'Printing with fewer inks',
    summary: 'Two or three well chosen inks can carry a whole picture, and they make you decide what the picture is about.',
    p: [
      'A print with two inks is not a poorer version of a print with seven. It is a different drawing. When you have only a deep blue and a warm orange, you have to say early where the light is, what is close and what is far.',
      'Start with the dark ink. It has to do the drawing on its own, so make a proof with nothing else and look at it from across the room. If you can read the picture there, the second ink is free to do one job: warmth, or distance, or the single thing you want people to see first.',
      'Overlaps give you a third color for nothing. Blue over orange makes a brown that is good for wood and rooftops. Test the overlap on the paper you will sell, because a soft cotton sheet drinks ink and shifts everything a shade darker.',
      'Screens will mislead you here. A color that glows on a monitor may sit flat on paper. Ask your printer for drawdowns, small swatches of the real ink on the real stock, and keep them in an envelope with the date on it.',
      'Fewer inks also means a shorter setup and fewer chances for plates to slip. The saving is real, but it is the second reason to try it.',
    ],
    points: ['Make the dark ink carry the drawing before you add a second color.', 'Overlapping two inks gives you a third. Proof it on the paper you will sell.', 'Ask for drawdowns of the real ink on the real stock, not a screen match.'],
  },
  {
    id: 'st-no', source: 'src-maker', h: 7, author: 'Dana Whitlock',
    title: 'How to say no to work you would like to do',
    summary: 'The hard ones are the good ones. A short, kind reply that keeps the door open.',
    p: [
      'Turning down bad work is easy. The fee is low, the brief is muddy, and you can hear it in the first message. The hard no is for the job you would enjoy, from somebody you like, in a month that is already full.',
      'Before you answer, look at the calendar and not at your feelings. Count the working days the job needs, then count the ones you have. If the only room is evenings and weekends, the answer is no, however much you want it.',
      'Then reply quickly. A slow maybe is worse for them than a fast no, because they are waiting to plan around you. Three sentences are enough. Thank them and name the thing you liked. Say plainly that you cannot take it on. Offer one real alternative: a later date, a smaller piece, or a name you trust.',
      'Leave out the long explanation. It invites a negotiation, and you will lose it, because you wanted the job to begin with.',
      'Here is one to keep: “Thank you for thinking of me. I love the idea of the wall, but I can’t give it the time it needs before spring. If May works for you, I’d be glad to talk then.”',
    ],
    points: ['Decide from the calendar, not from how much you like the job.', 'Answer quickly, in about three sentences.', 'Offer one real alternative and skip the long explanation.'],
  },
  {
    id: 'st-keeper', source: 'src-harbour', h: 4.5, author: 'Rui Amaral', scene: 'lantern',
    title: 'The last lighthouse keeper in Porto',
    summary: 'The lamp has run itself for years. One retired keeper still walks out to look at it.',
    p: [
      'Armando Reis walks to the end of the breakwater most mornings. The light there has turned itself on and off for a long time now, and nobody needs him to check it. He checks it anyway.',
      'He started at nineteen, when the job meant winding, polishing and writing everything down. The log asked for the weather every four hours, the time the lamp was lit and anything unusual. Most nights nothing was unusual. He says that was the point.',
      'What he misses is the glass. The lens was a stack of rings taller than a child, and it had to be wiped with a soft cloth before dusk. Do it badly and the beam came out smeared, and a fisherman would tell you so the next day.',
      'The new lamp is small and very good. He admits this without much pleasure. It does not need anyone, which he thinks is fine for a lamp and less fine for a harbor.',
      'On the walk back he stops for coffee at the same counter. The owner asks if the light is still there. He says it was when he left.',
    ],
    points: ['A retired keeper in Porto still visits a light that now runs itself.', 'The old work was winding, polishing and keeping a log every four hours.', 'He thinks a harbor still needs somebody to look.'],
  },
  {
    id: 'st-tide', source: 'src-harbour', h: 27, author: 'Clara Voss', scene: 'harbor', audio: true,
    title: 'A port that runs on tides',
    summary: 'In one small harbor the ferry, the bakery and the school bell all move with the water.',
    p: [
      'The timetable at the harbor office changes every day, and nobody complains. The channel is shallow. When the water drops, the ferry waits, and so does everything that depends on the ferry.',
      'The bakery takes its flour from the morning boat, so bread is early one week and late the next. The school starts when the teacher from across the water can get there. Visitors find this charming for about a day.',
      'People who live here carry a small printed table of high and low water. It is free at the fish counter. Older residents do not need it. They look at the second step below the quay and know the hour well enough.',
      'There has been talk of dredging the channel so boats could run on the clock. The harbor master is not against it. She only points out that the town has had two hundred years of practice at waiting, and very little at hurrying.',
    ],
    points: ['A shallow channel means the ferry follows the tide, not the clock.', 'The bakery and the school move with it.', 'Dredging has been discussed and not decided.'],
  },
  {
    id: 'st-spine', source: 'src-workbench', h: 29, author: 'Mira Lund', scene: 'books',
    title: 'How much room a spine really needs',
    summary: 'Page count, paper and binding decide the width. Measure a dummy before you place a title near the fold.',
    p: [
      'A cover is drawn flat and lives folded. The strip in the middle looks like leftover space on screen, and then it turns out to be the only part anyone sees on a shelf.',
      'Its width comes from three things: how many pages there are, how thick each sheet is and how the book is bound. A picture book on heavy paper with board covers can need twice the spine you would guess from its thirty-two pages.',
      'Do not work from a guess. Ask the printer for a blank dummy made with the chosen paper and binding, and measure it with a ruler. Then leave a little air on both sides, since the fold can wander by a millimeter or two.',
      'Keep faces, letters and thin lines away from the joint. Let color and sky run across it. If the title sits close to the fold on the front, move it up and in before anybody has to ask.',
    ],
    points: ['Spine width depends on page count, paper and binding.', 'Measure a blank dummy from the printer.', 'Keep faces and lettering away from the joint.'],
  },
  {
    id: 'st-price', source: 'src-maker', h: 52, author: 'Dana Whitlock', scene: 'stall',
    title: 'Pricing a print so the second one pays',
    summary: 'Count the paper, the printing, the sleeve, the stall and your hour. Then round to a number you can make change for.',
    p: [
      'The first print of an edition never pays for itself. It carries the drawing, the proof and the afternoon you spent getting the green right. The question is whether the second one, and the tenth, leave you anything.',
      'Write down what one copy costs: paper, ink or printing, sleeve, backing board and label. Add a share of the stall fee, based on how many you honestly expect to sell, not how many you are bringing. Then add your time at the table.',
      'Now compare that with what people around you charge. If you are far below, raise it. A very low price makes a careful print look like a flyer.',
      'Keep three sizes and three prices, and make them round. You will be making change with cold hands while somebody asks whether the lighthouse is a real one.',
    ],
    points: ['Work out the cost of one copy, including a share of the stall fee.', 'Do not price far below the tables around you.', 'Three sizes, three round prices.'],
  },
  {
    id: 'st-stall', source: 'src-maker', h: 6, author: 'Owen Park', scene: 'stall',
    title: 'A market table that sets up in ten minutes',
    summary: 'One crate for the cloth and clips, one for the prints, and a list taped inside the lid.',
    p: [
      'The people who look calm at nine in the morning have done this at home first. They set the whole table up once on the kitchen floor, took a photo of it, and packed it in the order it comes out.',
      'Bring a cloth that reaches the ground, so the boxes hide under it. Bring clips, because it will be windy.',
    ],
  },
  {
    id: 'st-azulejo', source: 'src-harbour', h: 75, author: 'Rui Amaral', scene: 'tiles', read: true, saved: true,
    title: 'The tile painters who still work by the numbers',
    summary: 'Every tile has a number on the back. Lose the order and the ship sails upside down.',
    p: [
      'In a workshop behind a green door, two painters lay out blank tiles in a grid and number each one before the first brush stroke. A whole wall is painted flat, fired a few tiles at a time, and put back together by those numbers.',
      'The blue looks gray until it comes out of the kiln. They have learned to judge it anyway.',
    ],
  },
  {
    id: 'st-paper', source: 'src-workbench', h: 98, author: 'Mira Lund', read: true,
    title: 'Keeping cotton paper flat through a damp winter',
    summary: 'Store it lying down, off the outside wall, and let it rest in the room before you paint.',
    p: ['Paper takes on the weather of the room. In a damp month, keep sheets flat between boards, away from outside walls, and bring out tomorrow’s sheet the night before.'],
  },
  {
    id: 'st-desk', source: 'src-maker', h: 122, author: 'Owen Park', read: true, scene: 'bench',
    title: 'Nine desks, and the one thing each owner would keep',
    summary: 'A bone folder, a jam jar, a radio with one station.',
    p: ['We asked nine people who make things what they would save if the rest of the desk had to go. Nobody chose anything expensive.'],
  },
  {
    id: 'st-hands', source: 'src-sketch', h: 2, mail: 'msg-sketch-1',
    title: 'One drawing a day: hands',
    summary: 'Today: how to draw a hand holding something. Start with the thing it holds.',
    p: ['Today: how to draw a hand holding something. Start with the thing it holds.', 'Draw the cup, the brush or the handle first, as a plain shape. Then wrap the fingers around it. The object tells the fingers where to go, and you stop guessing.'],
  },
  {
    id: 'st-water', source: 'src-sketch', h: 26, mail: 'msg-sketch-0',
    title: 'One drawing a day: still water',
    summary: 'Draw the reflection before you draw the boat.',
    p: ['Draw the reflection before you draw the boat. Keep the lines flat and leave more paper white than feels safe.'],
  },
  {
    id: 'st-seven', source: 'src-short', h: 1.6, mail: 'msg-short-1',
    title: 'Seven links for Monday',
    summary: 'A better way to mix greens, why old maps are wrong on purpose, and five more.',
    p: ['A better way to mix greens, why old maps are wrong on purpose, and five more.', 'Also today: a librarian’s system for returned bookmarks, how to sharpen a knife without rushing, a short film about ferry cats, a chart of bread rising and one very good soup.'],
  },
]

// ── Podcasts ─────────────────────────────────────────────────────────────
// Lengths stay under twenty minutes: the demo's silent audio stops there.

const EPISODES = [
  {
    id: 'ep-ferry', source: 'src-water', h: 4, n: 24, len: '18:40', downloaded: true, transcript: true,
    title: 'The ferry that waits for the water',
    summary: 'A morning on a small crossing where the tide writes the timetable, with the woman who has steered it for twenty years.',
    chapters: [['0:00', 'Low water at seven'], ['3:10', 'Meeting the skipper'], ['7:45', 'Reading the second step'], ['12:20', 'The fog morning'], ['16:05', 'Why nobody hurries']],
    links: 'Field recordings from the quay. Music by a friend of the show.',
  },
  {
    id: 'ep-lamps', source: 'src-water', h: 172, n: 23, len: '17:15', downloaded: true,
    title: 'Lamps along the pier',
    summary: 'Who lit them, who trimmed the wicks, and what the pier sounds like after dark.',
    chapters: [['0:00', 'Dusk'], ['4:30', 'The lamp store'], ['10:05', 'A night without light'], ['14:40', 'Walking home']],
    links: 'With thanks to the harbor museum’s volunteers.',
  },
  {
    id: 'ep-night', source: 'src-water', h: 340, n: 22, len: '16:30', read: true,
    title: 'What the harbor sounds like at night',
    summary: 'Ropes, a loose halyard, one generator and a long quiet.',
    chapters: [['0:00', 'After the last boat'], ['6:00', 'Ropes and rigging'], ['11:30', 'Before the bakers']],
    links: 'Best with headphones.',
  },
  {
    id: 'ep-bread', source: 'src-table', h: 22, n: 58, len: '19:30', downloaded: true,
    title: 'Sunday bread with people you keep meaning to see',
    summary: 'On standing invitations, and why a plain loaf beats a dinner party.',
    chapters: [['0:00', 'The standing invitation'], ['5:20', 'What to cook'], ['11:45', 'When somebody cancels'], ['16:10', 'Letters']],
    links: 'The loaf from this week is a slow overnight one.',
  },
  {
    id: 'ep-soup', source: 'src-table', h: 190, n: 57, len: '18:05', read: true,
    title: 'Caldo verde for six',
    summary: 'One pot, a lot of greens, and a long argument about the sausage.',
    chapters: [['0:00', 'The pot'], ['6:15', 'Cutting the greens'], ['12:40', 'At the table']],
    links: 'Serves six, or four who are cold.',
  },
  {
    id: 'ep-door', source: 'src-repairs', h: 46, n: 112, len: '14:50', read: true,
    title: 'A door that sticks every winter',
    summary: 'Swollen wood, a tired hinge, and how to tell which one you have before you reach for the plane.',
    chapters: [['0:00', 'Listen to the door'], ['4:05', 'Check the hinges'], ['9:30', 'Plane, or wait for spring']],
    links: 'You need a screwdriver, a pencil and some patience.',
  },
  {
    id: 'ep-book', source: 'src-repairs', h: 215, n: 111, len: '15:40', read: true,
    title: 'Mending a book that has been loved',
    summary: 'A loose page, a cracked hinge and the glue you should not use.',
    chapters: [['0:00', 'What broke'], ['5:10', 'Paste, not tape'], ['11:20', 'Under weights overnight']],
    links: 'Use wheat paste. Please not tape.',
  },
]

/** The transcript of the newest Slow Water episode: [time, who says it]. */
const TRANSCRIPT = [
  ['0:00', 'It is a few minutes before seven, and the ferry is sitting on the mud. Nobody on the quay seems worried.'],
  ['1:25', 'This is Slow Water. I’m Beatriz, and this week I wanted to spend a morning with a boat that cannot leave when it likes.'],
  ['3:10', 'The skipper is called Lurdes. She has a flask, a wool hat and twenty years on this crossing.'],
  ['5:40', '“People ask me what time we go,” she says. “I tell them: after the water comes.”'],
  ['7:45', 'She points at the steps under the quay. When the second one is covered, there is enough depth over the bar.'],
  ['12:20', 'The fog morning is the one she talks about most. She could not see the far side, so she steered by the sound of the bakery’s shutter.'],
  ['16:05', 'I asked whether she would like a deeper channel. She thought about it for a long time, and then the second step went under.'],
  ['17:50', 'That’s all from the water this week. Thank you for listening.'],
]

/** The same episode written up as an article, when somebody asks for it. */
const TELLING = [
  'The ferry on this crossing leaves when the water lets it. At low tide it sits on the mud, and the quay waits without fuss.',
  'Lurdes has steered it for twenty years. She reads the depth from the steps under the quay: once the second one is covered, there is enough water over the bar.',
  'On a fog morning she once crossed by the sound of the bakery’s shutter. Asked about a deeper channel, she thinks for a long while, and the tide arrives first.',
]

// ── What was read and heard, and what comes next ─────────────────────────
// [story id or a title no longer in the Feed, source name, hours ago, more]

const HISTORY = [
  { id: 'gone-gray', title: 'Mixing a warm gray without black', from: 'The Workbench Review', h: 1.2, done: true },
  { id: 'st-azulejo', h: 9.5, done: true },
  { id: 'ep-door', h: 14, done: true },
  { id: 'st-tide', h: 12, progress: 0.55 },
  { id: 'st-price', h: 34, progress: 0.3 },
  { id: 'ep-lamps', h: 38, progress: 0.42 },
  { id: 'st-desk', h: 60, done: true },
  { id: 'ep-night', h: 63, done: true },
  { id: 'st-paper', h: 84, done: true },
  { id: 'ep-soup', h: 108, done: true },
  { id: 'gone-gouache', title: 'Gouache that does not crack', from: 'The Workbench Review', h: 132, done: true },
  { id: 'gone-maps', title: 'Why old maps are wrong on purpose', from: 'The Harbour Review', h: 140, done: true },
  { id: 'ep-book', h: 160, done: true },
  { id: 'gone-invoice', title: 'Writing an invoice people pay', from: 'Maker Weekly', h: 205, done: true },
  { id: 'gone-winter', title: 'A winter swimmer explains herself', from: 'The Harbour Review', h: 250, done: true },
  { id: 'gone-oven', title: 'One oven, two loaves', from: 'The Long Table', h: 290, mode: 'listen', done: true },
]

const UP_NEXT = [
  ['ep-ferry', 'show'],
  ['ep-bread', 'person'],
  ['st-sleep', 'person'],
  ['st-inks', 'recommended'],
]

const CRITERIA = [
  { id: 'print', text: 'About printing, paper or color', weight: 2 },
  { id: 'books', text: 'About drawing or making picture books', weight: 2 },
  { id: 'studio', text: 'Helps run a one-person studio', weight: 2 },
  { id: 'sea', text: 'About harbors, boats or lights', weight: 1 },
  { id: 'rest', text: 'About sleep or running', weight: 1 },
  { id: 'gossip', text: 'Mostly gossip or celebrity news', weight: -3 },
]

/** What the judge made of the unread: [score, the criteria it met]. */
const RANKED = {
  'st-inks': [0.86, ['print', 'books']],
  'st-spine': [0.78, ['books', 'print']],
  'st-no': [0.72, ['studio']],
  'st-sleep': [0.64, ['rest']],
  'st-keeper': [0.6, ['sea', 'books']],
  'st-stall': [0.5, ['studio']],
  'st-hands': [0.44, ['books']],
  'st-tide': [0.4, ['sea']],
  'st-seven': [0.12, []],
}

const SUGGESTIONS = [{ id: 'sg-presses', text: 'About small presses and how books get made', weight: 2, because: 'You finished 3 pieces like this' }]

const DIRECTORY = [
  ['1450001', 'Slow Water', 'Beatriz Lourenço', 'slowwater.example', 1324, 24],
  ['1450002', 'The Long Table', 'Jonah Ellery', 'longtable.example', 1324, 58],
  ['1450003', 'Small Repairs', 'Mira and Dot', 'smallrepairs.example', 1304, 112],
  ['1450104', 'The Night Shore', 'Sol Ribeiro', 'nightshore.example', 1301, 36],
  ['1450105', 'The Paper Room', 'Hana Ito', 'paperroom.example', 1301, 71],
  ['1450106', 'Easy Miles', 'Kofi Mensah', 'easymiles.example', 1512, 90],
]

const FEEDS = [
  ['harbourreview.example', 'The Harbour Review', 'Long reads from the water’s edge, a few each week.', 18400],
  ['workbench.example', 'The Workbench Review', 'Paper, ink, tools and how they behave.', 9020],
  ['makerweekly.example', 'Maker Weekly', 'For people who sell what they make.', 12750],
  ['tidewatch.example', 'Tidewatch', 'Notes from the people who keep harbors, lights and tide gauges.', 2150],
  ['deskset.example', 'Desk Set', 'What people keep on their desks, and why it is there.', 5730],
]

/** The morning brief, as the player says it. */
const BRIEF = [
  'Good morning, Sam. The cover is due Thursday at noon, and this morning is clear until one.',
  'Petra’s team picked cover B, the girl with the lantern.',
  'Marcus needs a yes or a no about the market stall by tonight.',
  'You have lunch with Tom at one, and a call with Yuki at four.',
  'It will rain until lunch, so take a coat to the café. Have a good day.',
]

// ── The glue ─────────────────────────────────────────────────────────────

const ms = (clock) => clock.split(':').reduce((n, part) => n * 60 + Number(part), 0) * 1000

// A function declared in the module can be given a new body from its end,
// which is how the generated text of the demo is replaced below.
const feed = () => `
;(() => {
  const D = ${JSON.stringify({ SOURCES, STORIES, EPISODES, TRANSCRIPT, TELLING, HISTORY, UP_NEXT, CRITERIA, RANKED, SUGGESTIONS, DIRECTORY, FEEDS, SCENE })};
  const ms = ${ms.toString()};
  const esc = escapeHtml;
  const byId = Object.fromEntries([...D.STORIES, ...D.EPISODES].map((s) => [s.id, s]));
  const hostOfSource = (id) => D.SOURCES.find((s) => s.id === id).siteUrl ?? '';

  sources.length = 0; fetched.clear(); stories.length = 0; bodies.clear(); bodyOrigins.clear(); summaries.clear(); abouts.clear();
  consumptions.clear(); episodeFiles.clear(); fetching.clear(); workQueue.length = 0; queue.length = 0; unranked = [];
  for (const k of Object.keys(FRESH)) delete FRESH[k];
  D.SOURCES.forEach((s, i) => {
    sources.push(source({ ...s, sortOrder: i }));
    fetched.set(s.id, { lastOk: ago(0.5), lastError: null, nextAt: ago(-0.5) });
  });

  const figure = (s) => s.scene ? '<figure><img src="' + D.SCENE[s.scene] + '" alt="" width="640" height="320"></figure>' : '';
  articleBody = (item) => figure(byId[item.id] ?? {}) + (byId[item.id]?.p ?? [item.summary]).map((p) => '<p>' + esc(p) + '</p>').join('');
  showNotes = (item) => {
    const e = byId[item.id];
    return '<p>' + esc(item.summary) + '</p><h3>In this episode</h3><ul>' + e.chapters.map(([at, t]) => '<li>' + at + ' ' + esc(t) + '</li>').join('') + '</ul><p>' + esc(e.links) + '</p>';
  };

  for (const s of D.STORIES) {
    const host = hostOfSource(s.source);
    stories.push(story({
      id: s.id, sourceId: s.source, title: s.title, summary: s.summary, author: s.author ?? '', publishedAt: ago(s.h),
      url: host ? host + '/' + s.id.slice(3) : '', mailMessage: s.mail ?? null, read: !!s.read, saved: !!s.saved, hasBody: true,
    }));
  }
  for (const e of D.EPISODES) {
    const length = ms(e.len);
    stories.push(story({
      id: e.id, sourceId: e.source, title: e.title, summary: e.summary, author: D.SOURCES.find((s) => s.id === e.source).podcast.author,
      publishedAt: ago(e.h), url: hostOfSource(e.source) + '/' + e.n, read: !!e.read, hasBody: true,
      media: enclosure({ url: hostOfSource(e.source) + '/' + e.n + '.mp3', length: length * 8, durationMs: length, episode: e.n }),
      ...(e.downloaded ? { files: { media: episodeFileOf(e.id) } } : {}),
      topics: { topics: e.chapters.map(([at, title]) => ({ startMs: ms(at), title })), ads: [], origin: 'chapters', from: episodeFileOf(e.id), madeAt: ago(e.h) },
    }));
    if (e.downloaded) episodeFiles.set(episodeFileOf(e.id), { durationMs: length });
  }
  for (const s of stories) bodies.set(s.id, s.media ? showNotes(s) : articleBody(s));
  for (const s of D.STORIES) if (s.audio) {
    find(s.id).files = { audio: audioFileOf(s.id) };
    episodeFiles.set(audioFileOf(s.id), { durationMs: audioLength(find(s.id)) });
  }

  SPOKEN.length = 0; SPOKEN.push(...D.TRANSCRIPT.map((l) => l[1]));
  spokenText = (title, durationMs, byline) => ['# ' + title, '', '_' + byline + '_', '', ...D.TRANSCRIPT.flatMap(([at, t]) => [clockMark(ms(at)) + ' ' + t, ''])].join('\\n');
  transcriptHtml = () => D.TRANSCRIPT.map(([at, t]) => '<p><strong>' + clockMark(ms(at)) + '</strong> ' + esc(t) + '</p>').join('');
  tellingOf = (s) => '<p><strong>' + esc(s.summary) + '</strong></p>' + (s.id === 'ep-ferry' ? D.TELLING : [s.summary]).map((p) => '<p>' + esc(p) + '</p>').join('');
  summaryOf = (s) => {
    const points = byId[s.id]?.points ?? [s.summary];
    return {
      html: '<ul>' + points.map((p) => '<li>' + esc(p) + '</li>').join('') + '</ul>',
      markdown: ['# ' + s.title, '', ...points.map((p) => '- ' + p), ''].join('\\n'),
    };
  };
  // Three articles come already summarized, and one episode written down.
  ensureSeeded = () => {
    if (seeded) return;
    seeded = true;
    const s = find('ep-ferry');
    s.files = { ...s.files, transcript: writeStoryTranscript(s).id };
    for (const id of ['st-sleep', 'st-inks', 'st-no']) finishWork({ kind: 'summary', storyId: id });
    seedHistory();
  };
  seedHistory = () => {
    for (const r of D.HISTORY) {
      const s = stories.find((x) => x.id === r.id);
      const at = ago(r.h);
      const length = s?.media?.durationMs ?? null;
      const mode = r.mode ?? (s?.media ? 'listen' : 'read');
      const progress = r.done ? 1 : r.progress;
      seedConsumption({ type: 'story', id: r.id }, s?.title ?? r.title, s ? sources.find((x) => x.id === s.sourceId).title : r.from, mode, {
        firstAt: at, lastAt: at, progress, finished: !!r.done, ...(r.done ? { finishedAt: at } : {}), url: s?.url ?? '',
        ...(length ? { durationMs: length, positionMs: Math.round(length * progress), heard: [{ startMs: 0, endMs: Math.round(length * progress) }] } : {}),
        ...(s?.files?.media ? { mediaFile: s.files.media } : {}),
      });
    }
    // Sam's ebook of the Letters, if Files has it.
    const book = mockCatalogFile('file-letters');
    if (book) seedConsumption({ type: 'file', id: book.id }, book.name, 'Files', 'read', { firstAt: ago(96), lastAt: ago(31), progress: 0.28, page: 62, pages: 220 });
  };
  ensureQueue = () => {
    if (queueSeeded) return;
    queueSeeded = true;
    for (const [id, by] of D.UP_NEXT) queue.push(makeEntry({ type: 'story', id }, by));
    renumber();
  };
  // Nothing new arrives on a refresh: the demo's next story would be filler.
  refreshOne = (src) => ({ sourceId: src.id, inserted: 0, notModified: true, error: null });

  Object.assign(settings.ranking, { criteria: D.CRITERIA });
  settings.suggestions = D.SUGGESTIONS; settings.declined = []; settings.leans = [];
  scoreOf = (s) => D.RANKED[s.id]?.[0] ?? 0.05;
  reasonsOf = (s) => (D.RANKED[s.id]?.[1] ?? []).map((id) => D.CRITERIA.find((c) => c.id === id).text);
  affinityOf = (id) => id === 'src-water' ? { value: 0.4, reason: 'You finish most of Slow Water' } : { value: 0, reason: null };

  SHOWS.length = 0;
  SHOWS.push(...D.DIRECTORY.map(([id, title, author, host, genre, episodes]) => ({ id, title, author, feed: 'https://' + host + '/feed.xml', genre, episodes })));
  FEEDS.length = 0;
  FEEDS.push(...D.FEEDS.map(([host, title, description, subscribers]) => ({ feedUrl: 'https://' + host + '/feed.xml', title, siteUrl: 'https://' + host, description, subscribers, icon: '' })));
  const covers = [D.SCENE.harbor, D.SCENE.stall, D.SCENE.bench, D.SCENE.night, D.SCENE.books, D.SCENE.tiles, D.SCENE.lantern];
  artwork = (title) => covers[hashOf(title) % covers.length];
  NEWSLETTERS.length = 0;
  NEWSLETTERS.push(
    { email: 'hello@morning-sketch.example.com', name: 'The Morning Sketch', messages: 31 },
    { email: 'daily@shortlist.example.com', name: 'The Short List', messages: 22 },
    { email: 'newsletter@harbour.example.com', name: 'The Harbour Review', messages: 12 },
  );
})();
`

/** What the player reads for an article, sentence by sentence. */
const listen = () => `
;(() => {
  const said = ${JSON.stringify(Object.fromEntries(STORIES.map((s) => [s.id, [s.title + '.', ...s.p.flatMap((p) => p.match(/[^.?!]+[.?!]+[”’]?/g) ?? [p]).map((t) => t.trim())]])))};
  const was = sentencesFor;
  sentencesFor = (source) => (source.type === 'story' && said[source.storyId]) || was(source);
  DAILY_BRIEF.length = 0;
  DAILY_BRIEF.push(...${JSON.stringify(BRIEF)});
})();
`

/** This part of Sam's life, as `index.mjs` gathers it. */
export const part = (o = {}) => ({ append: { 'mock-feed.ts': feed(), 'mock-listen.ts': listen() }, answers: {}, rewrites: [] })

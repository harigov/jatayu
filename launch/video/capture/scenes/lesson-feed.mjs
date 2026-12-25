// What the lesson on the Feed (lessons/feed.mjs) stages of its own, over Sam's
// Monday in capture/sam/: a Feed that has been let go. Two hundred things are
// unread and three were read, the topics say nothing about printing, and the
// daily podcast is off.

const S = JSON.stringify

/** What nobody got to, over the stories Sam's Feed really holds. */
const BEHIND = {
  'src-harbour': 38, 'src-workbench': 21, 'src-maker': 54, 'src-water': 3, 'src-table': 6, 'src-repairs': 9, 'src-sketch': 17, 'src-short': 32,
}
/** The three that were read, and one episode, out of all of that. */
const READ = ['gone-gray', 'st-azulejo', 'ep-door', 'st-desk']

const story = (id, source, h, author, title, summary, p) => ({ id, source, h, author, title, summary, p })

/** The two that shout loudest before the topics are taught. */
const GADGETS = [
  story('st-gadgets', 'src-maker', 2.2, 'Owen Park', 'Eleven desk gadgets under fifty euros',
    'A mug that stays warm, a tray that charges things, and nine more for the desk.',
    ['We asked readers what they had bought for the desk this year and would buy again. Eleven things came up more than once.']),
  story('st-lamp', 'src-workbench', 3.4, 'Mira Lund', 'A week with a lamp that needs an app',
    'It learns when you sit down. It also wants to know your birthday.',
    ['The lamp took four minutes to unpack and forty to set up. On the third day it learned when I sit down.']),
]

/** What the source followed on camera has to say. */
const TIDEWATCH = [
  story('st-gauge', 'src-tidewatch', 6, 'Ines Falk', 'The night the tide gauge went quiet',
    'Two keepers, one flashlight and a crab that had moved in.',
    ['At twenty to three the line on the screen went flat. The sea had not.']),
  story('st-lens', 'src-tidewatch', 30, 'Per Nyberg', 'Moving a lighthouse lens by rowing boat',
    'Eleven crates, a flat calm, and nobody may sneeze.',
    ['The lens came down in eleven crates, each one numbered, each one packed in wool.']),
  story('st-table', 'src-tidewatch', 74, 'Ines Falk', 'How to read a tide table',
    'Four numbers a day, and the one that matters if you have a boat.',
    ['There are four numbers for each day: two high waters and two low ones.']),
]

const CRITERIA = [
  { id: 'books', text: 'Drawing and making picture books', weight: 2 },
  { id: 'studio', text: 'Running a one-person studio', weight: 2 },
  { id: 'sea', text: 'Harbors, boats and lights', weight: 1 },
]
/** [score, the topics it met], before the two topics are added and after.
 *  'print' is the one typed on camera. */
const BEFORE = {
  'st-gadgets': [0.82, ['studio']], 'st-lamp': [0.76, ['studio']], 'st-stall': [0.7, ['studio']], 'st-no': [0.66, ['studio']],
  'st-spine': [0.5, ['books']], 'st-keeper': [0.42, ['sea']], 'st-price': [0.4, ['studio']], 'st-hands': [0.36, ['books']],
  'st-inks': [0.3, ['books']], 'st-gauge': [0.28, ['sea']], 'st-lens': [0.26, ['sea']], 'st-tide': [0.24, ['sea']], 'st-table': [0.2, ['sea']],
}
const AFTER = {
  ...BEFORE,
  'st-inks': [0.94, ['print', 'books']], 'st-price': [0.84, ['print', 'studio']], 'st-spine': [0.78, ['books', 'print']],
  'st-gadgets': [-0.6, []], 'st-lamp': [-0.7, []],
}

const POINTS = ['Let the dark ink carry the drawing.', 'Overlap two inks, and you get a third.', 'Test on real paper.']

const FEED = `
;(() => {
  const L = ${S({ BEHIND, READ, GADGETS, TIDEWATCH, CRITERIA, BEFORE, AFTER, POINTS })};
  const put = (s, host) => {
    stories.push(story({ id: s.id, sourceId: s.source, title: s.title, summary: s.summary, author: s.author, publishedAt: ago(s.h), url: host + '/' + s.id.slice(3), hasBody: true }));
    bodies.set(s.id, s.p.map((p) => '<p>' + escapeHtml(p) + '</p>').join(''));
  };
  // Every address on example.com, as the people's are.
  for (const s of sources) if (s.siteUrl) s.siteUrl = s.siteUrl.replace(/\\.example$/, '.example.com');
  for (const s of stories) if (s.url) s.url = s.url.replace(/\\.example(?=[/]|$)/, '.example.com');
  for (const s of L.GADGETS) put(s, sources.find((x) => x.id === s.source).siteUrl);
  // "Printing with fewer inks" is a long read here: its own paragraphs again,
  // below what the window shows.
  const inks = bodies.get('st-inks');
  bodies.set('st-inks', inks + inks.replace(/<figure>.*?<\\/figure>/, '').repeat(7));

  const add = mockAddNewsSource;
  mockAddNewsSource = (input) => {
    const made = add(input);
    if (/tidewatch/.test(input.url ?? '')) {
      const kept = sources.find((s) => s.id === made.id);
      kept.id = made.id = 'src-tidewatch';
      fetched.set(kept.id, { lastOk: ago(0), lastError: null, nextAt: ago(-0.5) });
      for (const s of L.TIDEWATCH) put(s, 'https://tidewatch.example.com');
    }
    return made;
  };
  const fetch = refreshOne;
  refreshOne = (src) => (src.id === 'src-tidewatch' ? { sourceId: src.id, inserted: 3, notModified: false, error: null } : fetch(src));
  const list = mockListNewsSources;
  mockListNewsSources = () => list().map((s) => ({ ...s, unread: s.unread + (L.BEHIND[s.source.id] ?? 0), total: s.total + (L.BEHIND[s.source.id] ?? 0) }));

  // Three things read in two weeks, and nothing left halfway.
  const seed = seedHistory;
  seedHistory = () => {
    seed();
    for (const k of [...consumptions.keys()]) if (!L.READ.some((id) => k === 'story:' + id)) consumptions.delete(k);
  };
  mockInProgress = () => [];
  ensureQueue = () => {
    if (queueSeeded) return;
    queueSeeded = true;
    for (const [id, by] of [['st-sleep', 'person'], ['ep-bread', 'person'], ['ep-ferry', 'show'], ['st-keeper', 'person'], ['ep-lamps', 'person']]) queue.push(makeEntry({ type: 'story', id }, by));
    renumber();
  };

  Object.assign(settings.ranking, { criteria: L.CRITERIA });
  // Four things finished are too few to suggest a topic from (MIN_LIKED in
  // crates/jatayu-service/src/news/suggest.rs).
  settings.suggestions = [];
  const met = (s) => {
    const c = settings.ranking.criteria;
    return (c.some((x) => /print/i.test(x.text)) && c.some((x) => /gadget/i.test(x.text)) ? L.AFTER : L.BEFORE)[s.id] ?? [0.1, []];
  };
  scoreOf = (s) => met(s)[0];
  reasonsOf = (s) => met(s)[1].map((id) => settings.ranking.criteria.find((c) => (id === 'print' ? /^print/i.test(c.text) : c.id === id))?.text).filter(Boolean);
  interestOf = (s, ranked) => ({ id: s.id, score: scoreOf(s), reasons: ranked ? reasonsOf(s) : [], ranked });
  // One line each: they are read from across a room, under a key.
  const short = summaryOf;
  summaryOf = (s) => {
    if (s.id !== 'st-inks') return short(s);
    return { html: '<ul>' + L.POINTS.map((p) => '<li>' + escapeHtml(p) + '</li>').join('') + '</ul>', markdown: ['# ' + s.title, '', ...L.POINTS.map((p) => '- ' + p), ''].join('\\n') };
  };
  // The model has been through all of them by the time anybody looks.
  const recommended = mockRecommended;
  mockRecommended = (limit) => { unranked = []; return recommended(limit); };

  // Tuesday, seven in the morning: what was made at six is first in the queue
  // (crates/jatayu-service/src/scheduler/announce.rs, QueuePlace::Next).
  const DAILY = 'file-daily-podcast';
  const item = itemOf;
  itemOf = (entry) => entry.what.id === DAILY ? { ...item(entry), play: { fileId: DAILY, kind: 'audio', durationMs: entry.durationMs, startMs: null } } : item(entry);
  window.__jlFeed = {
    morning() {
      const length = 14 * 60000 + 48000;
      episodeFiles.set(DAILY, { durationMs: length });
      queue.unshift({ id: nextId('queue'), what: { type: 'file', id: DAILY }, title: '2026-12-08 Daily podcast', source: 'Daily', mode: 'listen', durationMs: length, addedBy: 'daily', addedAt: new Date(Date.now() - 56 * 60000).toISOString(), sortOrder: 0 });
      renumber();
    },
  };
})();
`

export const OPEN = {
  section: 'feed',
  // Two things Sam has set on this computer: a chat wide enough to be looked
  // at by itself, and stories in slightly smaller type.
  init: `try {
    localStorage.setItem('jatayu:assistant-width', '560')
    localStorage.setItem('jatayu.feed.reading', JSON.stringify({ font: 'sans', size: 16, spacing: 'tight', width: 'medium', page: 'app' }))
  } catch {}`,
  answers: {
    discover_feeds: `async (a, was) => /tidewatch/.test(a.url) ? [{ url: 'https://tidewatch.example.com/feed.xml', title: 'Tidewatch' }] : was()`,
  },
  append: {
    'mock-feed.ts': FEED,
    // Off, and never made: the lesson turns it on.
    'mock-routines.ts': `
;(() => {
  const daily = routines.find((r) => r.id === 'ro-brief-podcast')
  daily.enabled = false
  delete daily.lastRunAt
  for (let i = runs.length - 1; i >= 0; i--) if (runs[i].routineId === daily.id) runs.splice(i, 1)
})()
`,
    // A spoken conversation that says what the lesson has it say:
    // __jlTalk(event) is what the session would have reported.
    'mock-voice.ts': `
;mockVoiceStart = async (_id, onScreen, onEvent) => {
  session = { onEvent, timers: new Set(), muted: false, onScreen }
  window.__jlTalk = onEvent
  onEvent({ type: 'state', state: 'listening' })
}
`,
  },
}

/** What is asked of the episode, what it leaves in Notes, and what comes back
 *  from its transcript (capture/sam/feed.mjs, 7:45). A note of its own: one
 *  that is there already is only rewritten after a card, once the words of a
 *  show are in the conversation, and never when it has a picture in it. */
export const ASKS = 'How does she know when to cross? Make a note of it.'
export const NOTED = 'created note When the ferry can cross'
export const TOLD = 'She watches the steps under the quay. Once the second step is covered, there’s enough water to cross. I’ve put it in a note.'

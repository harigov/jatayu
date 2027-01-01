// The records and small helpers the mock shares: what more than one domain
// reads or writes. A domain keeps what is only its own in its own file.
// This file imports no domain.

import type {
  AccountView,
  BlockKind,
  CalendarEvent,
  CalendarInfo,
  Goal,
  GoalStatus,
  Item,
  Kind,
  KindInfo,
  LogEntry,
  Purpose,
  SearchResult,
  Entry,
  EntryPlan,
  Period,
  Note,
  Routine,
  RoutineRun,
  Journal,
  Project,
  Task,
  TimeBlock,
  Tracker,
  TrackerKind,
  AgentSettings,
  Conversation,
  DecisionConfig,
  LLMConfig,
  Memory,
  ModelSettings,
  ModelSettingsView,
  Skill,
  LibrarySkillEntry,
} from '../types'
import { VaultError } from '../types'
import { addDays, addMonths } from '../time'
import { periodStart } from '../goals/plans'
import { sitesCover } from '../assistant/agent'
import { imageEndpointOf, speechEndpointOf, voiceEndpointOf } from '../accounts/accounts'
import { mockFreshVault } from './mock-setup'
import { mockModelPlace } from './mock-model-place'
import { MOCK_SECTIONS, mockBrief, mockBriefRoutine, mockBriefRun } from './mock-brief'

export function str(v: unknown, fallback = ''): string {
  return typeof v === 'string' ? v : fallback
}

/** The same narrowing as `str`, for the batch mail commands' own
 *  `threads: ThreadId[]` -- everything from `mark_read` to `snooze` takes a
 *  list rather than a single id, per `crates/jatayu-service/src/domains
 *  /mail.rs`. */
export function strArray(v: unknown): string[] {
  return Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string') : []
}

export function iso(daysAgo: number): string {
  const d = new Date()
  d.setDate(d.getDate() - daysAgo)
  return d.toISOString()
}

export function day(daysAgo: number): string {
  // Local, not `toISOString()`: that is UTC, so an evening west of Greenwich
  // would stamp today's entry with tomorrow's date.
  const d = new Date()
  d.setDate(d.getDate() - daysAgo)
  const p = (n: number) => String(n).padStart(2, '0')
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`
}

/** One paragraph a line. A line that is an address is a link, as the editor
 *  makes of one. */
export function para(...lines: string[]) {
  return lines.map((text) => ({
    type: 'paragraph',
    content: text
      ? [
          /^https:\S+$/.test(text)
            ? { type: 'text', text, marks: [{ type: 'link', attrs: { href: text } }] }
            : { type: 'text', text },
        ]
      : [],
  }))
}

function tracker(
  id: string,
  name: string,
  kind: TrackerKind,
  icon: string,
  color: string,
  rest: Partial<Tracker> = {},
): Tracker {
  return {
    id,
    name,
    kind,
    icon,
    color,
    unit: '',
    defaultValue: 1,
    scaleMax: 10,
    onCalendar: false,
    archived: false,
    sortOrder: 0,
    createdAt: iso(400),
    updatedAt: iso(400),
    ...rest,
  }
}

export function verbs(wishlist: string, active: string, done: string, log: string) {
  return { wishlist, active, done, log }
}

function field(
  key: string,
  label: string,
  fieldType: Kind['fields'][number]['fieldType'],
  suggestions: string[] = [],
) {
  return { key, label, fieldType, placeholder: '', suggestions }
}

export const kinds: KindInfo[] = [
  {
    id: 'k-book',
    slug: 'book',
    name: 'Books',
    singular: 'Book',
    icon: '\u{1f4d9}',
    color: '#b4530f',
    verbs: verbs('To read', 'Reading', 'Read', 'read'),
    fields: [
      field('author', 'Author', 'text'),
      field('pages', 'Pages', 'number'),
      field('publisher', 'Publisher', 'text'),
      field('isbn', 'ISBN', 'text'),
    ],
    source: 'openLibrary',
    progressUnit: 'page',
    sortOrder: 0,
    builtin: true,
    visible: true,
    revision: 1,
    createdAt: iso(300),
    updatedAt: iso(300),
    items: 0,
    open: 0,
  },
  {
    id: 'k-film',
    slug: 'film',
    name: 'Movies',
    singular: 'Movie',
    icon: '\u{1f3ac}',
    color: '#0f766e',
    verbs: verbs('To watch', 'Watching', 'Watched', 'watched'),
    fields: [field('director', 'Director', 'text'), field('runtime', 'Runtime (min)', 'number')],
    source: 'itunes',
    progressUnit: 'minute',
    sortOrder: 1,
    builtin: true,
    visible: true,
    revision: 1,
    createdAt: iso(300),
    updatedAt: iso(300),
    items: 0,
    open: 0,
  },
  {
    id: 'k-game',
    slug: 'game',
    name: 'Games',
    singular: 'Game',
    icon: '\u{1f3ae}',
    color: '#7c3aed',
    verbs: verbs('To play', 'Playing', 'Played', 'played'),
    fields: [field('developer', 'Developer', 'text'), field('platform', 'Platform', 'text')],
    source: 'wikipedia',
    progressUnit: 'hour',
    sortOrder: 2,
    builtin: true,
    visible: true,
    revision: 1,
    createdAt: iso(300),
    updatedAt: iso(300),
    items: 0,
    open: 0,
  },
  {
    id: 'k-music',
    slug: 'music',
    name: 'Music',
    singular: 'Album',
    icon: '\u{1f3b5}',
    color: '#b91c5c',
    verbs: verbs('To hear', 'Listening', 'Heard', 'listened to'),
    fields: [field('artist', 'Artist', 'text'), field('label', 'Label', 'text')],
    source: 'itunes',
    progressUnit: '',
    sortOrder: 3,
    builtin: true,
    visible: true,
    revision: 1,
    createdAt: iso(300),
    updatedAt: iso(300),
    items: 0,
    open: 0,
  },
  {
    id: 'k-restaurant',
    slug: 'restaurant',
    name: 'Restaurants',
    singular: 'Restaurant',
    icon: '\u{1f37d}\u{fe0f}',
    color: '#1d4ed8',
    verbs: verbs('To try', 'Booked', 'Been', 'ate at'),
    fields: [
      field('cuisine', 'Cuisine', 'text'),
      field('address', 'Address', 'multiline'),
      field('url', 'Website', 'url'),
    ],
    source: 'nominatim',
    progressUnit: '',
    sortOrder: 4,
    builtin: true,
    visible: true,
    revision: 1,
    createdAt: iso(300),
    updatedAt: iso(300),
    items: 0,
    open: 0,
  },
  {
    id: 'k-recipe',
    slug: 'recipe',
    name: 'Recipes',
    singular: 'Recipe',
    icon: '\u{1f957}',
    color: '#4d7c0f',
    verbs: verbs('To cook', 'Cooking', 'Cooked', 'cooked'),
    fields: [
      field('course', 'Course', 'text', ['Main', 'Side', 'Dessert', 'Baking']),
      field('cuisine', 'Cuisine', 'text'),
      field('serves', 'Serves', 'number'),
      field('time', 'Time (min)', 'number'),
      field('source', 'From', 'text'),
      field('url', 'Address', 'url'),
      { ...field('ingredients', 'Ingredients', 'list'), placeholder: '200g spaghetti\n2 eggs' },
      { ...field('method', 'Method', 'list'), placeholder: 'One step to a line' },
    ],
    source: 'web',
    progressUnit: '',
    sortOrder: 5,
    builtin: true,
    visible: true,
    revision: 2,
    createdAt: iso(300),
    updatedAt: iso(300),
    items: 0,
    open: 0,
  },
  {
    id: 'k-drink',
    slug: 'drink',
    name: 'Drinks',
    singular: 'Drink',
    icon: '\u{1f379}',
    color: '#0e7490',
    verbs: verbs('To try', 'On hand', 'Tried', 'tried'),
    fields: [
      field('type', 'Type', 'text', ['Beer', 'Wine', 'Whiskey', 'Gin', 'Cocktail', 'Mocktail']),
      field('style', 'Style', 'text'),
      field('abv', 'ABV (%)', 'number'),
      field('origin', 'Origin', 'text'),
      { ...field('ingredients', 'Ingredients', 'list'), placeholder: '50ml gin\n25ml lemon juice' },
      { ...field('method', 'Method', 'list'), placeholder: 'One step to a line' },
    ],
    source: 'wikipedia',
    progressUnit: '',
    sortOrder: 6,
    builtin: true,
    visible: true,
    revision: 2,
    createdAt: iso(300),
    updatedAt: iso(300),
    items: 0,
    open: 0,
  },
  {
    id: 'k-place',
    slug: 'place',
    name: 'Places',
    singular: 'Place',
    icon: '\u{1f5fa}\u{fe0f}',
    color: '#7c3aed',
    verbs: verbs('To visit', 'Planning', 'Visited', 'visited'),
    fields: [
      field('type', 'Type', 'text', ['Beach', 'Hike', 'Museum', 'Park', 'Play area', 'Zoo']),
      field('country', 'Country', 'text'),
      field('address', 'Address', 'multiline'),
    ],
    source: 'nominatim',
    progressUnit: '',
    sortOrder: 7,
    builtin: true,
    visible: true,
    revision: 1,
    createdAt: iso(300),
    updatedAt: iso(300),
    items: 0,
    open: 0,
  },
  {
    id: 'k-contact',
    slug: 'contact',
    name: 'Contacts',
    singular: 'Contact',
    icon: '\u{1f464}',
    color: '#be185d',
    verbs: verbs('To meet', 'In touch', 'Met', 'met'),
    fields: [
      field('relationship', 'How you know them', 'text', ['Family', 'Friend', 'Colleague']),
      field('circle', 'Circle', 'text', ['Inner circle', 'Close', 'Occasional']),
      field('every_days', 'Or every (days)', 'number'),
      field('email', 'Email', 'text'),
      field('phone', 'Telephone', 'text'),
      field('birthday', 'Birthday', 'date'),
      field('aliases', 'Also known as', 'list'),
      field('celebrates', 'Celebrates', 'list'),
      field('key_dates', 'Dates to remember', 'list'),
    ],
    source: 'none',
    progressUnit: '',
    sortOrder: 8,
    builtin: true,
    visible: true,
    revision: 3,
    createdAt: iso(300),
    updatedAt: iso(300),
    items: 0,
    open: 0,
  },
]

export function seedItem(partial: Partial<Item> & { kindId: string; title: string }): Item {
  return {
    id: `i-${Math.random().toString(36).slice(2, 10)}`,
    subtitle: '',
    creator: '',
    year: null,
    status: 'wishlist',
    rating: null,
    external: [],
    cover: null,
    coverUrl: '',
    summary: '',
    notes: '',
    tags: [],
    facts: {},
    links: [],
    files: [],
    progress: null,
    favourite: false,
    startedOn: null,
    finishedOn: null,
    source: '',
    sortOrder: 0,
    createdAt: iso(30),
    updatedAt: iso(30),
    ...partial,
  }
}

export const items: Item[] = [
  seedItem({
    id: 'i-dune',
    kindId: 'k-book',
    title: 'Dune',
    creator: 'Frank Herbert',
    year: 1965,
    status: 'done',
    rating: 90,
    external: [{ source: 'Open Library', score: 84, count: 1204, url: 'https://openlibrary.org' }],
    cover: '1'.repeat(64),
    summary: 'A desert planet, the spice that comes from it, and the empire that wants it.',
    notes: 'Better than I remembered. The ecology holds up; the politics more so.',
    tags: ['sci-fi', 'reread'],
    facts: { author: 'Frank Herbert', pages: '412', publisher: 'Chilton Books' },
    progress: { position: 412, total: 412, unit: 'page' },
    favourite: true,
    startedOn: day(58),
    finishedOn: day(24),
    source: 'openLibrary',
    createdAt: iso(60),
  }),
  seedItem({
    id: 'i-pnin',
    kindId: 'k-book',
    title: 'Pnin',
    creator: 'Vladimir Nabokov',
    year: 1957,
    status: 'active',
    cover: '3'.repeat(64),
    facts: { author: 'Vladimir Nabokov', pages: '191' },
    progress: { position: 84, total: 191, unit: 'page' },
    startedOn: day(9),
    tags: ['novel'],
    createdAt: iso(12),
  }),
  seedItem({
    id: 'i-cloud',
    kindId: 'k-book',
    title: 'The Cloud Atlas',
    creator: 'David Mitchell',
    year: 2004,
    status: 'wishlist',
    createdAt: iso(3),
  }),
  seedItem({
    id: 'i-arrival',
    kindId: 'k-film',
    title: 'Arrival',
    creator: 'Denis Villeneuve',
    year: 2016,
    status: 'done',
    rating: 95,
    external: [{ source: 'iTunes', score: 88, count: 4310, url: 'https://itunes.apple.com' }],
    cover: '2'.repeat(64),
    summary: 'A linguist is asked to talk to something that does not experience time as we do.',
    facts: { director: 'Denis Villeneuve', runtime: '116' },
    finishedOn: day(140),
    startedOn: day(140),
    source: 'itunes',
    createdAt: iso(150),
  }),
  seedItem({
    id: 'i-past-lives',
    kindId: 'k-film',
    title: 'Past Lives',
    creator: 'Celine Song',
    year: 2023,
    status: 'wishlist',
    createdAt: iso(6),
  }),
  seedItem({
    id: 'i-outer-wilds',
    kindId: 'k-game',
    title: 'Outer Wilds',
    creator: 'Mobius Digital',
    year: 2019,
    status: 'active',
    cover: '4'.repeat(64),
    facts: { developer: 'Mobius Digital', platform: 'PC' },
    progress: { position: 11, total: null, unit: 'hour' },
    startedOn: day(16),
    createdAt: iso(20),
  }),
  seedItem({
    id: 'i-kob',
    kindId: 'k-music',
    title: 'Kind of Blue',
    creator: 'Miles Davis',
    year: 1959,
    status: 'done',
    rating: 100,
    cover: '5'.repeat(64),
    facts: { artist: 'Miles Davis', label: 'Columbia' },
    favourite: true,
    finishedOn: day(70),
    createdAt: iso(200),
  }),
  seedItem({
    id: 'i-somsaa',
    kindId: 'k-restaurant',
    title: 'Som Saa',
    status: 'done',
    rating: 85,
    facts: {
      cuisine: 'Thai',
      address: '43A Commercial Street, Spitalfields, London',
      url: 'https://somsaa.example',
    },
    notes: 'Go back for the fish. Book weeks ahead.',
    finishedOn: day(33),
    createdAt: iso(90),
  }),
  seedItem({
    id: 'i-tsuki',
    kindId: 'k-restaurant',
    title: 'Tsukiji-ya',
    status: 'wishlist',
    facts: { cuisine: 'Japanese' },
    createdAt: iso(2),
  }),
  seedItem({
    id: 'i-cacio',
    kindId: 'k-recipe',
    title: 'Cacio e pepe',
    status: 'done',
    rating: 90,
    summary: 'Pasta, pecorino and pepper, and nothing else to hide behind.',
    facts: {
      course: 'Main',
      cuisine: 'Italian',
      serves: '2',
      time: '20',
      source: 'A friend in Rome',
      ingredients: '200g spaghetti\n100g pecorino romano, finely grated\n2 tsp black peppercorns',
      method:
        'Toast the peppercorns in a dry pan, then crush them.\n' +
        'Cook the pasta in less water than usual and keep a mugful of it.\n' +
        'Off the heat, beat the cheese with a little of the water to a paste.\n' +
        'Toss the pasta through it with the pepper, loosening with more water.',
    },
    notes: 'Take the pan off the heat before the cheese goes in, or it seizes.',
    finishedOn: day(5),
    createdAt: iso(45),
  }),
  seedItem({
    id: 'i-negroni',
    kindId: 'k-drink',
    title: 'Negroni',
    status: 'done',
    rating: 90,
    favourite: true,
    facts: {
      type: 'Cocktail',
      style: 'Stirred',
      origin: 'Florence',
      ingredients: '25ml gin\n25ml Campari\n25ml sweet vermouth\nOrange peel',
      method:
        'Stir with ice for 30 seconds.\nStrain over one large cube.\nExpress the peel over the top.',
    },
    finishedOn: day(3),
    createdAt: iso(80),
  }),
  seedItem({
    id: 'i-lagavulin',
    kindId: 'k-drink',
    title: 'Lagavulin 16',
    creator: 'Lagavulin',
    status: 'active',
    rating: 85,
    facts: { type: 'Whiskey', style: 'Single malt', abv: '43', origin: 'Islay' },
    notes: 'Smoke first, then sweetness. A drop of water opens it up.',
    startedOn: day(20),
    createdAt: iso(25),
  }),
  seedItem({
    id: 'i-punk',
    kindId: 'k-drink',
    title: 'Pale Fire',
    creator: 'Cloudwater',
    status: 'wishlist',
    facts: { type: 'Beer', style: 'Pale ale', abv: '5.5', origin: 'Manchester' },
    createdAt: iso(4),
  }),
  seedItem({
    id: 'i-parkland',
    kindId: 'k-place',
    title: 'Parkland Walk',
    status: 'done',
    rating: 80,
    facts: { type: 'Hike', country: 'United Kingdom' },
    finishedOn: day(12),
    createdAt: iso(40),
  }),
  seedItem({
    id: 'i-soane',
    kindId: 'k-place',
    title: "Sir John Soane's Museum",
    status: 'wishlist',
    facts: { type: 'Museum', country: 'United Kingdom' },
    createdAt: iso(6),
  }),
  seedItem({
    id: 'i-ada',
    kindId: 'k-contact',
    title: 'Ada Byron',
    status: 'active',
    facts: { relationship: 'Friend', email: 'ada@example.com', circle: 'Inner circle' },
    notes: 'Owes me a book recommendation.',
    createdAt: iso(200),
  }),
  seedItem({
    id: 'i-rafa-k',
    kindId: 'k-contact',
    title: 'Rafa Kumar',
    status: 'active',
    facts: { relationship: 'Friend', circle: 'Close', phone: '+44 20 7946 0100' },
    createdAt: iso(200),
  }),
  seedItem({
    id: 'i-rafa-m',
    kindId: 'k-contact',
    title: 'Rafa Menon',
    status: 'active',
    facts: { relationship: 'Colleague', circle: 'Occasional' },
    createdAt: iso(200),
  }),
  seedItem({
    id: 'i-amma',
    kindId: 'k-contact',
    title: 'Lakshmi Iyer',
    status: 'active',
    facts: {
      relationship: 'Family',
      circle: 'Inner circle',
      aliases: 'Amma',
      celebrates: 'Diwali\nPongal',
    },
    createdAt: iso(200),
  }),
  seedItem({
    id: 'i-abandoned',
    kindId: 'k-book',
    title: 'Infinite Jest',
    creator: 'David Foster Wallace',
    year: 1996,
    status: 'abandoned',
    rating: 40,
    notes: 'Twice. Not this decade.',
    progress: { position: 210, total: 1079, unit: 'page' },
    startedOn: day(320),
    createdAt: iso(330),
  }),
]

export const logs: LogEntry[] = [
  {
    id: 'l-1',
    itemId: 'i-dune',
    event: 'started',
    date: day(58),
    tz: 'Europe/London',
    note: 'Picked it up again after fifteen years.',
    rating: null,
    position: null,
    minutes: null,
    createdAt: iso(58),
    updatedAt: iso(58),
  },
  {
    id: 'l-2',
    itemId: 'i-dune',
    event: 'progress',
    date: day(40),
    tz: 'Europe/London',
    note: '',
    rating: null,
    position: 240,
    minutes: null,
    createdAt: iso(40),
    updatedAt: iso(40),
  },
  {
    id: 'l-3',
    itemId: 'i-dune',
    event: 'finished',
    date: day(24),
    tz: 'Europe/London',
    note: 'Holds up.',
    rating: 90,
    position: 412,
    minutes: null,
    createdAt: iso(24),
    updatedAt: iso(24),
  },
  {
    id: 'l-4',
    itemId: 'i-arrival',
    event: 'finished',
    date: day(140),
    tz: 'Europe/London',
    note: '',
    rating: 95,
    position: null,
    minutes: 116,
    createdAt: iso(140),
    updatedAt: iso(140),
  },
  {
    id: 'l-5',
    itemId: 'i-somsaa',
    event: 'finished',
    date: day(33),
    tz: 'Europe/London',
    note: 'The fish.',
    rating: 85,
    position: null,
    minutes: null,
    createdAt: iso(33),
    updatedAt: iso(33),
  },
  {
    id: 'l-ada',
    itemId: 'i-ada',
    event: 'contact',
    date: day(26),
    tz: 'Europe/London',
    note: 'Her new flat, and the book she still owes me.',
    via: 'call',
    source: { type: 'entry', id: 'e-1' },
    createdAt: iso(26),
    updatedAt: iso(26),
  },
  {
    id: 'l-rafa-k',
    itemId: 'i-rafa-k',
    event: 'contact',
    date: day(12),
    tz: 'Europe/London',
    note: 'Coffee',
    via: 'inPerson',
    createdAt: iso(12),
    updatedAt: iso(12),
  },
  {
    id: 'l-amma',
    itemId: 'i-amma',
    event: 'contact',
    date: day(3),
    tz: 'Europe/London',
    note: '',
    via: 'video',
    createdAt: iso(3),
    updatedAt: iso(3),
  },
]

export function fakeResults(query: string, limit: number): SearchResult[] {
  const q = query.trim()
  if (!q) return []
  const shapes = [
    { suffix: '', creator: 'Frank Herbert', year: 1965, rating: 84 },
    { suffix: ' (Messiah)', creator: 'Frank Herbert', year: 1969, rating: 71 },
    { suffix: ': the annotated edition', creator: 'Various', year: 2019, rating: null },
    { suffix: ' — a life', creator: 'Anne Carson', year: 2011, rating: 66 },
  ]
  return shapes.slice(0, limit).map((shape, i) => ({
    title: `${q[0]!.toUpperCase()}${q.slice(1)}${shape.suffix}`,
    subtitle: '',
    creator: shape.creator,
    summary: `A plausible blurb for “${q}”, written by the mock backend so the panel has something to lay out.`,
    year: shape.year,
    url: `https://example.org/${encodeURIComponent(q)}/${i}`,
    // No image: nothing in a mock should reach the network either, and the
    // placeholder is what a real cover-less result looks like anyway.
    imageUrl: '',
    rating: shape.rating,
    ratingCount: shape.rating ? 1200 - i * 137 : null,
    facts: { author: shape.creator, pages: String(280 + i * 40) },
    source: 'openLibrary',
  }))
}

// The vault's trackers, out of the journals that used to hold them.
//
// None of them carries a target: what is asked of a tracker is on a goal
// (`Goal.targets`), as the migration leaves a vault. One tracker is measured
// three days a week by a goal, because a habits view drawn against five daily
// checks looks finished when it is not: three runs a week is the shape that
// actually needs the arithmetic.
//
// The last is measured: a point for every meeting, from `mock-measures.ts`.
//
// Some are derived: nobody records them, the backend works them out
// -- minutes of time filed under a goal, and books finished -- and they are
// what a goal's Targets section is made of.
export const trackers: Tracker[] = [
  tracker('t-walk', 'Walk the dog', 'check', 'paw', '#16a34a', {
    sortOrder: 0,
    purpose: { type: 'goal', id: 'g-walk' },
  }),
  tracker('t-vitd', 'Vitamin D', 'dose', 'tablet', '#f59e0b', {
    unit: 'iu',
    defaultValue: 1000,
    sortOrder: 1,
  }),
  tracker('t-head', 'Headache', 'scale', 'bolt', '#e11d48', {
    onCalendar: true,
    sortOrder: 2,
  }),
  tracker('t-run', 'Run', 'amount', 'run', '#0284c7', {
    unit: 'min',
    defaultValue: 30,
    onCalendar: true,
    sortOrder: 3,
    purpose: { type: 'goal', id: 'g-run' },
  }),
  tracker('t-read', 'Pages read', 'amount', 'book', '#4f46e5', {
    unit: 'pages',
    defaultValue: 20,
    sortOrder: 4,
    purpose: { type: 'goal', id: 'g-pages' },
  }),
  tracker('t-ship-time', 'Time on the rewrite', 'amount', 'clock', '#0284c7', {
    unit: 'min',
    sortOrder: 5,
    source: { type: 'time' },
    purpose: { type: 'goal', id: 'g-ship' },
  }),
  tracker('t-drink', 'Alcohol', 'check', 'dot', '#78716c', {
    sortOrder: 7,
    purpose: { type: 'goal', id: 'g-drink' },
  }),
  tracker('t-books', 'Books finished', 'amount', 'book', '#9333ea', {
    sortOrder: 6,
    source: { type: 'finished', kindId: 'k-book' },
    purpose: { type: 'goal', id: 'g-read' },
  }),
  tracker('t-marathon-km', 'Running from Health', 'amount', 'run', '#0284c7', {
    unit: 'km',
    sortOrder: 8,
    source: { type: 'workouts', activity: 'running', measure: 'kilometres' },
    purpose: { type: 'goal', id: 'g-marathon' },
  }),
  tracker('t-marathon-tasks', 'Marathon tasks finished', 'amount', 'check', '#0284c7', {
    sortOrder: 9,
    source: { type: 'tasksDone' },
    purpose: { type: 'goal', id: 'g-marathon' },
  }),
  tracker('t-evening', 'Family evening', 'scale', 'heart', '#db2777', {
    scaleMax: 5,
    sortOrder: 10,
    question: 'How was the evening with the kids, 0 to 5?',
    purpose: { type: 'goal', id: 'g-family' },
  }),
  tracker('t-pace', 'Speaking pace', 'amount', 'stopwatch', '#0284c7', {
    unit: 'wpm',
    sortOrder: 11,
    source: { type: 'measure', measure: 'meetings.pace', only: [] },
  }),
]

export const journals: Journal[] = [
  {
    id: 'j-daily',
    name: 'Daily',
    color: '#c2410c',
    icon: '\u{1f342}',
    description: 'The ordinary days',
    sortOrder: 0,
    shownTrackers: ['t-walk', 't-vitd', 't-head', 't-run', 't-read'],
    assistantLearns: true,
    // Today's page from the daily template, Sundays' from the weekly one --
    // see mock-templates.ts.
    templates: {
      default: 'tpl-daily',
      rules: [{ when: { kind: 'weekdays', days: [7] }, template: 'tpl-weekly' }],
    },
    createdAt: iso(400),
    updatedAt: iso(1),
  },
  {
    id: 'j-travel',
    name: 'Travel',
    color: '#0f766e',
    icon: '\u{2708}\u{fe0f}',
    description: 'Trips, trains and long walks',
    sortOrder: 1,
    shownTrackers: [],
    createdAt: iso(300),
    updatedAt: iso(9),
  },
  {
    id: 'j-notes',
    name: 'Reading',
    color: '#4338ca',
    icon: '\u{1f4d6}',
    description: 'Books and the thoughts they caused',
    sortOrder: 2,
    shownTrackers: [],
    createdAt: iso(200),
    updatedAt: iso(20),
  },
  // The assistant's own journal: what its routines left themselves, filed
  // under the day each note is about -- see `Journal.assistant`.
  {
    id: 'j-assistant',
    name: "Robin's journal",
    color: '#7c3aed',
    icon: '\u{2728}',
    description: 'Notes Jatayu leaves itself, filed under the day they’re about.',
    sortOrder: 3,
    shownTrackers: [],
    assistant: true,
    createdAt: iso(30),
    updatedAt: iso(1),
  },
  // The plans, theirs and the assistant's together -- see `Journal.plans`.
  {
    id: 'j-plans',
    name: 'Plans',
    color: '#b45309',
    icon: '\u{1f9ed}',
    description:
      'Your plans for the week, the month, the quarter and the year. You and Jatayu ' +
      'write them together, and it always reads them.',
    sortOrder: 4,
    shownTrackers: [],
    plans: true,
    createdAt: iso(30),
    updatedAt: iso(1),
  },
]

export const entries: Entry[] = [
  {
    id: 'e-1',
    journalId: 'j-daily',
    title: 'First frost',
    body: {
      type: 'doc',
      content: [
        ...para(
          'The grass was stiff underfoot this morning and the light came in low and orange across the field, the way it only does for about three weeks a year.',
        ),
        {
          type: 'media',
          attrs: {
            blob: 'c'.repeat(64),
            kind: 'image',
            mime: 'image/svg+xml',
            filename: 'frost.jpg',
            caption: 'The field at half past seven',
          },
        },
        ...para(
          'I stood at the gate longer than I meant to. There is a particular silence to a cold morning that I never manage to describe properly, and every year I try again.',
        ),
        {
          type: 'blockquote',
          content: para('Note to self: buy proper gloves before this gets serious.'),
        },
      ],
    },
    localDate: day(0),
    tz: 'Europe/London',
    createdAt: iso(0),
    updatedAt: iso(0),
    tags: ['winter', 'walking'],
    starred: true,
    attachments: [
      {
        blob: 'c'.repeat(64),
        kind: 'image',
        mime: 'image/svg+xml',
        filename: 'frost.jpg',
        byteLen: 2_400_000,
        width: 1200,
        height: 800,
        caption: 'The field at half past seven',
      },
    ],
  },
  {
    id: 'e-2',
    journalId: 'j-daily',
    title: 'A slow Sunday',
    body: {
      type: 'doc',
      content: [
        ...para(
          'Bread, coffee, and most of a book. Nothing happened, which was the entire point of it.',
        ),
        {
          type: 'bulletList',
          content: [
            {
              type: 'listItem',
              content: para('Finished the sourdough, finally got the crumb right'),
            },
            { type: 'listItem', content: para('Walked to the bridge and back') },
            { type: 'listItem', content: para('Did not open the laptop once') },
          ],
        },
      ],
    },
    localDate: day(1),
    tz: 'Europe/London',
    createdAt: iso(1),
    updatedAt: iso(1),
    tags: ['rest'],
    starred: false,
    attachments: [],
  },
  {
    id: 'e-3',
    journalId: 'j-travel',
    title: 'Arriving in Lisbon',
    body: {
      type: 'doc',
      content: [
        ...para(
          'The taxi driver took the long way along the river so I could see the bridge lit up. Worth every extra euro, and he knew it.',
        ),
        {
          type: 'media',
          attrs: {
            blob: 'a'.repeat(64),
            kind: 'image',
            mime: 'image/svg+xml',
            filename: 'harbour.jpg',
            caption: 'From the taxi window, somewhere near Belém',
          },
        },
        ...para(
          'The flat smells of woodsmoke and the window opens onto a courtyard where somebody was practising scales until about ten.',
        ),
      ],
    },
    localDate: day(8),
    tz: 'Europe/Lisbon',
    createdAt: iso(8),
    updatedAt: iso(7),
    tags: ['portugal', 'travel'],
    starred: true,
    location: {
      latitude: 38.7223,
      longitude: -9.1393,
      placeName: 'Alfama',
      locality: 'Lisbon',
      country: 'Portugal',
    },
    attachments: [
      {
        blob: 'a'.repeat(64),
        kind: 'image',
        mime: 'image/svg+xml',
        filename: 'harbour.jpg',
        byteLen: 3_100_000,
        width: 1200,
        height: 800,
        caption: 'From the taxi window, somewhere near Belém',
      },
    ],
  },
  {
    id: 'e-4',
    journalId: 'j-travel',
    title: 'The train to Porto',
    body: {
      type: 'doc',
      content: [
        ...para('Three hours of eucalyptus and red roofs.'),
        {
          type: 'media',
          attrs: {
            blob: 'b'.repeat(64),
            kind: 'image',
            mime: 'image/svg+xml',
            filename: 'train.jpg',
            caption: 'Somewhere past Coimbra',
          },
        },
        ...para(
          'I read one page and looked out of the window for the rest, which felt like the correct allocation of a morning.',
        ),
      ],
    },
    localDate: day(9),
    tz: 'Europe/Lisbon',
    createdAt: iso(9),
    updatedAt: iso(9),
    tags: ['portugal', 'trains'],
    starred: false,
    attachments: [
      {
        blob: 'b'.repeat(64),
        kind: 'image',
        mime: 'image/svg+xml',
        filename: 'train.jpg',
        byteLen: 2_800_000,
        width: 1200,
        height: 800,
        caption: 'Somewhere past Coimbra',
      },
    ],
  },
  {
    id: 'e-5',
    journalId: 'j-notes',
    title: 'On rereading',
    body: {
      type: 'doc',
      content: [
        ...para(
          'Started the Berger again. I remember almost none of it, which is either a failure of attention or the entire argument for rereading.',
        ),
        {
          type: 'blockquote',
          content: para('We only see what we look at. To look is an act of choice.'),
        },
        ...para('Twelve years since the last time. Different book now.'),
      ],
    },
    localDate: day(21),
    tz: 'Europe/London',
    createdAt: iso(21),
    updatedAt: iso(21),
    tags: ['books'],
    starred: false,
    attachments: [],
  },
  {
    id: 'e-assistant-today',
    journalId: 'j-assistant',
    title: '',
    body: {
      type: 'doc',
      content: [
        {
          type: 'heading',
          attrs: { level: 2 },
          content: [{ type: 'text', text: 'From the weekly plan' }],
        },
        ...para('Ask about the boiler quote before Friday; they said Thursday at the latest.'),
      ],
    },
    localDate: day(0),
    tz: 'Europe/London',
    createdAt: iso(2),
    updatedAt: iso(2),
    tags: [],
    starred: false,
    attachments: [],
  },
  {
    id: 'e-assistant-ahead',
    journalId: 'j-assistant',
    title: '',
    body: {
      type: 'doc',
      content: [
        {
          type: 'heading',
          attrs: { level: 2 },
          content: [{ type: 'text', text: 'From the quarterly review' }],
        },
        ...para('First of the month: the budget review is due. Bring last quarter\u2019s numbers.'),
      ],
    },
    localDate: day(-3),
    tz: 'Europe/London',
    createdAt: iso(2),
    updatedAt: iso(2),
    tags: [],
    starred: false,
    attachments: [],
  },
]

/**
 * Enough notes that the list has to be read the way a real one is: a few
 * pinned, most of them the person's own, some the assistant wrote off a
 * routine or a research job, some from calls -- and a spread of tags, a
 * handful used often and many used once, which is the shape a real vault's
 * tags took (forty of them on thirty-seven notes, thirty-one used once).
 *
 * `n-2` is the shape the assistant produces: a report it wrote off a
 * routine, which is why prose from the assistant has a home that is not
 * somebody's journal.
 */
export const notes: Note[] = [
  {
    id: 'n-plan-marathon',
    title: 'Plan: run a marathon',
    body: {
      type: 'doc',
      content: [
        ...para(
          'Sixteen weeks back from the race. Three runs a week: two easy, one long on Sunday.',
        ),
        ...para('Long run grows by 2 km a week for three weeks, then drops back for one.'),
        ...para('A missed run is not made up; the next one is simply the next one.'),
      ],
    },
    tags: ['plan'],
    pinned: false,
    attachments: [],
    origin: 'own',
    createdAt: iso(35),
    updatedAt: iso(7),
  },
  {
    id: 'n-1',
    title: 'Boat, before the spring launch',
    body: {
      type: 'doc',
      content: [
        ...para('Antifoul the hull. Two coats, and leave a day between them.'),
        ...para('Replace the port jib sheet — the cover has gone furry at the clutch.'),
        ...para('Service the outboard: plugs, impeller, gearbox oil.'),
      ],
    },
    tags: ['boats'],
    pinned: true,
    attachments: [],
    origin: 'own',
    createdAt: iso(20),
    updatedAt: iso(3),
  },
  {
    id: 'n-2',
    title: 'Week of the 7th, looking back',
    body: {
      type: 'doc',
      content: [
        ...para(
          'Eleven hours went to the deck and four to the boat. Nothing at all was recorded against being a parent, which is the third week running.',
        ),
        ...para('Swimming held: four sessions, which clears the three-a-week cadence.'),
      ],
    },
    tags: ['review'],
    pinned: false,
    attachments: [],
    origin: 'assistant',
    createdAt: iso(2),
    updatedAt: iso(2),
  },
  ...moreNotes(),
]

/** One seeded note: `[title, origin, tags, days since made, days since
 *  changed, lines]`. */
type SeedNote = [string, Note['origin'], string[], number, number, string[]]

/** The rest of the demo's notes, kept terse so the seed above stays readable. */
function moreNotes(): Note[] {
  const seeds: SeedNote[] = [
    [
      'Sourdough, the version that works',
      'own',
      ['recipes', 'baking'],
      40,
      0.1,
      [
        '500 g flour, 350 g water, 100 g starter, 10 g salt.',
        'Fold every half hour for two hours, then leave it overnight in the fridge.',
      ],
    ],
    [
      'Morning brief',
      'assistant',
      ['brief'],
      0.2,
      0.2,
      [
        'Three things are due today and one is a day overdue. Nothing on the calendar until three.',
        'Swimming is one short of the week.',
      ],
    ],
    [
      'Questions for the surveyor',
      'own',
      ['house', 'moving'],
      6,
      0.3,
      [
        'Is the damp in the back bedroom rising or penetrating?',
        'How old is the boiler, and is the flue to current regulations?',
      ],
    ],
    [
      'Planning with Sam',
      'meeting',
      ['meeting', 'planning'],
      1,
      1,
      [
        'Sam and you went through the spring schedule. The launch moves a week later.',
        'Sam — send the revised timeline by Thursday.',
      ],
    ],
    [
      'Books to read next',
      'own',
      ['reading'],
      60,
      1,
      ['The Overstory. Piranesi. Something on the history of maps.'],
    ],
    [
      'Morning brief',
      'assistant',
      ['brief'],
      1.2,
      1.2,
      ['Two things due and nothing overdue. The dentist is at eleven.'],
    ],
    [
      'Gift ideas',
      'own',
      ['family'],
      25,
      4,
      ['Mum: the walking boots she keeps looking at. Leo: a proper sketchbook.'],
    ],
    [
      'Onboarding review',
      'meeting',
      ['meeting', 'work'],
      4,
      4,
      [
        'Petra walked through the new flow. The empty state needs another pass.',
        'Decision: ship the simplified empty state.',
      ],
    ],
    [
      'Which outboard for the dinghy',
      'assistant',
      ['research', 'boats'],
      5,
      5,
      ['Four options under 6 hp, compared on weight, fuel and what a harbour allows.'],
    ],
    [
      'Trip to the Lakes',
      'own',
      ['travel', 'family'],
      30,
      5,
      ['Two nights in Keswick. Catbells on the first morning if the weather holds.'],
    ],
    [
      'Garden, autumn jobs',
      'own',
      ['garden'],
      12,
      9,
      ['Lift the dahlias after the first frost. Mulch the roses. Plant the tulips late.'],
    ],
    [
      'Weekly review',
      'assistant',
      ['review'],
      9,
      9,
      ['Nine hours went to the deck. Swimming slipped to two sessions.'],
    ],
    [
      'Quarterly planning',
      'meeting',
      ['meeting', 'work', 'planning'],
      11,
      11,
      ['Three priorities for the quarter, and the one that was dropped.'],
    ],
    [
      'Ideas for the illustration portfolio',
      'own',
      ['work', 'ideas'],
      50,
      15,
      ['A series of harbour scenes at different hours. Maybe a zine.'],
    ],
    [
      'Pasta e ceci',
      'own',
      ['recipes'],
      70,
      18,
      ['Soffritto, a tin of chickpeas, rosemary, a handful of small pasta. Half mashed.'],
    ],
    [
      'Weekly review',
      'assistant',
      ['review'],
      16,
      16,
      ['Eight hours on the deck, three on the boat. Swimming held at three.'],
    ],
    [
      'Call with the bank',
      'meeting',
      ['meeting', 'money'],
      19,
      19,
      ['The fixed rate ends in March. Two options to compare before then.'],
    ],
    [
      'Things Leo said',
      'own',
      ['family', 'kids'],
      120,
      22,
      ['"Clouds are just sky that got tired."'],
    ],
    [
      'Bike maintenance',
      'own',
      ['bike'],
      45,
      33,
      ['Chain every 300 miles. Brake pads are at the wear line on the front.'],
    ],
    [
      'Fermentation notes',
      'own',
      ['recipes', 'fermenting'],
      90,
      40,
      ['Sauerkraut: 2% salt by weight. Ten days was right in this kitchen.'],
    ],
    [
      'Learning to sail: knots',
      'own',
      ['boats', 'sailing'],
      100,
      48,
      [
        'Bowline, clove hitch, round turn and two half hitches, cleat hitch.',
        'https://www.youtube.com/watch?v=Q9NqGd7464U',
        'The bowline is the one to have in the hands first.',
      ],
    ],
    [
      'Tax year, what to gather',
      'own',
      ['money', 'admin'],
      150,
      70,
      ['Invoices, the pension statement, and the receipts for the studio.'],
    ],
  ]
  // Not `iso`, which moves by whole calendar days: a fraction of one is how
  // "made this morning" and "changed two hours ago" are written here.
  const at = (days: number) => new Date(Date.now() - days * 86_400_000).toISOString()
  return seeds.map(([title, origin, tags, made, changed, lines], i) => ({
    id: `n-seed-${i + 1}`,
    title,
    body: { type: 'doc', content: para(...lines) },
    tags,
    pinned: i === 0,
    attachments: [],
    origin,
    createdAt: at(made),
    updatedAt: at(changed),
  }))
}

// ── The task domain ──────────────────────────────────────────────────────

function ahead(days: number): string {
  return day(-days)
}

/**
 * Two routines and a run, so the Assistant app has something in it.
 *
 * One of them is switched off, because a list where everything is on does not
 * show what the switch looks like.
 */
export const routines: Routine[] = [
  // The morning brief: a routine the application owns, made when it was
  // switched on in Settings → Briefs. See docs/plans/briefs.md.
  {
    id: 'ro-brief',
    name: 'Morning brief',
    instructions: '',
    trigger: { type: 'schedule', at: '07:00', days: ['mon', 'tue', 'wed', 'thu', 'fri'] },
    graceMinutes: 240,
    enabled: true,
    kind: { type: 'brief', brief: 'morning', sections: MOCK_SECTIONS.morning, length: 'standard' },
    delivery: { ask: false },
    maxSteps: 8,
    lastRunAt: iso(1),
    createdAt: iso(30),
    updatedAt: iso(30),
  },
  // The weekly brief, Sunday mornings: today and the week ahead.
  {
    id: 'ro-brief-weekly',
    name: 'Weekly brief',
    instructions: '',
    trigger: { type: 'schedule', at: '08:00', days: ['sun'] },
    graceMinutes: 360,
    enabled: true,
    kind: { type: 'brief', brief: 'weekly', sections: MOCK_SECTIONS.weekly, length: 'long' },
    delivery: { ask: false },
    maxSteps: 8,
    createdAt: iso(30),
    updatedAt: iso(30),
  },
  // The daily podcast: the Feed's own brief, made from what was followed and
  // heard as a script, every morning at six.
  { ...mockBriefRoutine('ro-brief-podcast', 'podcast'), enabled: true, lastRunAt: iso(1) },
  {
    id: 'ro-review',
    name: 'Weekly review',
    instructions:
      'Look back over the last seven days: where the time went by area, which goals were touched and which were not, and how the habits went. Write it up as a note.',
    trigger: { type: 'schedule', at: '17:00', days: ['fri'] },
    graceMinutes: 240,
    enabled: false,
    createdAt: iso(20),
    updatedAt: iso(20),
  },
]

/** Eight in the morning on the most recent Sunday, today included. */
function lastSunday(): Date {
  const at = new Date()
  at.setDate(at.getDate() - at.getDay())
  at.setHours(8, 0, 0, 0)
  return at
}

/** This morning, at seven: when today's brief in the demo was made. */
function sevenToday(): Date {
  const at = new Date()
  at.setHours(7, 0, 0, 0)
  return at
}

export const runs: RoutineRun[] = [
  // Today's brief, already looked at so the count on the app bar stays the
  // demo's one unseen run. What the Overview's Brief panel opens on.
  {
    ...mockBriefRun('run-brief-today', 'ro-brief', mockBrief('morning'), sevenToday()),
    seen: true,
  },
  // Last Sunday's weekly brief, so the page has a week ahead to show.
  {
    ...mockBriefRun(
      'run-brief-weekly',
      'ro-brief-weekly',
      mockBrief('weekly', lastSunday()),
      lastSunday(),
    ),
    seen: true,
  },
  // This morning's daily podcast, already looked at.
  {
    ...mockBriefRun(
      'run-brief-podcast',
      'ro-brief-podcast',
      mockBrief('podcast'),
      new Date(new Date().setHours(6, 0, 0, 0)),
    ),
    seen: true,
  },
  {
    id: 'run-1',
    routineId: 'ro-brief',
    routineName: 'Morning brief',
    slot: iso(1),
    startedAt: iso(1),
    finishedAt: iso(1),
    outcome: 'done',
    reason: '',
    summary:
      'Three things are due today and one is a day overdue. Nothing on the calendar until three. Swimming is one short of the week.',
    conversationId: 'c-1',
    seen: false,
    steps: 2,
    delivered: [{ to: 'phone', ok: true, detail: '' }],
  },
  {
    id: 'run-2',
    routineId: 'ro-brief',
    routineName: 'Morning brief',
    slot: iso(4),
    startedAt: iso(4),
    finishedAt: iso(4),
    outcome: 'skipped',
    reason: 'its 07:00 was 6 hours ago, past the 60 minutes it allows',
    summary: '',
    seen: true,
    steps: 0,
  },
  // The nightly dream's own run, so the transcript fold and the "N
  // proposals" reading on an expanded routine have something to show. Its id
  // is `DREAM_RUN` below, which several of the seeded proposals point back
  // at through `madeBy`. See docs/plans/dreaming.md.
  {
    id: 'run-dream-1',
    routineId: 'ro-dream-day',
    routineName: 'Nightly dream',
    slot: iso(0),
    startedAt: iso(0),
    finishedAt: iso(0),
    outcome: 'done',
    reason: '',
    summary: '3 proposals, 1 memory revised.',
    conversationId: 'c-dream-1',
    // Already looked at: the pending proposals it left are their own count,
    // on their own pane, and are what should read as unseen here -- not the
    // run that made them. Keeping this `true` also leaves `unseen_runs`
    // matching what `assistant.test.mjs` has always asserted.
    seen: true,
    steps: 4,
  },
]

export const projects: Project[] = [
  {
    id: 'p-house',
    name: 'Move house',
    purpose: { type: 'area', id: 'r-parent' },
    notes: 'Completion is the 12th. Everything hangs off that.',
    color: '#c2410c',
    icon: '\u{1f4e6}',
    status: 'active',
    priority: 'high',
    startDate: day(20),
    dueDate: ahead(12),
    estimateMinutes: 3_600,
    tags: ['home'],
    sortOrder: 0,
    createdAt: iso(40),
    updatedAt: iso(1),
  },
  {
    id: 'p-site',
    name: 'Rebuild the site',
    purpose: { type: 'goal', id: 'g-ship' },
    notes: 'Static, fast, and no analytics.',
    color: '#0f766e',
    icon: '\u{1f5a5}\u{fe0f}',
    status: 'active',
    priority: 'medium',
    dueDate: ahead(30),
    estimateMinutes: 1_800,
    tags: ['work'],
    sortOrder: 1,
    createdAt: iso(60),
    updatedAt: iso(3),
  },
  {
    id: 'p-garden',
    name: 'The garden',
    notes: '',
    color: '#15803d',
    icon: '\u{1f331}',
    status: 'paused',
    priority: 'low',
    tags: ['home'],
    sortOrder: 2,
    createdAt: iso(120),
    updatedAt: iso(30),
  },
]

let taskSeq = 0

export function seedTask(t: Partial<Task> & { title: string }): Task {
  taskSeq += 1
  return {
    id: `t-${taskSeq}`,
    projectId: null,
    parentId: null,
    notes: '',
    status: 'todo',
    priority: 'none',
    tags: [],
    sortOrder: 0,
    createdAt: iso(10),
    updatedAt: iso(1),
    ...t,
  }
}

/**
 * The marathon plan's session tasks: the last session done and linked to the
 * newest run the mock's Health holds, with the effort and note the owner gave,
 * then three still to come -- an easy run, a time trial and the long run.
 */
function marathonSessions(): Task[] {
  const goalId = 'g-marathon'
  const base = (t: Partial<Task> & { title: string }): Task => ({
    origin: 'plan',
    pins: {},
    ...seedTask(t),
  })
  const out: Task[] = []
  // Done yesterday, with the effort and note the owner gave. Not linked to a
  // workout: the seed must not reach into the mock's Health, whose own seed
  // fills Files with its photos.
  out.push(
    base({
      id: 't-sess-done',
      title: 'Easy run',
      status: 'done',
      dueDate: ahead(-1),
      dueTime: '07:00:00',
      completedAt: `${ahead(-1)}T07:45:00Z`,
      estimateMinutes: 40,
      session: {
        goalId,
        items: [{ what: 'Easy run', target: '6 km easy' }],
        activity: 'running',
        effort: 7,
        felt: 'Legs heavy for the first two kilometres, then fine.',
      },
    }),
  )
  out.push(
    base({
      id: 't-sess-easy',
      title: 'Easy run',
      dueDate: ahead(1),
      dueTime: '07:00:00',
      estimateMinutes: 45,
      session: {
        goalId,
        items: [{ what: 'Easy run', target: '5 km at 6:20 per km' }],
        activity: 'running',
      },
    }),
    base({
      id: 't-sess-test',
      title: 'Time trial: 5 km',
      dueDate: ahead(5),
      dueTime: '07:30:00',
      estimateMinutes: 40,
      session: {
        goalId,
        test: true,
        items: [{ what: '5 km time trial', target: 'all out, after a warm-up' }],
        activity: 'running',
      },
    }),
    base({
      id: 't-sess-long',
      title: 'Long run',
      dueDate: ahead(3),
      dueTime: '08:00:00',
      estimateMinutes: 120,
      pins: { time: true },
      session: {
        goalId,
        items: [
          { what: 'Long run', target: '16 km easy' },
          { what: 'Strides', target: '4 × 20 s at the end' },
        ],
        activity: 'running',
      },
    }),
  )
  return out
}

export const tasks: Task[] = [
  // Time-sensitive: a deadline nobody can move, made from an email, and one
  // filing is asking about (a new goal under Money... here, Work).
  seedTask({
    id: 't-tax',
    title: 'Pay the quarterly tax estimate',
    dueDate: ahead(3),
    dueTime: '17:00:00',
    priority: 'high',
    timeSensitive: true,
    source: {
      type: 'mail',
      accountId: 'acc-1',
      threadId: 'th-1',
      messageId: 'm-1',
      subject: 'Reminder: Q4 estimated payment due',
      from: 'Tax Office <no-reply@tax.example>',
    },
    filed: {
      at: iso(0),
      outcome: {
        type: 'ask',
        new: { kind: 'goal', title: 'Keep taxes current', areaId: 'r-work' },
      },
    },
    sortOrder: 0,
  }),
  seedTask({
    id: 't-passport',
    title: 'Renew passport before the trip',
    dueDate: ahead(9),
    timeSensitive: true,
    filed: {
      at: iso(0),
      outcome: { type: 'filed', into: { kind: 'area', id: 'r-self' }, confidence: 0.82 },
    },
    purpose: { type: 'area', id: 'r-self' },
    sortOrder: 1,
  }),
  // Move house: a board with something in most columns.
  seedTask({
    id: 't-pack',
    title: 'Pack the study',
    projectId: 'p-house',
    status: 'doing',
    priority: 'high',
    dueDate: ahead(2),
    estimateMinutes: 240,
    tags: ['moving'],
    notes: 'The books are the whole job. Everything else is an afternoon.',
    sortOrder: 0,
  }),
  seedTask({
    id: 't-books',
    title: 'Box up the books',
    projectId: 'p-house',
    parentId: 't-pack',
    status: 'done',
    completedAt: iso(1),
    estimateMinutes: 120,
    sortOrder: 0,
  }),
  seedTask({
    id: 't-shelves',
    title: 'Take the shelves down',
    projectId: 'p-house',
    parentId: 't-pack',
    dueDate: ahead(2),
    estimateMinutes: 60,
    sortOrder: 1,
  }),
  seedTask({
    id: 't-cables',
    title: 'Label the cables',
    projectId: 'p-house',
    parentId: 't-pack',
    priority: 'low',
    sortOrder: 2,
  }),
  seedTask({
    id: 't-van',
    title: 'Book the van',
    projectId: 'p-house',
    priority: 'urgent',
    dueDate: day(1),
    dueTime: '17:00:00',
    estimateMinutes: 30,
    tags: ['moving', 'money'],
    notes: 'Two quotes so far. The cheaper one has no tail lift.',
    sortOrder: 1,
  }),
  seedTask({
    id: 't-meter',
    title: 'Read the meters on the day',
    projectId: 'p-house',
    status: 'backlog',
    dueDate: ahead(12),
    sortOrder: 2,
  }),
  seedTask({
    id: 't-broadband',
    title: 'Chase the broadband transfer',
    projectId: 'p-house',
    status: 'blocked',
    priority: 'high',
    tags: ['admin'],
    notes: 'They said 5 working days on the 3rd. It has been nine.',
    sortOrder: 3,
  }),
  seedTask({
    id: 't-deposit',
    title: 'Get the deposit back',
    projectId: 'p-house',
    status: 'done',
    completedAt: iso(4),
    tags: ['money'],
    sortOrder: 4,
  }),

  // The site.
  seedTask({
    id: 't-type',
    title: 'Settle the type scale',
    projectId: 'p-site',
    status: 'doing',
    priority: 'medium',
    dueDate: ahead(1),
    estimateMinutes: 90,
    tags: ['design'],
    // To be put to Petra at the next meeting with her: it is on that card.
    raiseWith: [{ name: 'Petra Raman', email: 'petra@example.com' }],
    sortOrder: 0,
  }),
  seedTask({
    id: 't-build',
    title: 'Move the build to the new runner',
    projectId: 'p-site',
    dueDate: ahead(5),
    estimateMinutes: 180,
    tags: ['work'],
    raiseWith: [{ name: 'Marcus' }],
    sortOrder: 1,
  }),
  seedTask({
    id: 't-archive',
    title: 'Import the old archive',
    projectId: 'p-site',
    status: 'backlog',
    tags: ['work'],
    sortOrder: 2,
  }),

  // The inbox: captured, not filed. Including one that has gone past.
  seedTask({
    id: 't-dentist',
    title: 'Ring the dentist back',
    priority: 'high',
    dueDate: day(2),
    tags: ['admin'],
    sortOrder: 0,
  }),
  seedTask({ id: 't-boots', title: 'Resole the walking boots', sortOrder: 1 }),
  seedTask({
    id: 't-gift',
    title: 'Something for Ana\u{2019}s birthday',
    dueDate: ahead(6),
    tags: ['family'],
    sortOrder: 2,
  }),
  // Under the marathon goal: one finished this week, one open.
  seedTask({
    id: 't-m-shoes',
    title: 'Buy a second pair of running shoes',
    status: 'done',
    completedAt: iso(1),
    purpose: { type: 'goal', id: 'g-marathon' },
  }),
  seedTask({
    id: 't-m-race',
    title: 'Enter the autumn marathon',
    purpose: { type: 'goal', id: 'g-marathon' },
  }),
  // The marathon's sessions, written from its plan: no project, no purpose of
  // their own (their blocks carry the goal), and kept out of every backlog.
  // One was run and matched to the workout; one is a time trial; the long run
  // has its time pinned.
  ...marathonSessions(),
  // Today's two, gone through step by step: see `mock-sessions.ts`. Last, so
  // that no id above them moves.
  seedTask({
    id: 't-sess-workout',
    title: 'Workout A',
    dueDate: ahead(0),
    dueTime: '18:00:00',
    estimateMinutes: 50,
    origin: 'plan',
    pins: {},
    session: {
      goalId: 'g-run',
      items: [
        { what: 'Squat', target: '5×5 @ 80 kg' },
        { what: 'Bench press', target: '5×5 @ 60 kg' },
        { what: 'Barbell row', target: '5×5 @ 50 kg' },
      ],
      activity: 'strength_training',
    },
  }),
  seedTask({
    id: 't-sess-wind',
    title: 'Wind down',
    dueDate: ahead(0),
    dueTime: '21:30:00',
    estimateMinutes: 20,
    origin: 'plan',
    pins: {},
    session: { goalId: 'g-run', items: [] },
    starts: { type: 'saved', id: 'saved-wind-down' },
  }),
]

export function blockAt(
  id: string,
  taskId: string,
  daysAgo: number,
  hour: number,
  minutes: number,
  kind: BlockKind,
): TimeBlock {
  const start = new Date()
  start.setDate(start.getDate() - daysAgo)
  start.setHours(hour, 0, 0, 0)
  return {
    id,
    subject: { type: 'task', id: taskId },
    title: '',
    start: start.toISOString(),
    end: new Date(start.getTime() + minutes * 60_000).toISOString(),
    localDate: day(daysAgo),
    tz: Intl.DateTimeFormat().resolvedOptions().timeZone,
    allDay: false,
    kind,
    notes: '',
    tags: [],
    createdAt: iso(daysAgo),
    updatedAt: iso(daysAgo),
  }
}

export const blocks: TimeBlock[] = [
  // The marathon's sessions this week: one done, two still to come on the
  // calendar. The two to come are the plan's own sessions, placed.
  blockAt('b-m1', 't-books', 2, 7, 40, 'actual'),
  blockAt('b-m2', 't-sess-easy', -1, 7, 45, 'planned'),
  blockAt('b-m3', 't-sess-long', -3, 8, 120, 'planned'),
  blockAt('b-1', 't-books', 1, 10, 150, 'actual'),
  blockAt('b-2', 't-pack', 0, 9, 120, 'planned'),
  blockAt('b-3', 't-type', 2, 14, 75, 'actual'),
  blockAt('b-4', 't-van', -1, 11, 30, 'planned'),
].map((b): TimeBlock =>
  b.id === 'b-m1' || b.id === 'b-m2' || b.id === 'b-m3'
    ? {
        ...b,
        // A session's block carries the goal itself, so the time counts
        // toward it though the session task has no purpose of its own.
        ...(b.id === 'b-m1' ? { subject: { type: 'adhoc' as const }, title: 'Run' } : {}),
        purpose: { type: 'goal', id: 'g-marathon' },
      }
    : b,
)

// ── The calendar domain ──────────────────────────────────────────────────
//
// Two subscribed calendars and a week of plausible meetings, so the grid can
// be designed against something that looks like a real Tuesday rather than
// against an empty page. One of them is deliberately in a failed state: a
// feed that cannot be reached is a thing the sidebar has to say well, and it
// is hard to get right if you never see it.
//
// Beside them, two account calendars that can be written to -- Fastmail's
// over CalDAV, and Google's "Work" -- so a new event has somewhere to go
// other than this computer. None is the default to begin with: new events
// are blocks until somebody chooses otherwise, as in a fresh vault.

export const calendars: CalendarInfo[] = [
  {
    id: 'c-work',
    name: 'Petra — Work',
    areaId: 'r-work',
    color: '#0369a1',
    origin: { type: 'url', url: 'https://calendar.google.com/calendar/ical/…/basic.ics' },
    provider: 'google',
    visible: true,
    refreshMinutes: 60,
    lastSyncedAt: iso(0),
    isDefault: false,
    readOnly: false,
    createdAt: iso(30),
    updatedAt: iso(0),
    events: 0,
    access: 'readOnly',
  },
  {
    id: 'c-holidays',
    name: 'Public holidays',
    color: '#15803d',
    origin: { type: 'url', url: 'https://example.com/holidays.ics' },
    provider: 'other',
    visible: true,
    refreshMinutes: 1440,
    lastSyncedAt: iso(3),
    lastError: 'there is no calendar at that address any more. It may have been revoked.',
    isDefault: false,
    readOnly: false,
    createdAt: iso(60),
    updatedAt: iso(0),
    events: 0,
    access: 'readOnly',
  },
  // An account calendar (phase 6): read from `acct-fastmail`'s own CalDAV
  // collection rather than a pasted URL, so `CalendarNav` has something to
  // group under an account address from the first day.
  {
    id: 'c-fastmail-home',
    name: 'Home',
    color: '#9333ea',
    origin: {
      type: 'account',
      accountId: 'acct-fastmail',
      remoteId: '/dav/calendars/user/me@fastmail.com/home/',
      remoteName: 'Home',
      source: 'calDav',
    },
    provider: 'other',
    visible: true,
    refreshMinutes: 60,
    lastSyncedAt: iso(0),
    isDefault: false,
    readOnly: false,
    createdAt: iso(10),
    updatedAt: iso(0),
    events: 0,
    access: 'writable',
  },
  // Google's own calendar, read and written over the Calendar API with the
  // account's OAuth sign-in -- and the one whose events can be opened in the
  // editor with guests, a description and a repeat.
  {
    id: 'c-google-work',
    name: 'Work',
    color: '#c2410c',
    origin: {
      type: 'account',
      accountId: 'acct-google',
      remoteId: 'primary',
      remoteName: 'me@gmail.com',
      source: 'google',
    },
    provider: 'google',
    visible: true,
    refreshMinutes: 15,
    lastSyncedAt: iso(0),
    isDefault: false,
    readOnly: false,
    createdAt: iso(20),
    updatedAt: iso(0),
    events: 0,
    access: 'writable',
  },
]

// ── Accounts ──────────────────────────────────────────────────────────────
//
// Two seeded accounts, deliberately unlike each other: one OAuth, one a
// password; one with the calendar switched on, one without -- so a
// Settings → Accounts screen built against this mock has both shapes to
// draw from the first day, rather than discovering the password case only
// once somebody adds a Fastmail account by hand.

export const accounts: AccountView[] = [
  {
    id: 'acct-google',
    provider: 'google',
    address: 'me@gmail.com',
    displayName: 'Personal Gmail',
    identities: [],
    imap: { host: 'imap.gmail.com', port: 993, security: 'tls' },
    smtp: { host: 'smtp.gmail.com', port: 465, security: 'tls' },
    caldav: null,
    auth: {
      type: 'oAuth',
      clientId: 'demo-app.apps.googleusercontent.com',
      authUrl: 'https://accounts.google.com/o/oauth2/v2/auth',
      tokenUrl: 'https://oauth2.googleapis.com/token',
      // Signed in since calendar writing arrived, so its calendars can take
      // a new event. Drop the last scope to see them ask to sign in again.
      scopes: [
        'https://mail.google.com/',
        'https://www.googleapis.com/auth/calendar.readonly',
        'https://www.googleapis.com/auth/calendar.events',
      ],
    },
    services: { mail: true, calendar: true },
    assistantAccess: {
      read: true,
      draft: true,
      edit: true,
      remove: true,
      archive: true,
      send: false,
    },
    mcpAccess: { read: true, draft: true, edit: true, remove: true, archive: true, send: false },
    assistantProviderAcknowledged: 'OpenAI',
    attachmentCapBytes: null,
    status: { type: 'ok' },
    lastSyncedAt: iso(0),
    createdAt: iso(120),
    updatedAt: iso(0),
    hasPassword: false,
    signedIn: true,
    // (p) TODO: the Superhuman-layer agent's `MailAi` -- see `types.ts`'s
    // own TODO(p). Categorising and summaries on, auto-draft off, so both
    // halves of the split-inbox walkthrough (tabs with real categories, a
    // Summarise button) have something to show without every thread
    // opening straight into a drafted reply. Writing help on, so an open
    // thread offers its three suggested replies beside Reply.
    mailAi: { categorize: true, autoDraft: false, summaries: true, writing: true },
  },
  {
    id: 'acct-fastmail',
    provider: 'fastmail',
    address: 'me@fastmail.com',
    displayName: 'Fastmail',
    identities: [
      { name: 'Me', address: 'me@fastmail.com', signatureHtml: '<p>Sent from Fastmail</p>' },
    ],
    imap: { host: 'imap.fastmail.com', port: 993, security: 'tls' },
    smtp: { host: 'smtp.fastmail.com', port: 465, security: 'tls' },
    caldav: 'https://caldav.fastmail.com',
    auth: { type: 'password', username: 'me@fastmail.com' },
    services: { mail: true, calendar: true },
    assistantAccess: {
      read: true,
      draft: true,
      edit: true,
      remove: true,
      archive: true,
      send: false,
    },
    mcpAccess: {
      read: false,
      draft: false,
      edit: false,
      remove: false,
      archive: false,
      send: false,
    },
    assistantProviderAcknowledged: null,
    mailAi: { categorize: false, autoDraft: false, summaries: false },
    attachmentCapBytes: 25_000_000,
    status: { type: 'ok' },
    lastSyncedAt: iso(1),
    createdAt: iso(200),
    updatedAt: iso(1),
    hasPassword: true,
    signedIn: true,
    // (p) TODO: unacknowledged, so Settings → AI features' Mail switches
    // have an account to demonstrate the "not for this account yet" state
    // on -- every switch off, per `MailAi`'s own default.
  },
]

function eventAt(
  id: string,
  calendarId: string,
  daysAhead: number,
  hour: number,
  minutes: number,
  title: string,
  extra: Partial<CalendarEvent> = {},
): CalendarEvent {
  const start = new Date()
  start.setDate(start.getDate() + daysAhead)
  start.setHours(hour, 0, 0, 0)
  const localDate = day(-daysAhead)
  return {
    id,
    calendarId,
    uid: `${id}@example.com`,
    title,
    description: '',
    location: '',
    start: start.toISOString(),
    end: new Date(start.getTime() + minutes * 60_000).toISOString(),
    localDate,
    endDate: localDate,
    tz: Intl.DateTimeFormat().resolvedOptions().timeZone,
    allDay: false,
    status: 'confirmed',
    organizer: '',
    url: '',
    busy: true,
    updatedAt: iso(1),
    ...extra,
  }
}

export const events: CalendarEvent[] = [
  eventAt('ev-1', 'c-work', 0, 9, 15, 'Stand-up', { location: 'Meeting room 4' }),
  eventAt('ev-2', 'c-work', 0, 11, 60, 'Design review', {
    organizer: 'Petra Raman',
    description: 'Bring the two options and the numbers behind them.',
    // Somebody to brief on, outside the team too: the calendar's brief and
    // the offer's both read their people from here.
    attendees: [
      'Petra Raman <petra@example.com>',
      'Marcus Webb <marcus.webb@example.com>',
      'Jake Okafor <jake@northwind.example>',
      'me@gmail.com',
    ],
  }),
  eventAt('ev-3', 'c-work', 0, 15, 30, 'One-to-one', { status: 'tentative' }),
  eventAt('ev-4', 'c-work', 1, 9, 15, 'Stand-up', { location: 'Meeting room 4' }),
  eventAt('ev-5', 'c-work', 1, 13, 90, 'Quarterly planning'),
  eventAt('ev-6', 'c-work', 2, 9, 15, 'Stand-up', { location: 'Meeting room 4' }),
  eventAt('ev-7', 'c-work', 2, 16, 45, 'Retro', { status: 'cancelled', busy: false }),
  eventAt('ev-8', 'c-work', 3, 10, 120, 'Workshop', { location: 'Off site' }),
  eventAt('ev-9', 'c-holidays', 4, 0, 1440, 'Spring bank holiday', {
    allDay: true,
    busy: false,
  }),
  // Spans right now, deliberately, and carries a join link -- see
  // `meeting-hosts.ts`'s `MEETING_HOSTS`. Without this, nothing in the mock
  // calendar was ever "in progress" while the app happened to be open, and
  // `EventDetail`'s "Take notes" button -- which only draws for an online
  // call between its own start and end -- had nothing to be exercised
  // against outside a real vault.
  (() => {
    const start = new Date(Date.now() - 15 * 60_000)
    const end = new Date(Date.now() + 15 * 60_000)
    const localDate = day(0)
    return {
      id: 'ev-now',
      calendarId: 'c-work',
      uid: 'ev-now@example.com',
      title: 'Design sync',
      description: 'Weekly design sync. Join: https://meet.google.com/abc-defg-hij',
      location: '',
      start: start.toISOString(),
      end: end.toISOString(),
      localDate,
      endDate: localDate,
      tz: Intl.DateTimeFormat().resolvedOptions().timeZone,
      allDay: false,
      status: 'confirmed',
      organizer: 'petra@example.com',
      url: 'https://meet.google.com/abc-defg-hij',
      busy: true,
      updatedAt: iso(0),
    } satisfies CalendarEvent
  })(),
]

// Six weeks of past meetings, so the Overview's meeting and people cards have
// a history to count. Weekdays only, in the shapes a working calendar has: a
// daily stand-up, a weekly one-to-one, a fortnightly review, a lunch, and an
// all-hands too large to be time with anybody in particular.
{
  const team = [
    'Petra Raman <petra@example.com>',
    'Marcus Webb <marcus.webb@example.com>',
    'Nadia Osei <nadia@example.com>',
  ]
  const everybody = [
    ...team,
    'Sofia Alonso <sofia@example.com>',
    'Tom Fenwick <tom.fenwick@example.com>',
    'Ben Carrow <ben@example.com>',
    'Yuki Tanaka <yuki.tanaka@example.com>',
    'Jordan Lee <jordan@example.com>',
    'Ines Duarte <ines@example.com>',
    'Omar Haddad <omar@example.com>',
    'me@gmail.com',
  ]
  for (let back = 1; back <= 42; back++) {
    const at = new Date()
    at.setDate(at.getDate() - back)
    const weekday = at.getDay()
    if (weekday === 0 || weekday === 6) continue
    const id = (what: string) => `ev-past-${back}-${what}`
    events.push(
      eventAt(id('standup'), 'c-work', -back, 9, 15, 'Stand-up', {
        location: 'Meeting room 4',
        attendees: [...team, 'me@gmail.com'],
      }),
    )
    if (weekday === 2) {
      events.push(
        eventAt(id('1on1'), 'c-work', -back, 14, 30, 'One-to-one', {
          organizer: 'Petra Raman',
          attendees: ['Petra Raman <petra@example.com>', 'Sam Weatherby <me@gmail.com>'],
        }),
      )
    }
    if (weekday === 4 && Math.floor(back / 7) % 2 === 0) {
      events.push(
        eventAt(id('review'), 'c-work', -back, 11, 60, 'Design review', {
          organizer: 'Petra Raman',
          attendees: [...team, 'Jordan Lee <jordan@example.com>'],
        }),
      )
    }
    if (weekday === 3 && back % 2 === 1) {
      events.push(
        eventAt(id('lunch'), 'c-work', -back, 12, 60, 'Lunch with Ana', {
          attendees: ['Ana Ferreira'],
        }),
      )
    }
    if (weekday === 5) {
      events.push(
        eventAt(id('allhands'), 'c-work', -back, 16, 45, 'All hands', {
          attendees: everybody,
        }),
      )
      // Overlapping the all-hands on purpose: two at once are one hour of a
      // day, and the "Time in meetings" card should say so.
      events.push(eventAt(id('focus'), 'c-work', -back, 16, 90, 'Focus time'))
    }
  }
}
/** How far ahead the mock writes a repeat -- the real backend reaches two years. */
export const MOCK_SERIES_DAYS = 84

export const goals: Goal[] = [
  // The goals as a migrated vault leaves them: what each asks of its trackers
  // is on the goal, and a goal nobody handed to the assistant is Quiet.
  {
    ...goal('g-ship', 'r-work', 'Ship the vault rewrite', 'active', ahead(60), 0),
    targets: [
      { metric: 't-ship-time', target: { min: 300, max: 600, per: 'week', tally: 'value' } },
      { metric: 't-pace', target: { max: 160, per: 'week', tally: 'value' } },
    ],
    experiments: [
      {
        id: 'x5b20d4c1',
        question: 'Does a minute of quiet before a meeting slow me down?',
        measures: ['t-pace', 't-ship-time'],
        deciding: 't-pace',
        baseline: { kind: 'window', from: day(35), to: day(15) },
        created: day(14),
        started: day(14),
        checkBy: ahead(7),
        changes: [],
        status: 'running',
        verdict: null,
        decision: null,
      },
    ],
  },
  goal('g-hire', 'r-work', 'Hire a second engineer', 'paused', null, 1),
  goal('g-review', 'r-work', 'Finish the pay review', 'done', null, 2),
  goal('g-bike', 'r-parent', 'Vera rides without stabilisers', 'active', ahead(180), 0),
  {
    ...goal('g-run', 'r-health', 'Run 10k without stopping', 'active', ahead(90), 0),
    targets: [
      { metric: 't-run', target: { min: 3, per: 'week', tally: 'days' } },
      { metric: 't-run', target: { min: 30, per: 'day', tally: 'value' } },
    ],
  },
  // Nothing points at this one, which is what makes it the interesting row:
  // the Overview has to say "not touched since March" well.
  goal('g-write', 'r-self', 'Write something every week', 'active', null, 0),
  {
    ...goal('g-read', 'r-self', 'Read twelve books this year', 'active', null, 1),
    targets: [{ metric: 't-books', target: { min: 12, per: 'year', tally: 'value' } }],
  },
  // A dated goal the assistant pushes: a marathon well under way, with a plan
  // that has facts, guardrails and an earlier version, three weekly reviews,
  // and an experiment running.
  {
    ...goal('g-marathon', 'r-health', 'Run a marathon', 'active', ahead(112), 1),
    attention: 'push',
    why: 'To prove to myself that I finish what I start, and to be fit when Vera is old enough to ride beside me.',
    targets: [{ metric: 't-marathon-km', target: { min: 30, per: 'week', tally: 'value' } }],
    plan: {
      prose:
        'Sixteen weeks back from the race. Three runs a week: two easy, one long on Sunday.\n\n' +
        'The long run grows by 2 km a week for three weeks, then drops back for one.\n\n' +
        'A missed run is not made up; the next one is simply the next one.',
      facts: [
        { key: 'Long run', value: '16 km', on: day(7) },
        { key: 'Easy run', value: '5 km, at most 6', on: day(7) },
        { key: 'Week volume', value: '30 km', on: day(7) },
        { key: '5 km time trial', value: '27:40', on: day(30) },
      ],
      factLog: [
        {
          on: day(14),
          key: 'Long run',
          from: '12 km',
          to: '14 km',
          reason: 'Two long runs of 12 km felt easy.',
        },
        {
          on: day(7),
          key: 'Long run',
          from: '14 km',
          to: '16 km',
          reason: 'Reached 14 km last Sunday.',
        },
      ],
      guardrails: 'Never more than three runs a week. No weekday run over 6 km.',
      plannedThrough: ahead(6),
      versions: [
        {
          on: day(21),
          prose:
            'Sixteen weeks back from the race. Four runs a week, one long on Sunday.\n\n' +
            'A missed run is made up the next day.',
          guardrails: '',
          reason: 'Four runs a week left no day to recover, and make-up runs piled up.',
        },
      ],
    },
    reviews: [
      {
        on: day(21),
        forecast: 'onTrack',
        summary: 'Three runs of three planned, and the long one reached 14 km. Legs were fine.',
        next: 'Long run to 16 km on Sunday; keep the two easy runs under 6 km.',
      },
      {
        on: day(14),
        forecast: 'atRisk',
        summary:
          'Two of three. A work trip took the Thursday run, and the long run was cut to 10 km.',
        next: 'Move the easy run to the morning before the trip, and put the long run back to 14 km.',
      },
      {
        on: day(7),
        forecast: 'atRisk',
        summary: 'Two of three again, 19 km for the week against 30 planned.',
        next: 'Drop the Tuesday run to 25 minutes so it is never the one that gets skipped.',
      },
    ],
    experiments: [
      {
        id: 'x7c1a9e02',
        question: 'Do shorter weekday runs mean I miss fewer of them?',
        measures: ['t-marathon-km'],
        exposure: { kind: 'sessions' },
        baseline: { kind: 'window', from: day(42), to: day(15) },
        created: day(14),
        started: day(14),
        checkBy: ahead(14),
        changes: [{ kind: 'planVersion', on: day(21) }],
        status: 'running',
        verdict: null,
        decision: null,
      },
    ],
  },
  // An ongoing goal with no date, at Quiet, held to a check-in: "How was the
  // evening with the kids?" answered on two evenings a week.
  {
    ...goal('g-family', 'r-parent', 'Two family evenings a week, phones away', 'active', null, 1),
    targets: [{ metric: 't-evening', target: { min: 2, per: 'week', tally: 'days' } }],
  },
  // The goals the migration makes for trackers that asked something of
  // themselves and were not filed under one: titled for the tracker, no date,
  // Quiet.
  {
    ...goal('g-walk', 'r-health', 'Walk the dog', 'active', null, 2),
    targets: [{ metric: 't-walk', target: { min: 1, per: 'day', tally: 'days' } }],
  },
  {
    ...goal('g-pages', 'r-self', 'Pages read', 'active', null, 2),
    targets: [{ metric: 't-read', target: { min: 20, per: 'day', tally: 'value' } }],
  },
  {
    // A habit being broken: every day one is recorded costs Karma.
    ...goal('g-drink', 'r-health', 'Alcohol', 'active', null, 3),
    targets: [{ metric: 't-drink', target: { max: 0, per: 'day', tally: 'days' }, karma: -20 }],
  },
]

export function goal(
  id: string,
  areaId: string,
  title: string,
  status: GoalStatus,
  horizon: string | null,
  sortOrder: number,
): Goal {
  return {
    id,
    areaId,
    title,
    notes: '',
    status,
    horizon,
    sortOrder,
    createdAt: iso(150),
    updatedAt: iso(10),
    completedAt: status === 'done' ? iso(20) : null,
    attention: 'quiet',
  }
}

/**
 * Resolve one block's purpose the way the SQL does: its own, else its
 * task's, else that task's project's.
 *
 * Duplicated here rather than imported because that is what a mock backend
 * is — the *behaviour* of the store, reimplemented, so that a bug in one
 * shows up as a disagreement with the other rather than being shared by
 * both.
 */
export function purposeOfBlock(b: TimeBlock): Purpose | null {
  if (b.purpose) return b.purpose
  const taskId = b.subject.type === 'task' ? b.subject.id : null
  const task = taskId ? tasks.find((t) => t.id === taskId) : undefined
  if (task?.purpose) return task.purpose
  const projectId = task?.projectId ?? (b.subject.type === 'project' ? b.subject.id : null)
  const project = projectId ? projects.find((p) => p.id === projectId) : undefined
  return project?.purpose ?? null
}

export function samePurpose(a: Purpose | null, b: Purpose | null): boolean {
  if (!a || !b) return a === b
  return a.type === b.type && a.id === b.id
}

let nextId = 100

/** The next number for a made-up id. */
export function takeId() {
  return nextId++
}

export let agentSettings: AgentSettings = {
  // Off in a vault just made, until a provider is connected.
  enabled: !mockFreshVault(),
  name: '',
  quickAsks: {},
  instructions: '',
  hour24: false,
  confirmDestructive: true,
  confirmWeb: true,
  maxSteps: 24,
  remember: true,
  web: false,
  browser: false,
  dreaming: false,
  proposals: {},
  parkUnattended: false,
  reminders: { yours: 'desktop', assistants: 'phone' },
  quietHours: { enabled: false, start: '22:00', end: '07:00' },
  desktop: false,
  seeScreen: false,
  useComputer: false,
  companion: {},
  // Reaching out is off until said, as in the service: practice only.
  reachOut: false,
  calls: false,
  push: 'steady',
  maxContacts: 8,
  maxDeep: 3,
  maxChecks: 48,
}

export function setAgentSettings(next: AgentSettings) {
  agentSettings = next
}

/**
 * The models, and which endpoints have a key. Keys by endpoint, as the core
 * keeps them -- see `jatayu_core::llm` -- so two tiers at one address share
 * one here too. The small model is on: the mock runs the quick asks as well
 * (see `quickAsks` below, which answers with the catalogue and canned
 * suggestions), so the chips can be built and reviewed with no Rust, no vault
 * and no provider.
 */
export let modelSettings: ModelSettings = {
  large: null,
  medium: {
    provider: 'openAi',
    baseUrl: null,
    model: 'gpt-5.1-mini',
    temperature: null,
    maxTokens: null,
    reasoningEffort: 'low',
  },
  small: mockFreshVault()
    ? null
    : {
        provider: 'openAi',
        baseUrl: null,
        model: 'gpt-5.1-nano',
        temperature: 0,
        maxTokens: 1024,
        reasoningEffort: null,
      },
  voiceMode: null,
  decision: null,
  speech: null,
  voice: null,
  image: null,
  reasoningDefaults: true,
}

export function setModelSettings(next: ModelSettings) {
  modelSettings = next
}
/** With `?fresh`, none: a vault just made has no provider, as in the core. */
export const modelKeys = new Set<string>(mockFreshVault() ? [] : ['https://api.openai.com/v1'])

/** `DecisionConfig::endpoint`: the URL, or the API's own maker's -- none for
 *  a model on this computer. */
export function mockDecisionEndpoint(d: DecisionConfig): string | null {
  if (d.api === 'local') return null
  const typed = (d.url ?? '').replace(/\/+$/, '')
  if (typed) return typed
  switch (d.api) {
    case 'openAi':
      return 'https://api.openai.com/v1/decisions'
    case 'google':
      return 'https://generativelanguage.googleapis.com/v1beta'
    case 'llm':
      // A language model answering instead: OpenAI's chat base, its key too.
      return 'https://api.openai.com/v1'
    default:
      return 'https://api.typesafe.ai/v1/systemone'
  }
}

/** Every endpoint a configured card points at, sorted, each once. */
export function mockModelEndpoints(): string[] {
  const decision = modelSettings.decision ? mockDecisionEndpoint(modelSettings.decision) : null
  return [
    ...new Set([
      ...[modelSettings.large, modelSettings.medium, modelSettings.small, modelSettings.voiceMode]
        .filter((t): t is LLMConfig => t != null)
        .map((t) => mockEndpoint(t.baseUrl)),
      ...(decision ? [decision] : []),
    ]),
  ].sort()
}

export function mockEndpoint(baseUrl: string | null): string {
  return (baseUrl ?? '').trim().replace(/\/+$/, '') || 'https://api.openai.com/v1'
}

/** `ModelSettings::all_endpoints`: those mail may go to, and the speech
 *  model's, the voice's and the image model's -- every address a key may be
 *  kept for. */
export function mockAllEndpoints(): string[] {
  const speech = modelSettings.speech ? speechEndpointOf(modelSettings.speech.transcriber) : null
  const voice = modelSettings.voice ? voiceEndpointOf(modelSettings.voice.synthesiser) : null
  const image = modelSettings.image ? imageEndpointOf(modelSettings.image.generator) : null
  return [
    ...new Set([
      ...mockModelEndpoints(),
      ...(speech ? [speech] : []),
      ...(voice ? [voice] : []),
      ...(image ? [image] : []),
    ]),
  ].sort()
}

export function modelSettingsView(): ModelSettingsView {
  return {
    settings: structuredClone(modelSettings),
    keyed: mockAllEndpoints().filter((e) => modelKeys.has(e)),
    // Never the speech model's: it carries no mail.
    acknowledgement: mockModelEndpoints().join(', '),
    localDecisions: true,
    localSpeech: true,
    localVoice: true,
    onModelServer: mockModelPlace.server !== null,
  }
}
export const conversations: Conversation[] = []
export const memories: Memory[] = [
  {
    id: 'mem-1',
    text: 'Plans the week on Sunday evening.',
    sourceId: null,
    pinned: false,
    origin: 'told',
    topicId: 'topic-work',
    createdAt: iso(20),
    updatedAt: iso(20),
  },
  {
    id: 'mem-2',
    text: 'Usually writes in the journal after ten at night.',
    sourceId: null,
    pinned: false,
    origin: 'inferred',
    lastSupported: day(1),
    kind: 'pattern',
    topicId: 'topic-health',
    evidence: [
      'Eleven of the last fourteen journal entries were saved between 22:00 and 01:00.',
      'Two of the others were written on a train.',
    ],
    prediction: 'A late meeting will push the entry later, not skip it.',
    tests: [{ on: day(6), held: true, note: 'A 21:30 call, and the entry went in at 23:40.' }],
    createdAt: iso(6),
    updatedAt: iso(1),
  },
  {
    id: 'mem-3',
    text: 'Skips the gym on Thursdays.',
    sourceId: null,
    pinned: false,
    origin: 'rejected',
    topicId: 'topic-health',
    createdAt: iso(12),
    updatedAt: iso(9),
  },
  {
    id: 'mem-4',
    text: 'Keep replies to the team short, and put the decision first.',
    sourceId: null,
    pinned: true,
    origin: 'told',
    kind: 'instruction',
    topicId: 'topic-work',
    createdAt: iso(30),
    updatedAt: iso(30),
  },
  {
    id: 'mem-5',
    text: 'Likes science fiction that asks what is real more than science fiction that explains it.',
    sourceId: null,
    pinned: false,
    origin: 'inferred',
    lastSupported: day(2),
    kind: 'taste',
    topicId: 'topic-films',
    evidence: [
      'Rated Arrival, Solaris and Annihilation five stars; rated two space operas two.',
      'Came back to the ending of Arrival on three pages that week.',
    ],
    prediction: 'Will like Stalker, and will not finish a film with a long explanation scene.',
    tests: [
      { on: day(20), held: true, note: 'Watched Stalker and rated it five.' },
      { on: day(9), held: true, note: 'Gave up on an explained-twist thriller at the hour.' },
      { on: day(3), held: false, note: 'Loved a loud space-war film.' },
    ],
    fromJournal: { journalId: 'j-daily', day: day(8) },
    createdAt: iso(25),
    updatedAt: iso(1),
  },
  {
    id: 'mem-6',
    text: 'Takes on new work before closing what is open, and feels behind by Thursday.',
    sourceId: null,
    pinned: false,
    origin: 'inferred',
    lastSupported: day(4),
    kind: 'judgment',
    topicId: 'topic-work',
    evidence: [
      'Nine tasks were added on Mondays in the last month; four of them were done that week.',
      'Three journal pages in a row end with “behind again”.',
    ],
    prediction: 'A week with fewer than six new tasks on Monday ends with less left open.',
    tests: [
      { on: day(14), held: true, note: 'Five new tasks, two left open by Friday.' },
      { on: day(7), held: false, note: 'Four new tasks and still seven open.' },
    ],
    fromJournal: { journalId: 'j-daily', day: day(5) },
    createdAt: iso(21),
    updatedAt: iso(4),
  },
  {
    id: 'mem-7',
    text: 'Lives with Anita; their daughter Maya is in year 4.',
    sourceId: null,
    pinned: true,
    origin: 'told',
    kind: 'fact',
    topicId: 'topic-family',
    createdAt: iso(60),
    updatedAt: iso(60),
  },
  {
    id: 'mem-8',
    text: 'Evenings are for family, not work.',
    sourceId: null,
    pinned: true,
    origin: 'confirmed',
    kind: 'value',
    topicId: 'topic-family',
    evidence: ['In your own words: “I do not want to be a person who answers mail at dinner.”'],
    createdAt: iso(40),
    updatedAt: iso(15),
  },
  {
    id: 'mem-9',
    text: 'Orders the same flat white most mornings.',
    sourceId: null,
    pinned: false,
    origin: 'inferred',
    lastSupported: day(3),
    createdAt: iso(3),
    updatedAt: iso(3),
  },
  {
    id: 'mem-10',
    text: 'Prefers long narrative history to business books.',
    sourceId: null,
    pinned: false,
    origin: 'inferred',
    lastSupported: day(10),
    kind: 'taste',
    topicId: 'topic-books',
    evidence: [
      'Finished four of the five history books started this year; none of the three business ones.',
    ],
    prediction: 'Will not finish the business book on the shelf.',
    createdAt: iso(30),
    updatedAt: iso(10),
  },
  {
    id: 'mem-run-merged',
    text: 'Runs before work on weekdays, in the morning.',
    sourceId: null,
    pinned: false,
    origin: 'inferred',
    lastSupported: day(1),
    kind: 'pattern',
    topicId: 'topic-health',
    evidence: ['Eighteen runs logged in six weeks; sixteen before 08:00 on a weekday.'],
    prediction: 'A rainy weekday morning moves the run to lunch, not to another day.',
    createdAt: iso(1),
    updatedAt: iso(1),
  },
]

// Skills that ship with the app. Each is in `skills` too, switched on.
export const skillLibrary: Omit<LibrarySkillEntry, 'added' | 'unchanged' | 'nameTaken'>[] = [
  {
    slug: 'socratic-tutor',
    name: 'Socratic tutor',
    description: 'Use when asked to help understand or learn a topic rather than just answer.',
    instructions:
      'Ask what the person already knows about the topic.\n' +
      'Ask one question at a time that leads to the next step.\n' +
      'Only explain directly when they are stuck twice in a row.',
  },
  {
    slug: 'decision-making',
    name: 'Decision making',
    description: 'Use when asked to help choose between options.',
    instructions:
      'Name the options and what each one costs.\n' +
      'Ask what matters most, then weigh the options against it.\n' +
      'Say which one you would pick and why.',
  },
  {
    slug: 'meal-planning',
    name: 'Meal planning',
    description: 'Use when asked to plan meals for the week.',
    instructions:
      'Check the calendar for evenings out.\n' +
      'Propose dinners for the other days and draft a shopping-list task.',
  },
  {
    slug: 'planning',
    name: 'Planning',
    description: 'Use when asked to plan a week, a month, a quarter or a year.',
    instructions:
      'Look at how the last period went before planning the next.\n' +
      'Agree on what matters most, and say what is left out.\n' +
      'Change to-dos and the calendar only once the plan is agreed.',
  },
]

// One example, so the panel demonstrates what a skill is rather than opening
// on an empty list the first time anybody looks.
export const skills: Skill[] = [
  {
    id: 'skill-1',
    name: 'Plan a trip',
    description: 'Use when asked to plan a trip or a multi-day journey.',
    instructions:
      'Check the calendar for the travel dates and flag any conflicts. Check the weather for ' +
      'the destination over those dates. Propose blocks of time for packing and for travel ' +
      'itself. Draft a task with a packing list suited to the weather and the length of the trip.',
    enabled: true,
    createdAt: iso(14),
    updatedAt: iso(14),
  },
  ...skillLibrary.map((l) => ({
    id: `skill-${l.slug}`,
    name: l.name,
    description: l.description,
    instructions: l.instructions,
    enabled: true,
    fromLibrary: l.slug,
    createdAt: new Date(0).toISOString(),
    updatedAt: new Date(0).toISOString(),
  })),
]
export const DREAM_CONVERSATION = 'c-dream-1'

// The nightly dream's own transcript: a digest as its opening *user* message,
// folded in the rail behind "What it looked at" -- see `splitDigest` in
// `dream.ts` and the run this belongs to, `DREAM_RUN`, above.
conversations.push({
  id: DREAM_CONVERSATION,
  title: 'Nightly dream',
  createdAt: iso(0),
  updatedAt: iso(0),
})

/** What was said in the chats seeded below: who, how many days ago, and what.
 *  Oldest first. */
export const MOCK_CHAT_LINES: Record<string, ['user' | 'assistant', number, string][]> = {
  'c-pin-fitness': [
    ['user', 2, 'I ran 5 km this morning and my knee felt fine.'],
    ['assistant', 2, 'Good. Keep the next one easy and see how the knee is the day after.'],
    ['user', 0, 'What should I do today?'],
    ['assistant', 0, 'A short strength session: squats, lunges and calf raises.'],
  ],
  'c-pin-health': [
    ['user', 3, 'Remind me what the dentist said about flossing.'],
    ['assistant', 3, 'Once a day, in the evening, and to come back in six months.'],
  ],
  'c-own-week': [
    ['assistant', 2, 'Your report is due on Friday and nothing is blocked out for it yet.'],
    ['user', 2, 'Block two hours tomorrow morning.'],
    ['assistant', 1, 'Two hours are held from nine for the report.'],
    ['assistant', 0, 'The oar locks arrive on Thursday. Someone should be in to take them.'],
  ],
}

// Two pinned chats and the week's chat Jatayu writes in. None is an everyday
// one, so what is asked from elsewhere still goes where it did.
const monday = new Date(`${periodStart('week', day(0))}T00:00:00`)
const MONTHS = 'Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec'.split(' ')
for (const [id, title, more] of [
  ['c-pin-fitness', 'Fitness', { pin: { emoji: '💪', at: iso(20) } }],
  ['c-pin-health', 'Health', { pin: { emoji: '❤️', at: iso(12) } }],
  [
    'c-own-week',
    `Jatayu · week of ${monday.getDate()} ${MONTHS[monday.getMonth()]}`,
    { fromAssistant: true },
  ],
] as const) {
  const lines = MOCK_CHAT_LINES[id]!
  conversations.push({
    id,
    title,
    createdAt: iso(lines[0]![1]),
    updatedAt: iso(lines[lines.length - 1]![1]),
    ...more,
  })
}

export function plainText(node: unknown): string {
  if (!node || typeof node !== 'object') return ''
  const n = node as Record<string, unknown>
  if (n.type === 'text') return str(n.text)
  const caption = (n.attrs as Record<string, unknown> | undefined)?.caption
  const own = n.type === 'media' && typeof caption === 'string' ? caption : ''
  const kids = Array.isArray(n.content) ? n.content.map(plainText).join(' ') : ''
  return [own, kids].filter(Boolean).join(' ')
}

/** A page of Plans, its id a UUID as a real one is, so a chat link to it
 *  draws. Its date is the period's first day. */
function mockPlan(
  n: number,
  period: Period,
  starts: string,
  marks: { agreed?: string; reviewed?: string },
  ...lines: string[]
): Entry {
  const plan: EntryPlan = { period, starts, ...marks }
  return {
    id: `0198f000-0000-7000-8000-00000000000${n}`,
    journalId: 'j-plans',
    title: period === 'week' ? 'The week' : 'The month',
    body: { type: 'doc', content: para(...lines) },
    localDate: starts,
    tz: Intl.DateTimeFormat().resolvedOptions().timeZone,
    createdAt: iso(10 - n),
    updatedAt: iso(3 - n),
    tags: [],
    starred: false,
    attachments: [],
    plan,
  }
}

const thisMonday = periodStart('week', day(0))
const lastMonday = addDays(thisMonday, -7)
entries.push(
  mockPlan(
    1,
    'week',
    lastMonday,
    { agreed: lastMonday, reviewed: addDays(lastMonday, 6) },
    'Two runs, the report finished, and one evening with nothing in it.',
    'How it went: both runs happened; the report slipped to this week.',
  ),
  mockPlan(
    2,
    'week',
    thisMonday,
    { agreed: thisMonday },
    'Finish the report first. Three runs. Friday evening stays free.',
  ),
  mockPlan(
    3,
    'month',
    addMonths(periodStart('month', day(0)), 1),
    {},
    'Fewer things at once: the half marathon, and the garden before the frost.',
  ),
)

/** The heading a note shows: its title, else its first line. */
export function noteTitle(n: Note): string {
  if (n.title.trim()) return n.title.trim()
  const text = plainText(n.body).trim()
  return text.split('\n')[0]?.slice(0, 120) || 'Untitled note'
}

/** The local day an instant falls on, which is what a reading is filed under. */
export function localDayOf(at: string): string {
  const d = new Date(at)
  const p = (x: number) => String(x).padStart(2, '0')
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`
}

/** The Articles shelf, which the mock library does not have until something
 *  asks for it -- a story sent to the library, or a PDF made into an item --
 *  and then keeps. */
export function articleShelf(): KindInfo {
  let shelf = kinds.find((k) => k.slug === 'article')
  if (!shelf) {
    shelf = {
      id: 'k-article',
      slug: 'article',
      name: 'Articles',
      singular: 'Article',
      icon: '\u{1f4f0}',
      color: '#0369a1',
      verbs: verbs('To read', 'Reading', 'Read', 'read'),
      fields: [
        field('url', 'Address', 'text'),
        field('author', 'Author', 'text'),
        field('publication', 'Publication', 'text'),
        field('doi', 'DOI', 'text'),
        field('volume', 'Volume', 'text'),
        field('issue', 'Issue', 'text'),
        field('pages', 'Pages', 'text'),
      ],
      source: 'none',
      progressUnit: '',
      sortOrder: kinds.length,
      builtin: true,
      visible: true,
      revision: 1,
      createdAt: new Date().toISOString(),
      updatedAt: new Date().toISOString(),
      items: 0,
      open: 0,
    }
    kinds.push(shelf)
  }
  return shelf
}

/**
 * A few of the public suffixes the backend refuses (it reads the whole Public
 * Suffix List): enough for the mock to say no the same way in a browser.
 */
const MOCK_SHARED_SUFFIXES = new Set(['co.uk', 'org.uk', 'com.au', 'github.io', 'blogspot.com'])

/**
 * `jatayu_core::agent::sites::normalize_site`: an address or a host as the
 * host it names -- lower-case, no scheme, credentials, port, path, trailing
 * dot or `www.` -- and a refusal for what is not a host with a dot in it, or
 * is a suffix everybody registers under.
 */
export function mockNormalizeSite(input: string): string {
  const invalid = () =>
    new VaultError('invalid', `${JSON.stringify(input.trim())} is not a website's address`)
  let rest = input.trim()
  // A scheme only at the start: `good.example/go?to=https://evil.example`
  // names good.example.
  const scheme = /^[a-z][a-z0-9+.-]*:\/\//i.exec(rest)
  if (scheme) rest = rest.slice(scheme[0].length)
  const end = rest.search(/[/?#]/)
  if (end >= 0) rest = rest.slice(0, end)
  const at = rest.lastIndexOf('@')
  if (at >= 0) rest = rest.slice(at + 1)
  const colon = rest.lastIndexOf(':')
  if (colon >= 0 && /^\d*$/.test(rest.slice(colon + 1))) rest = rest.slice(0, colon)
  let host = rest
    .replace(/^(\*\.)+/, '')
    .replace(/\.+$/, '')
    .toLowerCase()
  if (host.startsWith('www.')) host = host.slice(4)
  if (!host || host.length > 253 || !host.includes('.')) throw invalid()
  const labelsOk = host
    .split('.')
    .every((l) => l.length > 0 && l.length <= 63 && !/^-|-$/.test(l) && /^[a-z0-9-]+$/.test(l))
  if (!labelsOk) throw invalid()
  if (MOCK_SHARED_SUFFIXES.has(host)) {
    throw new VaultError(
      'invalid',
      `${host} is shared by many unrelated websites; add the website itself, such as example.${host}`,
    )
  }
  return host
}

/** `Vault::trust_site`: add the host `site` names, unless already covered. */
export function mockTrustSite(site: string): AgentSettings {
  const host = mockNormalizeSite(site)
  const sites = agentSettings.safeSites ?? []
  if (!sitesCover(sites, host)) {
    setAgentSettings({ ...agentSettings, safeSites: [...sites, host] })
  }
  return agentSettings
}

/** `Vault::allow_own_browser_site`: add the one host `site` names. */
export function mockAllowOwnBrowserSite(site: string): AgentSettings {
  const host = mockNormalizeSite(site)
  const sites = agentSettings.ownBrowserSites ?? []
  if (!sites.includes(host)) {
    setAgentSettings({ ...agentSettings, ownBrowserSites: [...sites, host] })
  }
  return agentSettings
}

export const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms))

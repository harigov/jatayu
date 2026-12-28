// State for Health.
//
// A sibling of `money.svelte.ts` and `screentime.svelte.ts`. Everything here
// goes through `api` -- the mock backend (`mock-health.ts`) stands in for the
// vault and the shell in a browser.
//
// The public names below are the contract `components/Health*.svelte` are
// written against: each name and signature was laid down before the bodies
// were (docs/plans/health.md, "The contract"). Members added since are
// marked as such in their own comments.
//
// What is loaded follows what is on screen: Today reads `health_today`, a
// range pane (activity, sleep, vitals, nutrition) its range, the medication,
// condition and record panes their lists. The catalogue, settings and
// sources are small and every pane needs them, so they are always read.
//
// Rules that shape it (Money's and Screen time's):
//
//   1. Every navigation reloads through a `latest()` generation, so when the
//      range is stepped three times quickly only the last answer lands.
//   2. Deleting -- samples, a medication, a condition, a document -- asks
//      first, through `question`, which `App.svelte` draws.
//   3. What somebody's body and medicines are is theirs. The assistant is
//      told the pane and the range, and the id of a record that is open --
//      never a value, a medication's name or a diagnosis in words. And
//      nothing in here writes a value, a name or a document's text to a log.

import { SvelteSet } from 'svelte/reactivity'
import { api, fileUrl } from '../api'
import { addFiles } from '../files/files'
import { figureRuns, type FigureRun } from '../ui/figure'
import { dateFormat, plural } from '../format'
import {
  DEFAULT_UNITS,
  HEALTH_ACCENT,
  METRICS,
  MUSCLES,
  blankSet,
  copySet,
  VITALS_METRICS,
  bucketFor,
  dayInstants,
  digitsFor,
  formatMetric,
  isGlucoseCondition,
  isPhoneApp,
  newId,
  newMeal,
  newMedication,
  newSession as freshSession,
  openSession,
  ownExerciseInfo,
  rangeLabel as labelOfRange,
  rangeOf,
  loggedExercise,
  recomputeSessionTimes,
  stepAnchor,
  toDisplay as convert,
  unitFor,
  type LoggedExercise,
  formatNumber,
  fromLifted,
  liftingUnit,
  toLifted,
} from './health'
import { mealDay, mealMoment } from './meals'
import { notify } from '../ui/notify.svelte'
import { seen, type Seen, type Showing } from '../shell/onscreen'
import { phoneSync } from '../phone/phonesync.svelte'
import { pref } from '../prefs'
import { localZone } from '../screentime/screentime'
import { app, errorMessage, handle, isLocked, quietly } from '../state.svelte'
import { latest } from '../store/latest'
import { guardedRefresh } from '../store/refresh'
import { addDays, localeWeekStart, todayIso } from '../time'
import { tracking } from '../trackers/tracking.svelte'
import type {
  ActivityDay,
  Allergy,
  BodyCheckin,
  BodyCheckinId,
  BodyEstimate,
  CheckinPhoto,
  Condition,
  ConditionId,
  ConditionReport,
  DayTimeline,
  DocKind,
  Dose,
  DoseStatus,
  DueDose,
  FileId,
  Food,
  FoodHit,
  FoodMatch,
  GlucoseReport,
  HealthDashboard,
  HealthDay,
  HealthDocument,
  HealthDocumentId,
  HealthEntry,
  HealthKeysInfo,
  HealthSettings,
  HealthSource,
  HealthSourceId,
  ImportStatus,
  HealthIngestReport,
  LabResult,
  ConnectorInfo,
  HealthConnect,
  SignInFields,
  LabTrend,
  Latest,
  ExerciseInfo,
  Muscle,
  OwnExercise,
  TrainingRoutine,
  TrainingSummary,
  WorkoutZones,
  WorkSet,
  ManualReading,
  Meal,
  MealId,
  MealResponse,
  Medication,
  MindSummary,
  MedicationId,
  Metric,
  MetricEntry,
  MicroInfo,
  NutritionDay,
  PhotoView,
  RuleAlert,
  SeriesQuery,
  SeriesResult,
  SleepNight,
  Stat,
  SupplementLabel,
  TemplateChoice,
  TemplateInfo,
  TemplateKey,
  VisitBrief,
  Workout,
  WorkoutDetail,
  WorkoutId,
} from '../types'
import { VaultError } from '../types'

/** The panes of the app, as the sidebar lists them. */
export const HEALTH_VIEWS = [
  'today',
  'activity',
  'training',
  'sleep',
  'mind',
  'vitals',
  'nutrition',
  'medications',
  'conditions',
  'records',
] as const
export type HealthView = (typeof HEALTH_VIEWS)[number]

/** How wide a range pane's window is. */
export const HEALTH_RANGES = ['week', 'month', 'quarter', 'year'] as const
export type HealthRange = (typeof HEALTH_RANGES)[number]

/** A destructive act waiting to hear yes or no -- shaped for `ChoiceDialog`,
 *  as Money's and Screen time's are. */
export interface HealthQuestion {
  title: string
  body: string
  confirm: string
  /** Run on yes. */
  run: () => Promise<void>
  /** A second, alternative yes ("Delete with its results"), if any. */
  alternative?: { label: string; run: () => Promise<void> } | null
}

/** What `logDose` may say beyond the medication. */
export interface DoseOptions {
  status?: DoseStatus
  /** When it was taken; now when absent. */
  at?: string
  /** The due time it answers. */
  scheduledAt?: string | null
  amount?: number | null
  note?: string
}

/** What reading a check-in's photos answered: the estimate, the files kept for
 *  the check-in, and why it could not be read. `cancelled` is a read the
 *  dialog stopped waiting for. */
export interface CheckinEstimate {
  estimate: BodyEstimate | null
  photos: CheckinPhoto[]
  error: string | null
  cancelled: boolean
}

/** The panes whose content is a window of days, stepped back and forward. */
export const HEALTH_RANGE_VIEWS: readonly HealthView[] = [
  'activity',
  'sleep',
  'vitals',
  'nutrition',
]

/**
 * Which pane was last open, how wide a window the range panes show, and the
 * metric Vitals has open -- remembered on this device: chrome, not a fact
 * about the vault. Read in the constructor, so the app does not draw Today
 * and visibly flip.
 */
const viewPref = pref<HealthView>(
  'jatayu.health.view',
  (raw) => HEALTH_VIEWS.find((v) => v === raw) ?? 'today',
  'today',
)
const rangePref = pref<HealthRange>(
  'jatayu.health.range',
  (raw) => HEALTH_RANGES.find((r) => r === raw) ?? 'week',
  'week',
)
const vitalsPref = pref<Metric>(
  'jatayu.health.vitals',
  (raw) => METRICS.find((m) => m === raw) ?? 'resting_heart_rate',
  'resting_heart_rate',
)

/**
 * At most one reload a minute for samples arriving. A phone pushes every
 * hour and an import a batch at a time, so without this a long import would
 * read the pane again for every batch.
 */
const LIVE_EVERY_MS = 60_000
/**
 * How long a full read stays good enough to draw again on the way back into
 * the app, unasked. A change made elsewhere meanwhile marks the store stale
 * (`live.svelte.ts`, `samplesArrived`), so this only has to cover writes
 * nothing announces -- and the doses due now, which move with the clock.
 */
const FRESH_MS = 60_000
/** How often a running Apple import is asked how far it has got. */
const IMPORT_POLL_MS = 2_000
/** The days of doses and rule alerts the Medications pane looks back over. */
const RECENT_DAYS = 30
/** The days a diabetes dashboard's glucose report (and its AGP) covers. */
const GLUCOSE_DAYS = 14
/** A PDF's text layer is read for the first pages only, and no more than
 *  this much of it is sent: a lab report is a few pages. */
const MAX_PDF_PAGES = 40
const MAX_PDF_CHARS = 120_000
/** A text layer shorter than this is a scan with a few stray marks, not text. */
const MIN_PDF_CHARS = 40

/** Said when the model could not read the photos, with the way forward. */
const CHECKIN_UNREADABLE =
  'Jatayu couldn’t read the photos. Set the sizes yourself, or try other photos.'

/**
 * The text layer of a PDF, read with the pdf.js the attachment viewer
 * already bundles -- lazily, so none of it is loaded until somebody asks for
 * a document to be read. `undefined` for a scan (no text layer to speak of),
 * a protected file, or anything that could not be read at all: the model is
 * sent the pages as pictures instead.
 */
async function pdfText(file: FileId): Promise<string | undefined> {
  try {
    const response = await fetch(fileUrl(file))
    if (!response.ok) return undefined
    const bytes = new Uint8Array(await response.arrayBuffer())
    const { openPdf } = await import('../reader/pdf')
    const task = openPdf(bytes)
    try {
      const doc = await task.promise
      const pages: string[] = []
      let length = 0
      for (let n = 1; n <= Math.min(doc.numPages, MAX_PDF_PAGES) && length < MAX_PDF_CHARS; n++) {
        const content = await (await doc.getPage(n)).getTextContent()
        let text = ''
        for (const item of content.items) {
          if ('str' in item) text += item.hasEOL ? `${item.str}\n` : `${item.str} `
        }
        pages.push(text.trim())
        length += text.length
      }
      const all = pages.join('\n\n').trim()
      return all.length < MIN_PDF_CHARS ? undefined : all.slice(0, MAX_PDF_CHARS)
    } finally {
      void task.destroy()
    }
  } catch {
    return undefined
  }
}

/** What to read again after a write. */
type Reload = 'pane' | 'basics' | 'both' | 'none'

/** A copy of a workout and its sets that can be edited without touching what
 *  is on screen. */
function plainWorkout(workout: Workout): Workout {
  return {
    ...workout,
    exercises: (workout.exercises ?? []).map((log) => ({
      ...log,
      sets: log.sets.map((set) => ({ ...set })),
    })),
  }
}

class HealthState {
  // ── navigation ───────────────────────────────────────────────────────

  view = $state<HealthView>('today')
  /** The day Today and the day overlay show, `YYYY-MM-DD`. */
  date = $state<string>(todayIso())
  /** The window the range panes show, and the day inside it they step from. */
  range = $state<HealthRange>('week')
  anchor = $state<string>(todayIso())
  /** The metric the Vitals pane has open. */
  vitalsMetric = $state<Metric>('resting_heart_rate')
  conditionId = $state<ConditionId | null>(null)
  documentId = $state<HealthDocumentId | null>(null)
  workoutId = $state<WorkoutId | null>(null)

  loaded = $state(false)
  busy = $state(false)
  error = $state<string | null>(null)
  question = $state.raw<HealthQuestion | null>(null)

  // ── always loaded ────────────────────────────────────────────────────

  catalog = $state<MetricEntry[]>([])
  /** The vitamins, minerals and other nutrients the vault measures, in its
   *  order; the same list the catalogue carries beside the metrics. */
  micros = $state<MicroInfo[]>([])
  /** The body's check-ins, oldest first. They shape the dashboard's body, so
   *  they are read with the basics rather than only on one pane. */
  bodyCheckins = $state<BodyCheckin[]>([])
  settings = $state<HealthSettings | null>(null)
  sources = $state<HealthSource[]>([])
  keys = $state<HealthKeysInfo | null>(null)
  importStatus = $state<ImportStatus | null>(null)
  /** What every connector says of itself, read with the sources: the cards,
   *  the sign-in forms and the import sections are drawn from it. */
  connectors = $state<ConnectorInfo[]>([])
  /** What the last sign-in was refused with, in the service's words, for the
   *  form that asked; empty when it worked. */
  connectError = $state('')
  /** What each imported connector's last file brought, by connector id. */
  importReports = $state<Record<string, HealthIngestReport>>({})
  /** Why each imported connector's last file could not be imported. */
  importErrors = $state<Record<string, string>>({})

  /** Connectors the service fetches from, to sign in to. */
  fetchedConnectors = $derived(this.connectors.filter((c) => c.way === 'fetched' && c.signIn))
  /** Connectors whose files are imported, each with a section of its own. */
  importedConnectors = $derived(this.connectors.filter((c) => c.way === 'imported' && c.import))

  /** What one connector says of itself; absent for an id this build does not
   *  know (a plugin that was removed). */
  connectorInfo(id: string): ConnectorInfo | undefined {
    return this.connectors.find((c) => c.id === id)
  }

  // ── per pane ─────────────────────────────────────────────────────────

  today = $state<HealthDay | null>(null)
  /** Everything the dashboard draws, in one answer. */
  dashboard = $state<HealthDashboard | null>(null)
  /** How many days the dashboard's trends cover. */
  dashboardDays = $state<7 | 30 | 90>(30)
  timeline = $state<DayTimeline | null>(null)
  activity = $state<ActivityDay[]>([])
  workouts = $state<Workout[]>([])
  workout = $state<WorkoutDetail | null>(null)
  workoutZones = $state<WorkoutZones | null>(null)
  training = $state<TrainingSummary | null>(null)
  trainingSessions = $state<Workout[]>([])
  /** Exercises already resolved in this window, by id, for the logger and
   *  the workout detail. */
  exerciseInfo = $state<Record<string, ExerciseInfo>>({})
  /** The session the workout logger has open, if any. */
  logger = $state<Workout | null>(null)
  /** The finished session whose summary is on screen, if any. */
  sessionSummary = $state<Workout | null>(null)
  sleep = $state<SleepNight[]>([])
  mind = $state<MindSummary | null>(null)
  healthEntries = $state<HealthEntry[]>([])
  series = $state<SeriesResult | null>(null)
  latest = $state<Latest[]>([])
  glucose = $state<GlucoseReport | null>(null)
  meals = $state<Meal[]>([])
  nutrition = $state<NutritionDay[]>([])
  foods = $state<Food[]>([])
  medications = $state<Medication[]>([])
  doses = $state<Dose[]>([])
  dosesDue = $state<DueDose[]>([])
  alerts = $state<RuleAlert[]>([])
  allergies = $state<Allergy[]>([])
  conditions = $state<Condition[]>([])
  templates = $state<TemplateInfo[]>([])
  conditionReport = $state<ConditionReport | null>(null)
  labs = $state<LabResult[]>([])
  labTrends = $state<LabTrend[]>([])
  documents = $state<HealthDocument[]>([])

  // ── editors ──────────────────────────────────────────────────────────
  //
  // `create` opens one of these on the pane that is showing; the editors
  // are components that read them. A save of the same record closes it.

  /** The meal the sheet has open, if any. */
  editingMeal = $state<Meal | null>(null)
  /** It is in the vault already, and not one being logged. */
  editingStored = $state(false)
  /** The last month's meals, for the ones to offer again. Read as the sheet opens. */
  recentMeals = $state.raw<Meal[]>([])
  /** The doses of the days round the sheet's meal. Its own, since `doses` holds
   *  only what the pane on screen reads. */
  mealDoses = $state<Dose[]>([])
  /** The day `mealDoses` was read round; empty until it has been. */
  mealDosesDay = $state('')
  /** The supplements whose chip in the sheet is being seen to. */
  mealDosing = new SvelteSet<MedicationId>()
  /** The medication the Medications pane's editor has open, if any. */
  editingMedication = $state<Medication | null>(null)
  /** Whether the dialog that types in one reading is open. */
  readingOpen = $state(false)
  /** Whether the body check-in dialog is open. */
  checkinOpen = $state(false)

  // -- added after the skeleton ---------------------------------------------
  /** The second line of a pair: the diastolic series when `vitalsMetric` is
   *  the systolic one, so blood pressure is drawn as the two numbers it is. */
  seriesSecond = $state<SeriesResult | null>(null)
  /** How often a running import is asked how far it has got. A field so a
   *  test does not have to wait two seconds a poll. */
  pollMs = IMPORT_POLL_MS

  /** Which load is the current one, per thing loaded. */
  #basicsGen = latest()
  #settingsGen = latest()
  #paneGen = latest()
  #keysGen = latest()
  #workoutGen = latest()
  #importGen = latest()
  #checkinsGen = latest()
  #mealDosesGen = latest()
  /** The Dashboard's day read for a card while another pane is on screen. */
  #dashboardGen = latest()
  /** The one `ensureDashboard` in flight, which every card mounting shares. */
  #dashboardLoad: Promise<void> | null = null
  /** When `ensureDashboard` last read the Dashboard's day itself. */
  #dashboardAt = 0
  /** Pane loads and writes in flight, so `busy` lasts until the last answers. */
  #loads = 0
  /** When samples arriving last caused a reload. See `LIVE_EVERY_MS`. */
  #liveAt = 0
  /**
   * Set when a change arrived while Health was off screen, or changes may
   * have been missed: the next `start` reads in full. See `markStale`.
   */
  stale = false
  /** When the last full read began. See `start`. */
  #loadedAt = 0
  /** The day `date` and `anchor` were last put on, so a window left open past
   *  midnight moves them on when Health is opened again. */
  #today = todayIso()
  /** Read once: `localeWeekStart` builds an `Intl.Locale`, and `from`/`to`
   *  are read on every render. */
  #weekStart = localeWeekStart()
  /** Writes sent and not yet answered, so the close handshake can wait. */
  #writes = new Set<Promise<unknown>>()
  /** The timer between two asks of a running import. Armed only by an
   *  import, and cleared when it ends and when the vault locks. */
  #importTimer: ReturnType<typeof setTimeout> | null = null
  /** Writes of the workout logger, one at a time, each change saved as soon
   *  as it is made. A change made while one is saving waits for its answer so
   *  a merge that moves the session onto another workout is kept. */
  #loggerQueue: { apply: (workout: Workout) => void; resolve: (saved: Workout | null) => void }[] =
    []
  #loggerBusy = false
  #loggerPending = 0
  #loggerWaiters: (() => void)[] = []
  #loggerGen = 0
  /** Files uploaded for the check-in being filled in, until it is saved or
   *  cancelled. */
  #pendingCheckinPhotos: CheckinPhoto[] = []
  /** A read the dialog stopped waiting for. */
  #checkinRun = 0

  constructor() {
    // Registered once, here, as Money's are: the view calls `start` on
    // every mount.
    app.onLock(() => this.reset())
    app.onFlush(() => this.flush())
    this.view = viewPref.get()
    this.range = rangePref.get()
    this.vitalsMetric = vitalsPref.get()
  }

  // ── derived ──────────────────────────────────────────────────────────

  /** First and last day of the range on screen. */
  get from(): string {
    return rangeOf(this.range, this.anchor, this.#weekStart).from
  }
  get to(): string {
    return rangeOf(this.range, this.anchor, this.#weekStart).to
  }
  /** "Last 7 days", "Last 3 months", "3–9 Nov" -- and on Today, the day on
   *  screen: "Today", "Yesterday", "Mon 3 Nov". */
  get rangeLabel(): string {
    if (this.view === 'today') return this.#dayLabel(this.date)
    return labelOfRange(this.range, this.from, this.to, todayIso())
  }
  /** Is the range on screen the current one (nothing to step forward to)? */
  get atPresent(): boolean {
    return this.view === 'today' ? this.date >= todayIso() : this.to >= todayIso()
  }
  get document(): HealthDocument | null {
    return this.documents.find((d) => d.id === this.documentId) ?? null
  }
  get condition(): Condition | null {
    return this.conditions.find((c) => c.id === this.conditionId) ?? null
  }
  /** The newest body check-in, or null when the person has not checked in. */
  get latestCheckin(): BodyCheckin | null {
    let best: BodyCheckin | null = null
    let bestAt = -Infinity
    for (const checkin of this.bodyCheckins) {
      const at = Date.parse(checkin.at)
      if (!Number.isFinite(at)) continue
      if (!best || at >= bestAt) {
        best = checkin
        bestAt = at
      }
    }
    return best
  }
  /** The colour the window tints itself while Health is open. */
  get accent(): string {
    return HEALTH_ACCENT
  }

  /**
   * What is on screen, for the assistant -- see `onscreen.ts`.
   *
   * The pane and the range in the interface's own words, and the id of a
   * record that is open. Never a value, a medication's or a diagnosis's
   * name, or a document's title: those are the person's, and the service
   * looks each id up from the vault when it describes it. The labels on
   * the references are as plain as the words: they are drawn above the
   * composer, where nobody should have to see "Metformin" read out.
   */
  get showing(): Showing {
    const day = this.#dayWords(this.date)
    const span = this.#rangeWords()
    const where: Record<HealthView, string> = {
      today: `their health summary for ${day}`,
      activity: `their activity and workouts for ${span}`,
      training: 'their training, recent sessions, personal bests and training load',
      sleep: `their sleep for ${span}`,
      mind: 'their mood, meditation, mood questionnaires, aches and injuries',
      vitals: `their vitals for ${span}`,
      nutrition: `their meals and nutrition for ${span}`,
      medications: 'their medications, when each is due, and their allergies',
      conditions: 'their conditions and care plans',
      records: 'their medical records and lab results',
    }
    // A record counts as open only where it is drawn, and only once the
    // vault has it: a medication being typed in is not yet anything to look up.
    const open: Seen[] = []
    if (this.view === 'activity') open.push(...seen('workout', this.workoutId, 'A workout'))
    if (this.view === 'conditions') open.push(...seen('condition', this.conditionId, 'A condition'))
    if (this.view === 'records') {
      open.push(...seen('healthDocument', this.documentId, 'A medical document'))
    }
    if (this.view === 'nutrition' && this.editingMeal) {
      const id = this.editingMeal.id
      if (this.meals.some((m) => m.id === id)) open.push(...seen('meal', id, 'A meal'))
    }
    if (this.view === 'medications' && this.editingMedication) {
      const id = this.editingMedication.id
      if (this.medications.some((m) => m.id === id)) {
        open.push(...seen('medication', id, 'A medication'))
      }
    }
    return { view: where[this.view], open }
  }

  metricInfo(metric: Metric): MetricEntry | undefined {
    return this.catalog.find((m) => m.metric === metric)
  }
  /** The unit `metric` is shown in under the person's settings. */
  displayUnit(metric: Metric): string {
    return unitFor(metric, this.#unitsNow(), this.catalog)
  }
  /** A canonical value converted and formatted with its unit: "72 bpm",
   *  "81.4 kg", "6.1 mmol/L". */
  display(metric: Metric, value: number): string {
    return formatMetric(metric, value, this.#unitsNow(), this.catalog)
  }
  /** `display`, taken apart into number and unit runs, for a tile that
   *  draws the units small. */
  figure(metric: Metric, value: number): FigureRun[] {
    return figureRuns(this.display(metric, value))
  }
  /** The same value converted, without the unit, for an input -- rounded to
   *  what `display` shows, so what is edited is what was read. */
  toDisplay(metric: Metric, value: number): number {
    const shown = convert(metric, value, this.#unitsNow())
    const scale = 10 ** digitsFor(metric, this.#unitsNow())
    return Math.round(shown * scale) / scale
  }

  /** How values are shown: the person's choice, or the defaults before the
   *  settings are read. */
  #unitsNow() {
    return this.settings?.units ?? DEFAULT_UNITS
  }

  /** "Today", "Yesterday", "Mon 3 Nov" (with the year when it is not this one's). */
  #dayLabel(day: string): string {
    const today = todayIso()
    if (day === today) return 'Today'
    if (day === addDays(today, -1)) return 'Yesterday'
    const at = new Date(`${day}T12:00:00`)
    return dateFormat({
      weekday: 'short',
      day: 'numeric',
      month: 'short',
      year: day.slice(0, 4) === today.slice(0, 4) ? undefined : 'numeric',
    }).format(at)
  }

  /** The day, lower-cased where it is a word: "today", "Mon 3 Nov". */
  #dayWords(day: string): string {
    const label = this.#dayLabel(day)
    return label === 'Today' || label === 'Yesterday' ? label.toLowerCase() : label
  }

  /** The range on screen as it reads in a sentence. */
  #rangeWords(): string {
    const label = labelOfRange(this.range, this.from, this.to, todayIso())
    return label.startsWith('Last ') ? `the ${label.toLowerCase()}` : label
  }

  // ── lifecycle ────────────────────────────────────────────────────────

  /** Called when the app is opened. Loads the catalogue, settings, sources
   *  and the key's state, and whatever the pane on screen needs -- unless all
   *  that was read in the last minute, today, and nothing has marked it stale
   *  since, when what is here is simply drawn again. */
  async start(): Promise<void> {
    if (!app.supportsHealth) return
    // A window left open past midnight: what was today moves on with it.
    const today = todayIso()
    const newDay = today !== this.#today
    if (this.date === this.#today) this.date = today
    if (this.anchor === this.#today) this.anchor = today
    this.#today = today
    const now = Date.now()
    if (this.loaded && !this.stale && !newDay && now - this.#loadedAt < FRESH_MS) return
    this.stale = false
    await Promise.all([this.reload(), this.#loadKeys(), this.#loadImport()])
    if (app.screen === 'main') {
      this.loaded = true
      this.#loadedAt = now
    }
  }

  /**
   * What a Health card needs, wherever it is placed: Health started, and the
   * Dashboard's day read even while another pane is the one on screen -- a
   * card on the Overview draws from it while Health was left on Sleep.
   * Every card on a page calls this as it mounts, so the calls share one
   * load rather than each starting their own.
   */
  ensureDashboard(): Promise<void> {
    if (!app.supportsHealth) return Promise.resolve()
    this.#dashboardLoad ??= this.#loadDashboard().finally(() => (this.#dashboardLoad = null))
    return this.#dashboardLoad
  }

  async #loadDashboard(): Promise<void> {
    // Taken before `start`, which clears `stale` when it re-reads the pane
    // Health was left on -- and that read is not the Dashboard's day.
    const wasStale = this.stale
    await this.start()
    // The Dashboard pane is the one on screen: `start` read it.
    if (this.view === 'today' || app.screen !== 'main') return
    const fresh = Date.now() - this.#dashboardAt < FRESH_MS
    if (this.today && this.dashboard && fresh && !wasStale) return
    await guardedRefresh(
      this.#dashboardGen,
      async (isCurrent) => {
        await this.#read('today', isCurrent)
        if (isCurrent()) this.#dashboardAt = Date.now()
      },
      { onError: (e) => quietly(e) },
    )
  }

  /**
   * What the live router calls instead of reloading while Health is off
   * screen: the next `start` reads in full rather than drawing what it has.
   */
  markStale(): void {
    this.stale = true
  }

  /** Read again whatever is on screen. */
  async reload(): Promise<void> {
    if (!app.supportsHealth) return
    // An answer that arrives after a lock must not fill the screen back in.
    if (app.screen !== 'main') return
    await Promise.all([this.#loadBasics(false), this.#loadPane(false)])
  }

  /** Pull to refresh: what "Sync now" does when this phone sends its health
   *  data, then a read of whatever is on screen. The promise settles when
   *  both have, so the spinner lasts as long as the fetch. */
  async refreshNow(): Promise<void> {
    if (phoneSync.here && phoneSync.status?.health.enabled) await phoneSync.sync()
    await Promise.all([this.reload(), this.reloadSources()])
  }

  /** Forget everything (the vault locked). The pane, the window and the
   *  metric stay: they are chrome. What was measured, taken and eaten is
   *  exactly what a lock exists to put away. */
  reset(): void {
    for (const gen of [
      this.#basicsGen,
      this.#settingsGen,
      this.#paneGen,
      this.#keysGen,
      this.#workoutGen,
      this.#importGen,
      this.#checkinsGen,
      this.#dashboardGen,
      this.#mealDosesGen,
    ]) {
      gen.next()
    }
    this.#stopPolling()
    this.#loads = 0
    this.#liveAt = 0
    this.question = null
    this.loaded = false
    this.stale = false
    this.#loadedAt = 0
    this.#dashboardAt = 0
    this.busy = false
    this.error = null
    this.#today = todayIso()
    this.date = this.#today
    this.anchor = this.#today
    this.conditionId = null
    this.documentId = null
    this.workoutId = null
    this.editingMeal = null
    this.editingMedication = null
    this.readingOpen = false
    this.checkinOpen = false
    this.#checkinRun += 1
    this.#pendingCheckinPhotos = []
    this.catalog = []
    this.micros = []
    this.bodyCheckins = []
    this.settings = null
    this.sources = []
    this.connectors = []
    this.importReports = {}
    this.importErrors = {}
    this.connectError = ''
    this.keys = null
    this.importStatus = null
    this.today = null
    this.dashboard = null
    this.timeline = null
    this.activity = []
    this.workouts = []
    this.workout = null
    this.workoutZones = null
    this.training = null
    this.trainingSessions = []
    this.exerciseInfo = {}
    this.sessionSummary = null
    this.#clearLogger()
    this.sleep = []
    this.mind = null
    this.healthEntries = []
    this.series = null
    this.seriesSecond = null
    this.latest = []
    this.glucose = null
    this.meals = []
    this.recentMeals = []
    this.mealDoses = []
    this.mealDosesDay = ''
    this.mealDosing.clear()
    this.nutrition = []
    this.foods = []
    this.medications = []
    this.doses = []
    this.dosesDue = []
    this.alerts = []
    this.allergies = []
    this.conditions = []
    this.templates = []
    this.conditionReport = null
    this.labs = []
    this.labTrends = []
    this.documents = []
  }

  /** Wait for anything outstanding. Part of the close handshake. */
  async flush(): Promise<void> {
    await Promise.allSettled([...this.#writes])
  }

  /**
   * Samples arrived from the phone or an import: reload what shows them, at
   * most once a minute -- and only if what is on screen would show anything
   * new: a window that reaches today, or today's own page. With the app off
   * screen, what it would show on the way back is behind, so the next
   * `start` reads in full.
   */
  samplesArrived(): Promise<void> | undefined {
    if (!this.loaded || app.screen !== 'main') return undefined
    const today = todayIso()
    const showsToday =
      (this.view === 'today' && this.date === today) ||
      (HEALTH_RANGE_VIEWS.includes(this.view) && this.from <= today && this.to >= today) ||
      (this.view === 'conditions' && this.conditionId !== null)
    if (!showsToday) return undefined
    // Not on screen, or in a window hidden in the tray: read in full on the
    // way back instead (`start`, or the live router's catch-up).
    if (app.section !== 'health' || document.visibilityState === 'hidden') {
      this.stale = true
      return undefined
    }
    const now = Date.now()
    if (now - this.#liveAt < LIVE_EVERY_MS) return undefined
    this.#liveAt = now
    // Sources too: what a push brings includes when it was last heard from.
    return Promise.all([this.#loadPane(true), this.#loadBasics(true)]).then(() => undefined)
  }

  /** The app bar's "new" in Health: log a meal on Nutrition, add a
   *  medication on Medications, a reading elsewhere. */
  create(): void {
    if (this.view === 'nutrition') {
      const { at, slot } = mealMoment(new Date(), this.date)
      this.openMeal({ ...newMeal(at), slot })
    } else if (this.view === 'training') {
      void this.startSession()
    } else if (this.view === 'medications') {
      const last = this.medications.reduce((n, m) => Math.max(n, m.sortOrder + 1), 0)
      this.editingMedication = newMedication(last)
    } else {
      this.readingOpen = true
    }
  }

  // ── navigation ───────────────────────────────────────────────────────

  setView(view: HealthView): void {
    if (view === this.view) return
    this.view = view
    viewPref.set(view)
    void this.#loadPane(true)
  }

  setRange(range: HealthRange): void {
    if (range === this.range) return
    this.range = range
    rangePref.set(range)
    // A window reaching past today is cut back to the one holding today.
    if (this.from > todayIso()) this.anchor = todayIso()
    if (HEALTH_RANGE_VIEWS.includes(this.view)) void this.#loadPane(true)
  }

  /** How many days the dashboard's trends cover: 7, 30 or 90. */
  setDashboardDays(days: 7 | 30 | 90): void {
    if (days === this.dashboardDays) return
    this.dashboardDays = days
    if (this.view === 'today') void this.#loadPane(true)
  }

  /** One window back (-1) or forward (+1) -- on Today, one day. */
  step(delta: -1 | 1): void {
    const today = todayIso()
    if (this.view === 'today') return this.stepDay(delta)
    if (!HEALTH_RANGE_VIEWS.includes(this.view)) return
    if (delta > 0 && this.atPresent) return
    const next = stepAnchor(this.range, this.anchor, delta)
    // Forward into the window holding today lands on today, not on the same
    // weekday next week.
    this.anchor = next > today ? today : next
    void this.#loadPane(true)
  }

  /** The day before or after: the dashboard's, and the meals'. Nutrition has
   *  both, a day of meals and a stretch in its chart's own card, and it is the
   *  day that its bar and the keys step. */
  stepDay(delta: -1 | 1): void {
    this.setDate(addDays(this.date, delta))
  }

  goToday(): void {
    const today = todayIso()
    this.anchor = today
    this.date = today
    if (
      this.view === 'today' ||
      this.view === 'conditions' ||
      HEALTH_RANGE_VIEWS.includes(this.view)
    ) {
      void this.#loadPane(true)
    }
  }

  /** Show one day: Today's page, and the day overlay on a condition. */
  setDate(date: string): void {
    const today = todayIso()
    const next = date > today ? today : date
    if (next === this.date) return
    this.date = next
    if (this.view === 'today' || this.view === 'conditions') void this.#loadPane(true)
  }

  setVitalsMetric(metric: Metric): void {
    if (metric === this.vitalsMetric) return
    this.vitalsMetric = metric
    vitalsPref.set(metric)
    if (this.view === 'vitals') void this.#loadPane(true)
  }

  /** Open a condition, or close it (`null`). Opening one from anywhere goes
   *  to the pane it is drawn on. */
  openCondition(id: ConditionId | null): void {
    this.conditionId = id
    if (id && this.view !== 'conditions') this.setView('conditions')
    else if (this.view === 'conditions') void this.#loadPane(true)
  }

  /** Open a document, or close it (`null`). Opening one from anywhere goes
   *  to the pane it is drawn on. */
  openDocument(id: HealthDocumentId | null): void {
    this.documentId = id
    if (id && this.view !== 'records') this.setView('records')
  }

  /** Show Nutrition on one day -- the day itself and the window that holds
   *  it, so its meals are read. For a link from another app, to the meal a
   *  file belongs to. */
  openMealDay(date: string): void {
    const today = todayIso()
    const day = date > today ? today : date
    this.date = day
    this.anchor = day
    if (this.view === 'nutrition') void this.#loadPane(true)
    else this.setView('nutrition')
  }

  /** Open a workout, or close it (`null`). Opening one from anywhere goes to
   *  the pane it is drawn on. */
  openWorkout(id: WorkoutId | null): void {
    this.workoutId = id
    if (id && this.view !== 'activity') this.setView('activity')
    void this.#loadWorkout()
  }

  // ── readings and workouts ────────────────────────────────────────────

  async addReading(reading: ManualReading): Promise<boolean> {
    if (!app.supportsHealth) return false
    const plain = $state.snapshot(reading)
    if (!plain.tz) plain.tz = localZone()
    const done = await this.#drop('Couldn’t save the reading', () => api.addHealthReading(plain))
    if (done) this.readingOpen = false
    return done
  }

  /** Asks first. `from` and `to` are instants. */
  deleteSamples(metric: Metric, from: string, to: string, label: string): void {
    this.#confirm(
      `Delete ${label}?`,
      'This deletes every reading of it in that period, from every source, forever. ' +
        'A phone or import that sends them again won’t bring them back.',
      'Delete',
      async () => {
        const gone = await this.#save('Couldn’t delete the readings', () =>
          api.deleteHealthSamples(metric, from, to),
        )
        if (gone !== null) {
          notify.info(
            gone === 0 ? 'Nothing was recorded then.' : `Deleted ${plural(gone, 'reading')}.`,
            {
              key: 'health-deleted',
            },
          )
        }
      },
    )
  }

  async saveWorkout(workout: Workout): Promise<Workout | null> {
    if (!app.supportsHealth) return null
    const sentId = workout.id
    const plain = { ...$state.snapshot(workout), updatedAt: new Date().toISOString() }
    const saved = await this.#save('Couldn’t save the workout', () => api.saveWorkout(plain))
    if (saved) this.#adoptWorkout(sentId, saved)
    return saved
  }

  /**
   * The vault has answered a workout save. It may answer a different workout
   * than the one sent -- a logged session overlapping a watch's strength
   * workout is moved onto it and the logged row deleted -- so whatever holds
   * the open workout updates to the id it gave back.
   */
  #adoptWorkout(sentId: WorkoutId, saved: Workout): void {
    const replace = (list: Workout[]): Workout[] => {
      const next = list.filter((w) => w.id !== sentId || sentId === saved.id)
      const at = next.findIndex((w) => w.id === saved.id)
      if (at >= 0) next[at] = saved
      else next.push(saved)
      return next
    }
    if (this.workouts.length > 0) this.workouts = replace(this.workouts)
    if (this.trainingSessions.length > 0 || (saved.exercises?.length ?? 0) > 0) {
      const next = this.trainingSessions.filter((w) => w.id !== sentId || sentId === saved.id)
      const at = next.findIndex((w) => w.id === saved.id)
      if (at >= 0) next[at] = saved
      else if ((saved.exercises?.length ?? 0) > 0) next.unshift(saved)
      this.trainingSessions = next
    }
    if (this.workout && this.workout.workout.id === sentId) {
      this.workout = { ...this.workout, workout: saved }
    }
    if (this.workoutId === sentId && sentId !== saved.id) this.workoutId = saved.id
  }

  deleteWorkout(workout: Workout): void {
    const id = workout.id
    this.#confirm(
      'Delete this workout?',
      'This deletes the workout forever. Its heart rate and energy readings stay.',
      'Delete',
      async () => {
        if (await this.#drop('Couldn’t delete the workout', () => api.deleteWorkout(id))) {
          if (this.workoutId === id) this.openWorkout(null)
        }
      },
    )
  }

  // ── training and the workout logger ─────────────────────────────────
  //
  // Added for the Training view. The logger's changes are queued one save at
  // a time: each is shown at once, then sent, and if the vault answers with
  // a different workout (a merge onto a watch's strength workout) the next
  // save continues from that one -- its id, times and exercises -- rather
  // than from the copy the interface started with.

  /** What weights lifted are shown in; body weight has its own unit. */
  get liftingUnit(): 'kg' | 'lb' {
    return liftingUnit(this.#unitsNow())
  }

  /** Kilograms lifted in the shown unit, not rounded. */
  lifted(kg: number): number {
    return toLifted(kg, this.#unitsNow())
  }

  /** "80 kg": a lifted weight, rounded as weights are. */
  showLifted(kg: number): string {
    return `${formatNumber(this.lifted(kg), 1)} ${this.liftingUnit}`
  }

  /** A lifted weight in the shown unit, back in kilograms for storage. */
  weightKg(value: number): number {
    return Math.round(fromLifted(value, this.#unitsNow()) * 1000) / 1000
  }

  setLiftingUnit(unit: 'kg' | 'lb'): void {
    const units = this.settings?.units
    if (units) this.patchSettings({ units: { ...units, lifting: unit } })
  }

  /** A warm-up set, after the ones there are and before those that count. */
  addWarmupToSession(which: LoggedExercise): Promise<Workout | null> {
    return this.#enqueueSession((workout) => {
      const log = loggedExercise(workout, which)
      if (!log) return
      log.sets ??= []
      const first = log.sets.findIndex((set) => set.kind !== 'warmup')
      const at = first < 0 ? log.sets.length : first
      const before = log.sets[at - 1]
      log.sets.splice(at, 0, before ? copySet(before) : blankSet('warmup'))
    })
  }

  /** Search the bundled exercise library, own exercises included. */
  async searchExercises(
    query: string,
    muscle: Muscle | null = null,
    commonOnly = false,
    limit = 30,
  ): Promise<ExerciseInfo[]> {
    if (!app.supportsHealth) return []
    try {
      const rows = await api.exerciseLibrary(query.trim() || null, muscle, commonOnly, limit)
      this.#cacheExercises(rows)
      return rows
    } catch (e) {
      await this.#fail(e, 'Couldn’t search the exercises')
      return []
    }
  }

  /** An exercise already known here: a result picked earlier or one of the
   *  person's own. */
  exerciseFor(id: string): ExerciseInfo | undefined {
    const known = this.exerciseInfo[id]
    if (known) return known
    const own = this.settings?.exercises.find((e) => e.id === id)
    return own ? ownExerciseInfo(own) : undefined
  }

  #cacheExercises(rows: readonly ExerciseInfo[]): void {
    if (rows.length === 0) return
    const next = { ...this.exerciseInfo }
    for (const row of rows) next[row.id] = row
    this.exerciseInfo = next
  }

  /** Look one exercise up by its id and logged name, remembering it. */
  async loadExercise(id: string, name = ''): Promise<ExerciseInfo | null> {
    const known = this.exerciseFor(id)
    if (known) return known
    if (!app.supportsHealth) return null
    try {
      const rows = await api.exerciseLibrary(name.trim() || id, null, false, 10)
      const found =
        rows.find((e) => e.id === id) ??
        (name ? rows.find((e) => e.name.toLowerCase() === name.toLowerCase()) : undefined) ??
        null
      if (found) this.#cacheExercises([found])
      return found
    } catch (e) {
      await quietly(e)
      return null
    }
  }

  /** The exercises of the recent sessions, newest first and once each. */
  async recentExercises(): Promise<ExerciseInfo[]> {
    const seen = new Set<string>()
    const out: ExerciseInfo[] = []
    const sessions = [...this.trainingSessions].sort(
      (a, b) => Date.parse(b.start) - Date.parse(a.start),
    )
    for (const workout of sessions) {
      for (const log of workout.exercises ?? []) {
        if (seen.has(log.exercise)) continue
        seen.add(log.exercise)
        const info = await this.loadExercise(log.exercise, log.name)
        if (info) out.push(info)
      }
    }
    return out
  }

  /** The working sets of the last session before this one that logged the
   *  exercise, for the logger's "last time" hints. */
  previousSets(exercise: string, excludeWorkoutId: string | null = null): WorkSet[] {
    const exclude = new Set([excludeWorkoutId, this.logger?.id].filter((id): id is string => !!id))
    const sessions = [...this.trainingSessions, ...this.workouts]
      .filter((w) => !w.hidden && !exclude.has(w.id) && (w.exercises?.length ?? 0) > 0)
      .sort((a, b) => Date.parse(b.start) - Date.parse(a.start))
    for (const workout of sessions) {
      const log = (workout.exercises ?? []).find((e) => e.exercise === exercise)
      if (log && log.sets.length > 0) {
        const working = log.sets.filter((s) => s.kind !== 'warmup')
        return (working.length > 0 ? working : log.sets).map((s) => ({ ...s }))
      }
    }
    return []
  }

  /** The muscles a workout's exercises work, primary first, in the library's
   *  order. Resolves exercises it does not know yet. */
  async musclesForWorkout(workout: Workout): Promise<Muscle[]> {
    const primary = new Set<Muscle>()
    const secondary = new Set<Muscle>()
    for (const log of workout.exercises ?? []) {
      const info = await this.loadExercise(log.exercise, log.name)
      if (!info) continue
      for (const m of info.primary) primary.add(m)
      for (const m of info.secondary) secondary.add(m)
    }
    const out: Muscle[] = []
    for (const m of MUSCLES) if (primary.has(m)) out.push(m)
    for (const m of MUSCLES) if (!primary.has(m) && secondary.has(m)) out.push(m)
    return out
  }

  async saveOwnExercise(exercise: OwnExercise): Promise<OwnExercise | null> {
    if (!app.supportsHealth) return null
    const plain = $state.snapshot(exercise)
    const saved = await this.#save(
      'Couldn’t save the exercise',
      () => api.saveOwnExercise(plain),
      'basics',
    )
    if (saved) this.#cacheExercises([ownExerciseInfo(saved)])
    return saved
  }

  async deleteOwnExercise(id: string): Promise<boolean> {
    if (!app.supportsHealth) return false
    const done = await this.#drop(
      'Couldn’t delete the exercise',
      () => api.deleteOwnExercise(id),
      'basics',
    )
    if (done) {
      const next = { ...this.exerciseInfo }
      delete next[id]
      this.exerciseInfo = next
    }
    return done
  }

  async saveRoutine(routine: TrainingRoutine): Promise<TrainingRoutine | null> {
    if (!app.supportsHealth) return null
    const plain = $state.snapshot(routine)
    plain.name = plain.name.trim()
    return this.#save('Couldn’t save the workout', () => api.saveTrainingRoutine(plain), 'basics')
  }

  deleteRoutine(routine: TrainingRoutine): void {
    const id = routine.id
    this.#confirm(
      `Delete “${routine.name}”?`,
      'It’s removed from your saved workouts. Workouts you logged from it stay.',
      'Delete',
      async () => {
        await this.#drop(
          'Couldn’t delete the saved workout',
          () => api.deleteTrainingRoutine(id),
          'basics',
        )
      },
    )
  }

  /** Open the logger: resume the open session when there is one, else start
   *  a new one. */
  async startSession(): Promise<Workout | null> {
    if (!app.supportsHealth) return null
    if (this.logger) return this.logger
    this.sessionSummary = null
    const today = todayIso()
    const span = dayInstants(addDays(today, -2), today)
    let recent: Workout[] = []
    try {
      recent = await api.listWorkouts(span.from, new Date().toISOString())
    } catch (e) {
      await this.#fail(e, 'Couldn’t open the workout')
      return null
    }
    const open = openSession(recent, new Date())
    const session = open ? plainWorkout(open) : freshSession()
    this.logger = session
    this.#loggerGen++
    return session
  }

  /** Close the logger without a summary. Every change is already saved. */
  async closeSession(): Promise<void> {
    if (!this.logger) return
    await this.#loggerSettled()
    if (!this.logger) return
    this.#loggerGen++
    this.logger = null
    if (this.view === 'training') await this.#loadPane(true)
  }

  /** Finish the session, closing the logger and keeping its summary on
   *  screen. */
  async finishSession(): Promise<Workout | null> {
    if (!this.logger) return null
    await this.#loggerSettled()
    if (!this.logger) return null
    const done = plainWorkout(this.logger)
    this.#loggerGen++
    this.logger = null
    if ((done.exercises?.length ?? 0) === 0) {
      this.sessionSummary = null
      if (this.view === 'training') await this.#loadPane(true)
      return done
    }
    if (this.view === 'training') await this.#loadPane(true)
    this.sessionSummary = done
    return done
  }

  dismissSummary(): void {
    this.sessionSummary = null
  }

  addExerciseToSession(exercise: ExerciseInfo | OwnExercise): Promise<Workout | null> {
    if (!this.logger) return Promise.resolve(null)
    const info = 'category' in exercise ? exercise : ownExerciseInfo(exercise)
    this.#cacheExercises([info])
    return this.#enqueueSession((workout) => {
      workout.exercises ??= []
      if (!workout.exercises.some((log) => log.exercise === info.id)) {
        workout.exercises.push({ exercise: info.id, name: info.name, sets: [], note: '' })
      }
    })
  }

  removeExerciseFromSession(which: LoggedExercise): Promise<Workout | null> {
    return this.#enqueueSession((workout) => {
      const gone = loggedExercise(workout, which)
      workout.exercises = (workout.exercises ?? []).filter((log) => log !== gone)
    })
  }

  /** Add a set to an exercise; without one given, copy the last set. */
  addSetToSession(which: LoggedExercise, set?: WorkSet): Promise<Workout | null> {
    return this.#enqueueSession((workout) => {
      const log = loggedExercise(workout, which)
      if (!log) return
      log.sets ??= []
      const last = log.sets[log.sets.length - 1]
      log.sets.push(
        set ? { ...set, doneAt: set.doneAt ?? null } : last ? copySet(last) : blankSet(),
      )
    })
  }

  updateSetInSession(
    which: LoggedExercise,
    index: number,
    patch: Partial<WorkSet>,
  ): Promise<Workout | null> {
    return this.#enqueueSession((workout) => {
      const log = loggedExercise(workout, which)
      const set = log?.sets[index]
      if (!log || !set) return
      log.sets[index] = { ...set, ...patch }
    })
  }

  /** Tick a set off, or untick it. Ticking stamps `doneAt` at `at` (now by
   *  default), which moves the session's start and end. */
  setSetDone(
    which: LoggedExercise,
    index: number,
    done = true,
    at: Date = new Date(),
  ): Promise<Workout | null> {
    return this.updateSetInSession(which, index, { doneAt: done ? at.toISOString() : null })
  }

  setSetWarmup(which: LoggedExercise, index: number, warmup: boolean): Promise<Workout | null> {
    return this.#enqueueSession((workout) => {
      const set = loggedExercise(workout, which)?.sets[index]
      if (!set) return
      if (warmup) set.kind = 'warmup'
      else if (set.kind === 'warmup') set.kind = 'working'
    })
  }

  removeSetFromSession(which: LoggedExercise, index: number): Promise<Workout | null> {
    return this.#enqueueSession((workout) => {
      const log = loggedExercise(workout, which)
      if (!log || !log.sets[index]) return
      log.sets.splice(index, 1)
      if (log.sets.length === 0) {
        workout.exercises = (workout.exercises ?? []).filter((e) => e !== log)
      }
    })
  }

  #enqueueSession(change: (workout: Workout) => void): Promise<Workout | null> {
    const current = this.logger
    if (!current) return Promise.resolve(null)
    this.#loggerPending += 1
    const result = new Promise<Workout | null>((resolve) => {
      this.#loggerQueue.push({ apply: change, resolve })
      change(current)
      recomputeSessionTimes(current)
    })
    void this.#drainSession()
    return result
  }

  #resolveBatch(
    batch: { apply: (workout: Workout) => void; resolve: (saved: Workout | null) => void }[],
    saved: Workout | null,
  ): void {
    if (batch.length === 0) return
    this.#loggerPending = Math.max(0, this.#loggerPending - batch.length)
    for (const item of batch) item.resolve(saved)
  }

  #settleLogger(): void {
    if (this.#loggerBusy || this.#loggerQueue.length > 0 || this.#loggerPending > 0) return
    for (const done of this.#loggerWaiters.splice(0)) done()
  }

  #loggerSettled(): Promise<void> {
    if (!this.#loggerBusy && this.#loggerQueue.length === 0 && this.#loggerPending === 0) {
      return Promise.resolve()
    }
    return new Promise((resolve) => this.#loggerWaiters.push(resolve))
  }

  #clearLogger(): void {
    this.logger = null
    this.#loggerGen++
    const queued = this.#loggerQueue
    this.#loggerQueue = []
    this.#loggerPending = 0
    this.#loggerBusy = false
    for (const item of queued) item.resolve(null)
    for (const done of this.#loggerWaiters.splice(0)) done()
  }

  async #drainSession(): Promise<void> {
    if (this.#loggerBusy) return
    if (!this.logger || this.#loggerQueue.length === 0) {
      this.#settleLogger()
      return
    }
    this.#loggerBusy = true
    const token = this.#loggerGen
    const batch = this.#loggerQueue
    this.#loggerQueue = []
    const plain = plainWorkout(this.logger)
    plain.updatedAt = new Date().toISOString()
    const saved = await this.#save(
      'Couldn’t save the workout',
      () => api.saveWorkout(plain),
      'none',
    )
    if (token !== this.#loggerGen) {
      this.#resolveBatch(batch, null)
      this.#loggerBusy = false
      return
    }
    if (!saved) {
      const queued = this.#loggerQueue
      this.#loggerQueue = []
      this.#resolveBatch(batch, null)
      this.#resolveBatch(queued, null)
      this.#loggerBusy = false
      this.#settleLogger()
      return
    }
    if (this.#loggerQueue.length === 0) {
      this.logger = plainWorkout(saved)
      this.#adoptWorkout(plain.id, saved)
      this.#resolveBatch(batch, this.logger)
    } else {
      // New changes arrived while this was saving. Continue from the answered
      // workout -- it may have a new id and moved exercises -- and replay the
      // changes it has not seen on top of it.
      const base = plainWorkout(saved)
      for (const item of this.#loggerQueue) item.apply(base)
      recomputeSessionTimes(base)
      this.logger = base
      this.#adoptWorkout(plain.id, saved)
      this.#resolveBatch(batch, base)
    }
    this.#loggerBusy = false
    if (this.#loggerQueue.length > 0) void this.#drainSession()
    else this.#settleLogger()
  }

  /** Make a tracker for `metric` so it shows on the Overview and can carry
   *  a goal's target. */
  async trackOnOverview(metric: Metric, stat: Stat, name: string): Promise<void> {
    if (!app.supportsHealth) return
    const title = name.trim() || this.metricInfo(metric)?.name || 'Health'
    // Through the tracking store, so the Overview has it the moment it is made.
    const made = await tracking.addTracker(title, 'amount')
    if (!made) return
    await tracking.saveTracker({
      ...$state.snapshot(made),
      icon: 'pulse',
      source: { type: 'health', metric, stat: $state.snapshot(stat) },
    })
    notify.success('Added to Home.', { key: 'health-tracked' })
  }

  // ── medications ──────────────────────────────────────────────────────

  async saveMedication(medication: Medication): Promise<Medication | null> {
    if (!app.supportsHealth) return null
    const plain = { ...$state.snapshot(medication), updatedAt: new Date().toISOString() }
    plain.name = plain.name.trim()
    // Tags are what other medications' rules match against: spelled one way.
    plain.tags = [...new Set(plain.tags.map((t) => t.trim().toLowerCase()).filter(Boolean))]
    const saved = await this.#save('Couldn’t save the medication', () => api.saveMedication(plain))
    if (saved && this.editingMedication?.id === saved.id) this.editingMedication = null
    return saved
  }

  deleteMedication(medication: Medication): void {
    const id = medication.id
    this.#confirm(
      `Delete “${medication.name}”?`,
      'Every dose logged for it is deleted with it. To keep the history, stop it instead.',
      'Delete',
      async () => {
        const done = await this.#drop('Couldn’t delete the medication', () =>
          api.deleteMedication(id),
        )
        if (done && this.editingMedication?.id === id) this.editingMedication = null
      },
    )
  }

  async logDose(medicationId: MedicationId, options: DoseOptions = {}): Promise<Dose | null> {
    if (!app.supportsHealth) return null
    const now = new Date().toISOString()
    // Where the person is as they log it, at the time it answers for.
    const answers = new Date(options.scheduledAt ?? options.at ?? now)
    const dose: Dose = {
      id: newId(),
      medicationId,
      scheduledAt: options.scheduledAt ?? null,
      at: options.at ?? now,
      offsetMin: -answers.getTimezoneOffset(),
      status: options.status ?? 'taken',
      amount: options.amount ?? null,
      origin: 'manual',
      note: options.note ?? '',
      key: '',
      hidden: false,
      createdAt: now,
      updatedAt: now,
    }
    // On screen first: the due time it answers shows as done at once, and is
    // put back if the vault refuses.
    for (const list of [this.dosesDue, this.today?.dosesDue ?? []]) {
      const due = list.find(
        (d) => d.medicationId === medicationId && !d.dose && d.dueAt === dose.scheduledAt,
      )
      if (due) due.dose = dose
    }
    this.mealDoses = [...this.mealDoses, dose]
    const saved = await this.#save('Couldn’t save the dose', () => api.logDose(dose))
    // What the vault answered, in place of what was drawn; nothing after a lock.
    this.mealDoses = this.mealDoses.flatMap((d) => (d.id !== dose.id ? [d] : saved ? [saved] : []))
    // A refusal reads the screen back as the vault has it.
    if (saved === null) await this.#loadPane(true)
    return saved
  }

  async deleteDose(dose: Dose): Promise<void> {
    if (!app.supportsHealth) return
    const id = dose.id
    for (const list of [this.dosesDue, this.today?.dosesDue ?? []]) {
      for (const due of list) if (due.dose?.id === id) due.dose = null
    }
    this.doses = this.doses.filter((d) => d.id !== id)
    const held = this.mealDoses.find((d) => d.id === id)
    this.mealDoses = this.mealDoses.filter((d) => d.id !== id)
    const done = await this.#drop('Couldn’t delete the dose', () => api.deleteDose(id))
    if (!done) {
      if (held && app.screen === 'main') this.mealDoses = [...this.mealDoses, held]
      await this.#loadPane(true)
    }
  }

  /** Read the doses round `day`, the day of the sheet's meal. */
  async loadMealDoses(day: string): Promise<void> {
    if (!app.supportsHealth || !day) return
    const token = this.#mealDosesGen.next()
    this.mealDosesDay = ''
    // A day each side, for a meal eaten in another time zone.
    const span = dayInstants(addDays(day, -1), addDays(day, 1))
    try {
      const doses = await api.listDoses(span.from, span.to)
      if (!this.#mealDosesGen.isCurrent(token)) return
      this.mealDoses = doses
      this.mealDosesDay = day
    } catch (e) {
      if (isLocked(e)) await handle(e)
      else await quietly(e)
    }
  }

  /** The dose of `medicationId` taken at `at`, among the sheet's. By instant, not
   *  by string: the vault writes `…:00Z` where the browser wrote `…:00.000Z`. */
  mealDose(medicationId: MedicationId, at: string): Dose | undefined {
    const when = Date.parse(at)
    return this.mealDoses.find(
      (d) =>
        d.medicationId === medicationId &&
        !d.hidden &&
        d.status === 'taken' &&
        Date.parse(d.at) === when,
    )
  }

  /** A supplement's chip in the sheet: log its dose at the meal's time, or take
   *  it back. One press at a time, so that two can't log two. */
  async toggleMealDose(medicationId: MedicationId, at: string): Promise<void> {
    if (this.mealDosing.has(medicationId)) return
    this.mealDosing.add(medicationId)
    try {
      const dose = this.mealDose(medicationId, at)
      if (dose) await this.deleteDose(dose)
      else await this.logDose(medicationId, { at })
    } finally {
      this.mealDosing.delete(medicationId)
    }
  }

  async saveAllergy(allergy: Allergy): Promise<Allergy | null> {
    if (!app.supportsHealth) return null
    const plain = { ...$state.snapshot(allergy), updatedAt: new Date().toISOString() }
    plain.substance = plain.substance.trim()
    return this.#save('Couldn’t save the allergy', () => api.saveAllergy(plain))
  }

  deleteAllergy(allergy: Allergy): void {
    const id = allergy.id
    this.#confirm(
      `Delete “${allergy.substance}”?`,
      'It’s taken off your list of allergies.',
      'Delete',
      async () => {
        await this.#drop('Couldn’t delete the allergy', () => api.deleteAllergy(id))
      },
    )
  }

  // ── conditions ───────────────────────────────────────────────────────

  async applyTemplate(key: TemplateKey, choice: TemplateChoice): Promise<Condition | null> {
    if (!app.supportsHealth) return null
    const plain = $state.snapshot(choice)
    const made = await this.#save(
      'Couldn’t add the condition',
      () => api.applyConditionTemplate(key, plain),
      'none',
    )
    if (made) {
      // Open what was just made.
      this.conditionId = made.id
      await this.#loadPane(true)
    }
    return made
  }

  async saveCondition(condition: Condition): Promise<Condition | null> {
    if (!app.supportsHealth) return null
    const plain = { ...$state.snapshot(condition), updatedAt: new Date().toISOString() }
    plain.name = plain.name.trim()
    return this.#save('Couldn’t save the condition', () => api.saveCondition(plain))
  }

  /** Asks first, offering to remove the trackers its plan made. */
  deleteCondition(condition: Condition): void {
    const id = condition.id
    const remove = async (removeTrackers: boolean) => {
      const done = await this.#drop('Couldn’t delete the condition', () =>
        api.deleteCondition(id, removeTrackers),
      )
      if (done && this.conditionId === id) this.openCondition(null)
    }
    this.#confirm(
      `Delete “${condition.name}”?`,
      'Its targets and tests are deleted. Your medications, results, readings and documents stay.',
      'Delete',
      () => remove(false),
      condition.plan.trackerIds.length > 0
        ? { label: 'Delete and remove its trackers', run: () => remove(true) }
        : undefined,
    )
  }

  async visitBrief(conditionId: ConditionId | null, since: string): Promise<VisitBrief | null> {
    if (!app.supportsHealth) return null
    return this.#save(
      'Couldn’t write the summary',
      () => api.healthVisitBrief(conditionId, since, localZone()),
      'none',
    )
  }

  // ── labs and documents ───────────────────────────────────────────────

  async saveLab(lab: LabResult): Promise<LabResult | null> {
    if (!app.supportsHealth) return null
    const plain = { ...$state.snapshot(lab), updatedAt: new Date().toISOString() }
    return this.#save('Couldn’t save the result', () => api.saveLab(plain))
  }

  deleteLab(lab: LabResult): void {
    const id = lab.id
    this.#confirm(
      `Delete the ${lab.name} result?`,
      'The result is deleted. The document it came from stays.',
      'Delete',
      async () => {
        await this.#drop('Couldn’t delete the result', () => api.deleteLab(id))
      },
    )
  }

  /**
   * Add the files to Files -- sealed, as Health's, so they are the vault's
   * to keep -- and make one document of them. The catalog is what holds a
   * page now, so a document is only made once every file the person chose
   * has arrived: a half-made one would be missing pages nobody knew to look
   * for. What did arrive for a document that could not be made goes to the
   * Files trash, rather than sitting there with nothing using it.
   */
  async addDocument(
    files: File[],
    title: string,
    kind: DocKind,
    date?: string | null,
  ): Promise<HealthDocument | null> {
    if (!app.supportsHealth || files.length === 0) return null
    const name = title.trim() || files[0]?.name.replace(/\.[^.]+$/, '') || 'Document'
    return this.#save('Couldn’t add the document', async () => {
      const entries = await addFiles(files, { origin: 'health', encrypted: true })
      try {
        if (entries.length < files.length) {
          throw new Error(
            entries.length === 0
              ? 'Couldn’t add the files.'
              : `Only ${entries.length} of ${files.length} files could be added.`,
          )
        }
        return await api.addHealthDocument(
          name,
          kind,
          date ?? null,
          entries.map((e) => e.id),
        )
      } catch (e) {
        await this.discardFiles(entries.map((e) => e.id))
        throw e
      }
    })
  }

  /**
   * Put files that were added for something that never used them in the
   * Files trash. Best effort and quiet: the failure being cleaned up after
   * has been said already, and a file that stays is in Files, where it can
   * be deleted like any other.
   */
  async discardFiles(ids: FileId[]): Promise<void> {
    if (ids.length === 0) return
    try {
      await api.trashFiles(ids)
    } catch {
      // Left where it is.
    }
  }

  async saveDocument(document: HealthDocument): Promise<HealthDocument | null> {
    if (!app.supportsHealth) return null
    const plain = { ...$state.snapshot(document), updatedAt: new Date().toISOString() }
    plain.title = plain.title.trim()
    return this.#save('Couldn’t save the document', () => api.saveHealthDocument(plain))
  }

  /** Asks first, offering to delete the results accepted from it too. */
  deleteDocument(document: HealthDocument): void {
    const id = document.id
    const remove = async (deleteLabs: boolean) => {
      const done = await this.#drop('Couldn’t delete the document', () =>
        api.deleteHealthDocument(id, deleteLabs),
      )
      if (done && this.documentId === id) this.openDocument(null)
    }
    const hasResults = this.labs.some((l) => l.documentId === id)
    this.#confirm(
      `Delete “${document.title}”?`,
      hasResults
        ? 'The document is deleted. Its pages move to Recently deleted in Files, where you can restore them. Saved results stay.'
        : 'The document is deleted. Its pages move to Recently deleted in Files, where you can restore them.',
      'Delete',
      () => remove(false),
      hasResults ? { label: 'Delete with its results', run: () => remove(true) } : undefined,
    )
  }

  /** Read lab results out of it with the model. A PDF's text layer is read
   *  here (pdf.js) and sent along; a scan's pages go as pictures. */
  async extractDocument(id: HealthDocumentId): Promise<void> {
    if (!app.supportsHealth) return
    const known = this.documents.find((d) => d.id === id)
    const before = known?.extraction
    // On screen first: it is being read.
    if (known) known.extraction = 'running'
    const done = await this.#save(
      'Couldn’t read the document',
      async () => {
        const doc = known ?? (await api.getHealthDocument(id))
        const pdf = doc.files.find((f) => f.mime === 'application/pdf')
        const text = pdf ? await pdfText(pdf.file) : undefined
        return api.extractHealthDocument(id, text)
      },
      'none',
    )
    if (done) {
      const at = this.documents.findIndex((d) => d.id === id)
      if (at >= 0) this.documents[at] = done
    } else if (known && before) {
      known.extraction = before
    }
    // A failed read leaves the document as the vault has it, with its error.
    await this.#loadPane(true)
  }

  /** Save the reviewed results and clear them from the pending list. */
  async acceptLabs(id: HealthDocumentId, labs: LabResult[]): Promise<void> {
    if (!app.supportsHealth) return
    const plain = $state.snapshot(labs)
    const saved = await this.#save('Couldn’t save the results', () =>
      api.acceptDocumentLabs(id, plain),
    )
    if (saved) {
      notify.success(`Saved ${plural(saved.length, 'result')}.`, { key: 'health-accepted' })
    }
  }

  /** An address the viewer can open one of a document's pages at. Only a file
   *  the document lists is given one. */
  documentFileUrl(document: HealthDocument, file: FileId): string {
    return document.files.some((f) => f.file === file) ? fileUrl(file) : ''
  }

  // ── nutrition ────────────────────────────────────────────────────────

  async searchFoods(query: string): Promise<FoodHit[]> {
    const text = query.trim()
    if (!app.supportsHealth || !text) return []
    try {
      return await api.searchFoods(text)
    } catch (e) {
      await this.#fail(e, 'Couldn’t search for food')
      return []
    }
  }

  /** The USDA table's foods for a meal item's name: what fills its vitamins
   *  and minerals when the table's match is right. */
  async searchFoodReferences(query: string, limit = 8): Promise<FoodMatch[]> {
    const text = query.trim()
    if (!app.supportsHealth || !text) return []
    try {
      return await api.searchFoodReferences(text, limit)
    } catch (e) {
      await this.#fail(e, 'Couldn’t search the foods')
      return []
    }
  }

  async lookupBarcode(code: string): Promise<FoodHit | null> {
    const text = code.trim()
    if (!app.supportsHealth || !text) return null
    try {
      return await api.lookupBarcode(text)
    } catch (e) {
      await this.#fail(e, 'Couldn’t look up the barcode')
      return null
    }
  }

  async saveFood(food: Food): Promise<Food | null> {
    if (!app.supportsHealth) return null
    const plain = { ...$state.snapshot(food), updatedAt: new Date().toISOString() }
    plain.name = plain.name.trim()
    // On screen at once, since only Nutrition reads the foods again, and put back
    // if the vault refuses.
    const was = this.foods.find((f) => f.id === plain.id)
    this.#putFood(plain.id, plain)
    const saved = await this.#save('Couldn’t save the food', () => api.saveFood(plain))
    if (app.screen === 'main') this.#putFood(plain.id, saved ?? was)
    return saved
  }

  /** Have `food` where the food `id` is in the list, or take that one out. */
  #putFood(id: string, food: Food | undefined): void {
    const rest = this.foods.filter((f) => f.id !== id)
    const at = this.foods.findIndex((f) => f.id === id)
    if (food) rest.splice(at < 0 ? rest.length : at, 0, food)
    this.foods = rest
  }

  deleteFood(food: Food): void {
    const id = food.id
    this.#confirm(
      `Delete “${food.name}”?`,
      'It’s removed from your foods. Meals already logged with it don’t change.',
      'Delete',
      async () => {
        await this.#drop('Couldn’t delete the food', () => api.deleteFood(id))
      },
    )
  }

  async saveMeal(meal: Meal): Promise<Meal | null> {
    if (!app.supportsHealth) return null
    const plain = { ...$state.snapshot(meal), updatedAt: new Date().toISOString() }
    plain.name = plain.name.trim()
    const saved = await this.#save('Couldn’t save the meal', () => api.saveMeal(plain))
    if (saved && this.editingMeal?.id === saved.id) this.editingMeal = null
    return saved
  }

  deleteMeal(meal: Meal): void {
    const id = meal.id
    this.#confirm(
      meal.name ? `Delete “${meal.name}”?` : 'Delete this meal?',
      meal.photo
        ? 'This deletes the meal forever. Its photo moves to Recently deleted in Files.'
        : 'This deletes the meal forever.',
      'Delete',
      async () => {
        const done = await this.#drop('Couldn’t delete the meal', () => api.deleteMeal(id))
        if (done && this.editingMeal?.id === id) this.editingMeal = null
      },
    )
  }

  /** Take back a meal that was logged a moment ago. Asks nothing: this is an Undo. */
  async dropMeal(id: MealId): Promise<void> {
    await this.#drop('Couldn’t delete the meal', () => api.deleteMeal(id))
  }

  /** Open a meal: to be logged, or one in the vault, from any app. The sheet is
   *  `MealHost`'s, and what it offers is read as it opens. */
  openMeal(meal: Meal, stored = false): void {
    if (!app.supportsHealth) return
    this.editingStored = stored
    this.editingMeal = $state.snapshot(meal)
    void this.#loadForMeal()
  }

  /** What the sheet offers besides the meal: the units and targets, their foods,
   *  the last month of meals, and the supplements that go with one, with the
   *  doses round the meal's day. */
  async #loadForMeal(): Promise<void> {
    const today = todayIso()
    const span = dayInstants(addDays(today, -30), today)
    try {
      const [settings, foods, recent, medications, micros, catalog] = await Promise.all([
        this.settings ?? api.healthSettings(),
        api.listFoods(''),
        api.listMeals(span.from, span.to),
        api.listMedications(),
        this.micros.length > 0 ? this.micros : api.nutrientCatalog(),
        // Which units "45 g" is said in, when Health has not been opened yet.
        this.catalog.length > 0 ? this.catalog : api.healthCatalog(),
        this.editingMeal ? this.loadMealDoses(mealDay(this.editingMeal)) : undefined,
      ])
      if (!this.editingMeal) return
      this.settings ??= settings
      this.foods = foods
      this.recentMeals = recent
      this.medications = medications
      if (this.micros.length === 0) this.micros = micros
      if (this.catalog.length === 0) this.catalog = catalog
    } catch (e) {
      // The sheet works without them: what is typed can still be saved.
      if (isLocked(e)) await handle(e)
      else await quietly(e)
    }
  }

  /** Read a supplement label from its photo. The picture is sealed in Files
   *  for the read and gone again afterwards: a label photo is not kept with
   *  the supplement, only what was read from it. */
  async readSupplementLabel(file: File): Promise<SupplementLabel | null> {
    if (!app.supportsHealth) return null
    return this.#save(
      'Couldn’t read the label',
      async () => {
        const [entry] = await addFiles([file], { origin: 'health', encrypted: true })
        if (!entry) throw new Error('Couldn’t add the picture.')
        try {
          return await api.readSupplementLabel(entry.id)
        } finally {
          await this.discardFiles([entry.id])
        }
      },
      'none',
    )
  }

  async mealResponse(id: MealId): Promise<MealResponse | null> {
    if (!app.supportsHealth) return null
    try {
      return await api.mealResponse(id)
    } catch (e) {
      await this.#fail(e, 'Couldn’t read the glucose around this meal')
      return null
    }
  }

  // ── body check-ins ───────────────────────────────────────────────────

  /** Read every check-in again, oldest first. */
  async loadBodyCheckins(): Promise<void> {
    await this.#loadBodyCheckins(false)
  }

  async #loadBodyCheckins(quiet: boolean): Promise<void> {
    if (!app.supportsHealth) return
    const token = this.#checkinsGen.next()
    try {
      const checkins = await api.listBodyCheckins()
      if (this.#checkinsGen.isCurrent(token)) this.bodyCheckins = checkins
    } catch (e) {
      if (quiet) await quietly(e)
      else await handle(e)
    }
  }

  async #discardPendingCheckin(): Promise<void> {
    const pending = this.#pendingCheckinPhotos
    this.#pendingCheckinPhotos = []
    if (pending.length > 0) await this.discardFiles(pending.map((p) => p.file))
  }

  /** A read overtaken while the model answered: whatever overtook it (a
   *  cancel, a new read, the vault closing) has dealt with its photos, unless
   *  they are somehow still the ones pending. A newer read's are not touched. */
  async #dropStaleRead(uploaded: CheckinPhoto[]): Promise<CheckinEstimate> {
    if (this.#pendingCheckinPhotos === uploaded) await this.#discardPendingCheckin()
    return { estimate: null, photos: [], error: null, cancelled: true }
  }

  /**
   * Upload the chosen photos (sealed, as Health's) and ask the model to read
   * them. A failed read keeps the files so the person can set sizes by hand
   * with the photos still on the check-in; cancelling puts them in the Files
   * trash.
   */
  async estimateCheckin(photos: { file: File; view: PhotoView }[]): Promise<CheckinEstimate> {
    if (!app.supportsHealth) {
      return {
        estimate: null,
        photos: [],
        error: 'This vault can’t keep health data.',
        cancelled: false,
      }
    }
    if (photos.length === 0) {
      return { estimate: null, photos: [], error: 'Choose at least one photo.', cancelled: false }
    }
    const run = ++this.#checkinRun
    await this.#discardPendingCheckin()
    if (run !== this.#checkinRun) {
      return { estimate: null, photos: [], error: null, cancelled: true }
    }
    this.#busy(1)
    const uploaded: CheckinPhoto[] = []
    try {
      for (const photo of photos) {
        const [entry] = await this.#track(
          addFiles([photo.file], { origin: 'health', encrypted: true }),
        )
        if (run !== this.#checkinRun) {
          const ids = [...uploaded.map((p) => p.file), ...(entry ? [entry.id] : [])]
          if (ids.length > 0) await this.discardFiles(ids)
          return { estimate: null, photos: [], error: null, cancelled: true }
        }
        if (!entry) {
          if (uploaded.length > 0) await this.discardFiles(uploaded.map((p) => p.file))
          return {
            estimate: null,
            photos: [],
            error: 'Couldn’t add the photos. Try again.',
            cancelled: false,
          }
        }
        uploaded.push({ file: entry.id, view: photo.view })
      }
      this.#pendingCheckinPhotos = uploaded
      try {
        const estimate = await this.#track(api.estimateBodyCheckin(uploaded))
        if (run !== this.#checkinRun) return await this.#dropStaleRead(uploaded)
        return { estimate, photos: uploaded, error: null, cancelled: false }
      } catch (e) {
        if (run !== this.#checkinRun) return await this.#dropStaleRead(uploaded)
        if (isLocked(e)) {
          await handle(e)
          return { estimate: null, photos: uploaded, error: null, cancelled: false }
        }
        // Only a read the model made nothing of is about the photos; no
        // model set up, a key refused or a timeout is said as it is.
        const unreadable =
          e instanceof VaultError && (e.code === 'unreadable' || e.code === 'not_an_image')
        return {
          estimate: null,
          photos: uploaded,
          error: unreadable ? CHECKIN_UNREADABLE : errorMessage(e),
          cancelled: false,
        }
      }
    } catch (e) {
      if (run !== this.#checkinRun) {
        const ids = uploaded.map((p) => p.file)
        if (ids.length > 0) await this.discardFiles(ids)
        return { estimate: null, photos: [], error: null, cancelled: true }
      }
      if (isLocked(e)) {
        await handle(e)
        return { estimate: null, photos: [], error: null, cancelled: false }
      }
      const ids = uploaded.map((p) => p.file)
      if (ids.length > 0) await this.discardFiles(ids)
      return {
        estimate: null,
        photos: [],
        error: `Couldn’t add the photos. ${errorMessage(e)}`,
        cancelled: false,
      }
    } finally {
      this.#busy(-1)
    }
  }

  /** Stop waiting for an estimate and put its uploaded photos in the trash. */
  cancelCheckin(): Promise<void> {
    this.#checkinRun += 1
    return this.#discardPendingCheckin()
  }

  async saveCheckin(checkin: BodyCheckin): Promise<BodyCheckin | null> {
    if (!app.supportsHealth) return null
    const plain = { ...$state.snapshot(checkin), updatedAt: new Date().toISOString() }
    plain.summary = (plain.summary ?? '').trim()
    plain.note = (plain.note ?? '').trim()
    const saved = await this.#save(
      'Couldn’t save the check-in',
      () => api.saveBodyCheckin(plain),
      'both',
    )
    if (saved) {
      const kept = new Set((saved.photos ?? []).map((p) => p.file))
      const stray = this.#pendingCheckinPhotos.map((p) => p.file).filter((id) => !kept.has(id))
      this.#pendingCheckinPhotos = []
      if (stray.length > 0) await this.discardFiles(stray)
    }
    return saved
  }

  /** Asks first. Photos kept with the check-in go to the Files trash. */
  deleteCheckin(checkin: BodyCheckin | BodyCheckinId): void {
    const id = typeof checkin === 'string' ? checkin : checkin.id
    const record =
      typeof checkin === 'string' ? this.bodyCheckins.find((c) => c.id === id) : checkin
    this.#confirm(
      'Delete this check-in?',
      (record?.photos?.length ?? 0) > 0
        ? 'This deletes the check-in forever. Its photos move to Recently deleted in Files.'
        : 'This deletes the check-in forever.',
      'Delete',
      async () => {
        await this.#drop('Couldn’t delete the check-in', () => api.deleteBodyCheckin(id), 'basics')
      },
    )
  }

  /** Save the measurements typed before a read as readings, so the model sees
   *  them, in order, stopping at the first refused. Answers how many were
   *  saved -- so a second try sends only the rest -- and why the next could
   *  not be, or null when all were. */
  async saveCheckinMeasurements(
    readings: ManualReading[],
  ): Promise<{ saved: number; error: string | null }> {
    if (readings.length === 0) return { saved: 0, error: null }
    if (!app.supportsHealth) return { saved: 0, error: 'This vault can’t keep health data.' }
    this.#busy(1)
    let saved = 0
    try {
      await this.#track(
        (async () => {
          for (const reading of readings) {
            await api.addHealthReading({ ...reading, tz: reading.tz || localZone() })
            saved += 1
          }
        })(),
      )
      return { saved, error: null }
    } catch (e) {
      if (isLocked(e)) {
        await handle(e)
        return { saved, error: null }
      }
      return { saved, error: errorMessage(e) }
    } finally {
      if (saved > 0) await this.#loadPane(true)
      this.#busy(-1)
    }
  }

  // ── mind ─────────────────────────────────────────────────────────────

  async saveHealthEntry(entry: HealthEntry): Promise<HealthEntry | null> {
    if (!app.supportsHealth) return null
    const plain = { ...$state.snapshot(entry), updatedAt: new Date().toISOString() }
    if (!plain.createdAt) plain.createdAt = plain.updatedAt
    return this.#save('Couldn’t save the entry', () => api.saveHealthEntry(plain))
  }

  async logMeditation(minutes: number, at?: string): Promise<boolean> {
    if (!app.supportsHealth) return false
    return this.#drop('Couldn’t save the session', () => api.logMeditation(minutes, at))
  }

  deleteHealthEntry(entry: HealthEntry): void {
    const id = entry.id
    const what =
      entry.kind.type === 'mood'
        ? 'this mood'
        : entry.kind.type === 'checkin'
          ? `this ${entry.kind.instrument === 'phq9' ? 'PHQ-9' : 'GAD-7'} questionnaire`
          : entry.kind.type === 'pain'
            ? 'this pain note'
            : `the injury “${entry.kind.name}”`
    this.#confirm(`Delete ${what}?`, 'This deletes it forever.', 'Delete', async () => {
      await this.#drop('Couldn’t delete the entry', () => api.deleteHealthEntry(id))
    })
  }

  // ── sources and settings ─────────────────────────────────────────────

  /** The latest height reading, in metres, for Settings' "From your
   *  readings" line; `null` when nothing has measured one. */
  async latestHeight(): Promise<number | null> {
    if (!app.supportsHealth) return null
    try {
      const [reading] = await api.healthLatest(['height'], todayIso())
      return reading?.value ?? null
    } catch (e) {
      await quietly(e)
      return null
    }
  }

  /** Save some of the settings over the ones held now; nothing before
   *  they have loaded. What each tab of Settings → Health saves with. */
  patchSettings(patch: Partial<HealthSettings>): void {
    const current = this.settings
    if (!current) return
    void this.saveSettings({ ...$state.snapshot(current), ...patch })
  }

  /** Read again what another window, or Jatayu, changed: weights are shown in
   *  their unit wherever a session is. Nothing before they were read here. */
  async reloadSettings(): Promise<void> {
    if (!app.supportsHealth || !this.settings) return
    const token = this.#settingsGen.next()
    try {
      const settings = await api.healthSettings()
      if (this.#settingsGen.isCurrent(token)) this.settings = settings
    } catch (e) {
      await quietly(e)
    }
  }

  async saveSettings(settings: HealthSettings): Promise<void> {
    if (!app.supportsHealth) return
    const plain = $state.snapshot(settings)
    // On screen first: a unit chosen changes every number at once.
    this.#settingsGen.next()
    this.settings = plain
    const done = await this.#drop(
      'Couldn’t save the settings',
      () => api.saveHealthSettings(plain),
      'both',
    )
    if (!done) await this.#loadBasics(true)
  }

  /** A source renamed or paused. Answers whether the vault took it: the
   *  phone's own source, resumed, is synced at once, and only then. */
  async saveSource(source: HealthSource): Promise<boolean> {
    if (!app.supportsHealth) return false
    const plain = { ...$state.snapshot(source), updatedAt: new Date().toISOString() }
    plain.name = plain.name.trim()
    return this.#drop('Couldn’t save the source', () => api.saveHealthSource(plain), 'basics')
  }

  /**
   * Asks first. What it brought stays.
   *
   * A source the phone app connected itself is only deleted: the vault bound
   * it to the phone's own pairing, so its `tokenId` is the id of the token
   * the whole app on that phone uses, and revoking it would unpair the phone
   * from the vault -- mail, notes and all -- rather than stop its readings.
   *
   * `afterwards` runs once the source is gone, and only then. Added for the
   * phone app: deleting this phone's own source from the phone also stops
   * the phone sending to a source that no longer exists.
   */
  deleteSource(source: HealthSource, afterwards?: () => Promise<void>): void {
    const id = source.id
    const fromPhoneApp = isPhoneApp(source.connector)
    this.#confirm(
      `Delete “${source.name}”?`,
      fromPhoneApp
        ? 'Readings from that phone stop arriving here until Health is connected again in its app. The phone stays paired, and what it already brought stays.'
        : 'It stops bringing new data. What it already brought stays.',
      'Delete',
      async () => {
        const gone = await this.#drop(
          'Couldn’t delete the source',
          () => api.deleteHealthSource(id),
          'basics',
        )
        if (gone && afterwards) await afterwards()
      },
    )
  }

  /** Read the sources (and the rest of the basics) again. Added for the
   *  phone app: the phone shell connects and feeds this phone's own source
   *  on the computer itself (`phone_enable`, `phone_sync`), so nothing here
   *  wrote it and nothing here would otherwise know to look. Quiet: a
   *  failure here is not worth a notice over the one the phone call gave. */
  async reloadSources(): Promise<void> {
    if (!app.supportsHealth || app.screen !== 'main') return
    await this.#loadBasics(true)
  }

  /** Pick an `export.zip` and import it (a shell call); polls until done. */
  async importApple(): Promise<void> {
    if (!app.supportsHealth) return
    const status = await this.#save(
      'Couldn’t start the import',
      () => api.healthImportApple(),
      'none',
    )
    // Nothing was picked.
    if (!status) return
    await this.#watchImport(status)
  }

  /**
   * Import an `export.zip` that is in Files already -- one a sync tool
   * brought from the phone -- and follow it as the picker's import is
   * followed. `trashAfter` puts the file in the Files trash once it has been
   * read. Answers whether the import began.
   */
  async importAppleFile(
    file: FileId,
    sourceId: HealthSourceId | null = null,
    trashAfter = false,
  ): Promise<boolean> {
    if (!app.supportsHealth) return false
    const status = await this.#save(
      'Couldn’t start the import',
      () => api.importAppleHealthFile(file, sourceId, trashAfter),
      'none',
    )
    if (!status) return false
    await this.#watchImport(status)
    return true
  }

  /**
   * Upload an `export.zip` from this window and import it: for a window that
   * is not on the vault's machine, which has no path to hand over and so
   * cannot use the picker. The upload is Health's, sealed; it goes to the
   * trash once the import ends, however it ends, or at once if the import
   * could not begin.
   */
  async importAppleUpload(file: File, sourceId: HealthSourceId | null = null): Promise<void> {
    if (!app.supportsHealth) return
    const status = await this.#save(
      'Couldn’t start the import',
      async () => {
        const [entry] = await addFiles([file], { origin: 'health', encrypted: true })
        if (!entry) throw new Error('Couldn’t upload the export.')
        try {
          return await api.importAppleHealthFile(entry.id, sourceId, true)
        } catch (e) {
          await this.discardFiles([entry.id])
          throw e
        }
      },
      'none',
    )
    if (status) await this.#watchImport(status)
  }

  /**
   * Sign in with a fetched connector and connect a source, or sign an
   * existing one in again (`sourceId`). Answers the service's answer: a
   * `source`, or `choices` to pick from when there is more than one thing to
   * connect. A refusal is not a notice here: the form is open and shows it
   * under the fields, from `connectError`. The fields are passed on and kept
   * nowhere.
   */
  async connectSource(args: {
    connector: string
    fields: SignInFields
    choice?: string | null
    sourceId?: HealthSourceId | null
    name?: string | null
  }): Promise<HealthConnect | null> {
    if (!app.supportsHealth) return null
    this.connectError = ''
    this.#busy(1)
    try {
      const answer = await this.#track(api.connectHealthSource(args))
      if (answer.source) await this.#refresh('both')
      return answer
    } catch (e) {
      if (isLocked(e)) await handle(e)
      else this.connectError = errorMessage(e)
      return null
    } finally {
      this.#busy(-1)
    }
  }

  /** Fetch a source now; the sources and what is on screen are read again
   *  after, so the new readings show. */
  async syncSource(id: HealthSourceId): Promise<HealthIngestReport | null> {
    if (!app.supportsHealth) return null
    return this.#save('Couldn’t get new data', () => api.syncHealthSource(id), 'both')
  }

  /** Import a file with an imported connector. Its times are in the window's
   *  own zone, so that is what the service is told. */
  async importFile(connector: string, file: File): Promise<HealthIngestReport | null> {
    if (!app.supportsHealth) return null
    this.importErrors = { ...this.importErrors, [connector]: '' }
    const { [connector]: _gone, ...rest } = this.importReports
    this.importReports = rest
    this.#busy(1)
    try {
      const content = await file.text()
      const tz = Intl.DateTimeFormat().resolvedOptions().timeZone
      const report = await this.#track(api.importHealthFile(connector, content, tz))
      this.importReports = { ...this.importReports, [connector]: report }
      await this.#refresh('both')
      return report
    } catch (e) {
      if (isLocked(e)) await handle(e)
      else this.importErrors = { ...this.importErrors, [connector]: errorMessage(e) }
      return null
    } finally {
      this.#busy(-1)
    }
  }

  async cancelImport(): Promise<void> {
    if (!app.supportsHealth) return
    await this.#drop('Couldn’t stop the import', () => api.cancelAppleImport(), 'none')
    const status = await this.#readImport()
    if (status) await this.#watchImport(status)
  }

  async saveKeys(fdcKey: string): Promise<void> {
    if (!app.supportsHealth) return
    const key = fdcKey.trim()
    if (!key) return
    const done = await this.#drop('Couldn’t save the key', () => api.saveHealthKeys(key), 'none')
    if (done) {
      await this.#loadKeys()
      notify.success('Food database key saved.', { key: 'health-keys' })
    }
  }

  async clearKeys(): Promise<void> {
    if (!app.supportsHealth) return
    const done = await this.#drop('Couldn’t remove the key', () => api.clearHealthKeys(), 'none')
    if (done) await this.#loadKeys()
  }

  // ── asking ───────────────────────────────────────────────────────────

  /**
   * Ask before something that cannot be taken back. One question at a time:
   * a second replaces the first, which is answered no by never being run.
   * The question is gone from the screen before what it asked runs, so a
   * slow delete is not asked again by a second click.
   */
  #confirm(
    title: string,
    body: string,
    confirm: string,
    run: () => Promise<void>,
    alternative?: { label: string; run: () => Promise<void> },
  ): void {
    const question: HealthQuestion = {
      title,
      body,
      confirm,
      run: async () => {
        if (this.question === question) this.question = null
        await run()
      },
      alternative: alternative
        ? {
            label: alternative.label,
            run: async () => {
              if (this.question === question) this.question = null
              await alternative.run()
            },
          }
        : null,
    }
    this.question = question
  }

  // ── writing ──────────────────────────────────────────────────────────

  /** Keep a write in view until it settles. See `flush`. */
  #track<T>(write: Promise<T>): Promise<T> {
    this.#writes.add(write)
    const done = () => this.#writes.delete(write)
    void write.then(done, done)
    return write
  }

  /** A failure, said: a lock goes to the lock screen, anything else is a
   *  notice. What failed is named; the vault's own sentence follows. */
  async #fail(e: unknown, what: string): Promise<void> {
    if (isLocked(e)) {
      await handle(e)
      return
    }
    notify.error(what, { body: errorMessage(e), key: 'health-failed' })
  }

  /** What was touched, read again. */
  async #refresh(reload: Reload): Promise<void> {
    if (reload === 'none') return
    await Promise.all([
      reload === 'basics' || reload === 'both' ? this.#loadBasics(true) : undefined,
      reload === 'pane' || reload === 'both' ? this.#loadPane(true) : undefined,
    ])
  }

  /**
   * One write: tracked, said if it fails, and what it touched read again.
   * Answers what the vault answered, or `null` when it did not.
   */
  async #save<T>(what: string, work: () => Promise<T>, reload: Reload = 'pane'): Promise<T | null> {
    this.#busy(1)
    try {
      const value = await this.#track(work())
      await this.#refresh(reload)
      return value
    } catch (e) {
      await this.#fail(e, what)
      return null
    } finally {
      this.#busy(-1)
    }
  }

  /** A write that answers nothing worth keeping: did it work? */
  async #drop(
    what: string,
    work: () => Promise<unknown>,
    reload: Reload = 'pane',
  ): Promise<boolean> {
    const done = await this.#save(
      what,
      async () => {
        await work()
        return true
      },
      reload,
    )
    return done === true
  }

  /** `busy` stays on until the last read or write answers. */
  #busy(by: 1 | -1): void {
    this.#loads = Math.max(0, this.#loads + by)
    this.busy = this.#loads > 0
  }

  // ── importing ────────────────────────────────────────────────────────

  async #readImport(): Promise<ImportStatus | null> {
    try {
      const status = await api.appleImportStatus()
      this.importStatus = status
      return status
    } catch (e) {
      await quietly(e)
      return null
    }
  }

  /** On `start`: an import begun before this window was opened is still an
   *  import, and is asked after like one. */
  async #loadImport(): Promise<void> {
    const status = await this.#readImport()
    if (status?.state === 'running') await this.#watchImport(status)
  }

  /**
   * Keep asking how a running import is going, every `pollMs`, until it is
   * not running. The timer exists only while an import does: it is armed
   * here, cleared when the import ends, when another begins and when the
   * vault locks.
   */
  async #watchImport(status: ImportStatus): Promise<void> {
    this.#stopPolling()
    const token = this.#importGen.next()
    this.importStatus = status
    if (status.state === 'running') {
      this.#schedulePoll(token)
      return
    }
    await this.#importEnded(status)
  }

  #schedulePoll(token: number): void {
    this.#importTimer = setTimeout(() => {
      this.#importTimer = null
      void this.#poll(token)
    }, this.pollMs)
  }

  async #poll(token: number): Promise<void> {
    if (!this.#importGen.isCurrent(token)) return
    let status: ImportStatus
    try {
      status = await api.appleImportStatus()
    } catch (e) {
      // Locked, or the shell went away: stop asking.
      if (this.#importGen.isCurrent(token)) await this.#fail(e, 'Couldn’t follow the import')
      return
    }
    if (!this.#importGen.isCurrent(token)) return
    this.importStatus = status
    if (status.state === 'running') {
      this.#schedulePoll(token)
      return
    }
    await this.#importEnded(status)
  }

  /** It finished, failed or was stopped: what it brought is read, and said. */
  async #importEnded(status: ImportStatus): Promise<void> {
    if (status.state === 'done') {
      const added = status.report.samplesAdded
      notify.success('Apple Health import finished.', {
        body: `${plural(added, 'reading')} added${
          status.report.workoutsAdded > 0
            ? `, ${plural(status.report.workoutsAdded, 'workout')}`
            : ''
        }.`,
        key: 'health-imported',
      })
    } else if (status.state === 'failed') {
      notify.error('The Apple Health import failed.', {
        body: status.error || undefined,
        key: 'health-imported',
      })
    }
    // Sources know how many samples they hold now; the pane may be showing them.
    await Promise.all([this.#loadBasics(true), this.#loadPane(true)])
  }

  #stopPolling(): void {
    this.#importGen.next()
    if (this.#importTimer) clearTimeout(this.#importTimer)
    this.#importTimer = null
  }

  // ── loading ──────────────────────────────────────────────────────────

  /** The catalogue (once), settings and sources: small, and wanted by every pane. */
  async #loadBasics(quiet: boolean): Promise<void> {
    if (!app.supportsHealth) return
    const token = this.#basicsGen.next()
    try {
      // The sidebar lists every condition and counts the doses due now
      // whichever pane is open, so both are read with the basics rather than
      // only by the panes that draw them in full.
      const [catalog, micros, settings, sources, connectors, conditions, dosesDue] =
        await Promise.all([
          this.catalog.length === 0 ? api.healthCatalog() : Promise.resolve(null),
          this.micros.length === 0 ? api.nutrientCatalog() : Promise.resolve(null),
          api.healthSettings(),
          api.listHealthSources(),
          api.healthConnectors(),
          api.listConditions(),
          api.dosesDue(todayIso(), localZone()),
          this.#loadBodyCheckins(true),
        ])
      if (!this.#basicsGen.isCurrent(token)) return
      if (catalog) this.catalog = catalog
      if (micros) this.micros = micros
      this.settings = settings
      this.sources = sources
      this.connectors = connectors
      this.conditions = conditions
      this.dosesDue = dosesDue
    } catch (e) {
      if (quiet) await quietly(e)
      else await handle(e)
    }
  }

  async #loadKeys(): Promise<void> {
    if (!app.supportsHealth) return
    const token = this.#keysGen.next()
    try {
      const keys = await api.healthKeys()
      if (this.#keysGen.isCurrent(token)) this.keys = keys
    } catch (e) {
      await quietly(e)
    }
  }

  /** The open workout's heart rate, route and heart-rate zones. */
  async #loadWorkout(): Promise<void> {
    const token = this.#workoutGen.next()
    const id = this.workoutId
    if (!id || !app.supportsHealth) {
      this.workout = null
      this.workoutZones = null
      return
    }
    try {
      const [detail, zones] = await Promise.all([
        api.getWorkout(id),
        api.workoutZones(id).catch(() => null),
      ])
      if (!this.#workoutGen.isCurrent(token)) return
      this.workout = detail
      this.workoutZones = zones
    } catch (e) {
      if (!this.#workoutGen.isCurrent(token)) return
      this.workout = null
      this.workoutZones = null
      await quietly(e)
    }
  }

  /**
   * What the pane on screen draws. One generation for all of them -- a pane
   * switched while the last one's answer is on its way has no use for it --
   * and every answer lands together, so a pane never draws half of one
   * window and half of another.
   */
  async #loadPane(quiet: boolean): Promise<void> {
    if (!app.supportsHealth || app.screen !== 'main') return
    const view = this.view
    this.#busy(1)
    try {
      await guardedRefresh(
        this.#paneGen,
        async (isCurrent) => {
          try {
            await this.#read(view, isCurrent)
            if (isCurrent()) this.error = null
          } catch (e) {
            // An answer nobody is waiting for any more is not worth a word.
            if (!isCurrent()) return
            if (!isLocked(e)) this.error = errorMessage(e)
            throw e
          }
        },
        { onError: (e) => (quiet ? quietly(e) : handle(e)) },
      )
    } finally {
      this.#busy(-1)
    }
  }

  /** Read what `view` draws and put it on screen, if still wanted. */
  async #read(view: HealthView, isCurrent: () => boolean): Promise<void> {
    const tz = localZone()
    const today = todayIso()
    switch (view) {
      case 'today': {
        const date = this.date
        const [day, due, dashboard] = await Promise.all([
          api.healthToday(date, tz),
          api.dosesDue(date, tz),
          api.healthDashboard(date, this.dashboardDays, tz),
        ])
        if (!isCurrent()) return
        this.today = day
        this.dosesDue = due
        this.dashboard = dashboard
        return
      }
      case 'activity': {
        const { from, to } = this
        const span = dayInstants(from, to)
        const [activity, workouts] = await Promise.all([
          api.healthActivity(from, to, tz),
          api.listWorkouts(span.from, span.to),
        ])
        if (!isCurrent()) return
        this.activity = activity
        this.workouts = workouts
        if (this.workoutId) void this.#loadWorkout()
        return
      }
      case 'training': {
        // This week's sets against the person's range, and the last eight
        // weeks of sessions for "Recent" and the load chart.
        const weekFrom = addDays(today, -6)
        const recentFrom = addDays(today, -55)
        const [week, recent] = await Promise.all([
          api.trainingSummary(weekFrom, today),
          api.trainingSummary(recentFrom, today),
        ])
        if (!isCurrent()) return
        this.training = week
        this.trainingSessions = recent.sessions
        return
      }
      case 'sleep': {
        const { from, to } = this
        const nights = await api.healthSleep(from, to, tz)
        if (isCurrent()) this.sleep = nights
        return
      }
      case 'mind': {
        const from = addDays(today, -29)
        const span = dayInstants(addDays(today, -364), today)
        const [summary, entries] = await Promise.all([
          api.mindSummary(from, today),
          api.listHealthEntries(span.from, span.to),
        ])
        if (!isCurrent()) return
        this.mind = summary
        this.healthEntries = entries
        return
      }
      case 'vitals': {
        const { from, to } = this
        const metric = this.vitalsMetric
        const query = (m: Metric): SeriesQuery => ({
          metric: m,
          from,
          to,
          tz,
          bucket: bucketFor(from, to),
          stat: { type: 'auto' },
        })
        const [series, second, latest] = await Promise.all([
          api.healthSeries(query(metric)),
          // Blood pressure is two numbers; the second is read beside the first.
          metric === 'blood_pressure_systolic'
            ? api.healthSeries(query('blood_pressure_diastolic'))
            : Promise.resolve(null),
          api.healthLatest([...VITALS_METRICS], to < today ? to : today),
        ])
        if (!isCurrent()) return
        this.series = series
        this.seriesSecond = second
        this.latest = latest
        return
      }
      case 'nutrition': {
        const { from, to } = this
        const span = dayInstants(from, to)
        // Supplements are logged as doses of the person's medications, so the
        // meal editor needs both lists whichever range the pane shows.
        const [meals, nutrition, foods, medications, doses] = await Promise.all([
          api.listMeals(span.from, span.to),
          api.healthNutrition(from, to, tz),
          api.listFoods(''),
          api.listMedications(),
          api.listDoses(span.from, span.to),
        ])
        if (!isCurrent()) return
        this.meals = meals
        this.nutrition = nutrition
        this.foods = foods
        this.medications = medications
        this.doses = doses
        return
      }
      case 'medications': {
        const since = addDays(today, -(RECENT_DAYS - 1))
        const span = dayInstants(since, today)
        const [medications, due, alerts, doses, allergies] = await Promise.all([
          api.listMedications(),
          api.dosesDue(today, tz),
          api.medicationAlerts(since, today, tz),
          api.listDoses(span.from, span.to),
          api.listAllergies(),
        ])
        if (!isCurrent()) return
        this.medications = medications
        this.dosesDue = due
        this.alerts = alerts
        this.doses = doses
        this.allergies = allergies
        return
      }
      case 'conditions': {
        // Each says how many medications go with it.
        const [conditions, templates, medications] = await Promise.all([
          api.listConditions(),
          api.conditionTemplates(),
          api.listMedications(),
        ])
        if (!isCurrent()) return
        this.conditions = conditions
        this.templates = templates
        this.medications = medications
        const open = conditions.find((c) => c.id === this.conditionId)
        if (!open) {
          // Closed, or deleted elsewhere.
          this.conditionId = null
          this.conditionReport = null
          this.glucose = null
          this.timeline = null
          return
        }
        const glucoseCondition = isGlucoseCondition(open)
        const date = this.date
        // The dashboard lists the condition's medicines with how steadily
        // they were taken (the last thirty days of doses), draws lab trends,
        // and starts a visit brief from the last visit note.
        const since = addDays(today, -(RECENT_DAYS - 1))
        const span = dayInstants(since, today)
        const [report, glucose, timeline, doses, trends, documents] = await Promise.all([
          api.conditionReport(open.id, today, tz),
          glucoseCondition
            ? api.healthGlucose(addDays(today, -(GLUCOSE_DAYS - 1)), today, tz)
            : Promise.resolve(null),
          glucoseCondition ? api.healthDayTimeline(date, tz) : Promise.resolve(null),
          api.listDoses(span.from, span.to),
          api.labTrends(),
          api.listHealthDocuments(),
        ])
        if (!isCurrent()) return
        this.conditionReport = report
        this.glucose = glucose
        this.timeline = timeline
        this.doses = doses
        this.labTrends = trends
        this.documents = documents
        return
      }
      case 'records': {
        const [documents, trends, labs] = await Promise.all([
          api.listHealthDocuments(),
          api.labTrends(),
          api.listLabs(),
        ])
        if (!isCurrent()) return
        this.documents = documents
        this.labTrends = trends
        this.labs = labs
        if (this.documentId && !documents.some((d) => d.id === this.documentId)) {
          this.documentId = null
        }
        return
      }
    }
  }
}

export const health = new HealthState()

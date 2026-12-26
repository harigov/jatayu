import { call, invoke } from './transport'
import type {
  BodyComposition,
  ConditionId,
  Connector,
  DocKind,
  ExerciseInfo,
  ExerciseSession,
  FileId,
  HealthDocumentId,
  HealthSource,
  HealthSourceId,
  ImportStatus,
  MealItem,
  MedicationId,
  Metric,
  Muscle,
  SignInFields,
} from '../types'

export const healthApi = {
  // ── Health ─────────────────────────────────────────────────────────
  //
  // What a watch and a phone measured, what somebody takes, eats and lives
  // with, and the papers their clinicians gave them -- see
  // `docs/plans/health.md`. Available only when `status.capabilities.health`
  // is true. Named as the commands are; every value is in its metric's
  // canonical unit, and `lib/health/health.ts` converts for display. `from` and `to`
  // are local dates (`YYYY-MM-DD`) except where a comment says instants, and
  // `tz` is the reader's IANA zone.

  /** Every vitamin, mineral and other nutrient the app knows, with its daily
   *  figures under each yardstick and its upper limit. */
  nutrientCatalog: () => call('nutrientCatalog', {}),
  /** Search the built-in USDA FNDDS reference table by name. */
  searchFoodReferences: (query: string, limit?: number) =>
    call('searchFoodReferences', { query, limit }),
  /** Search the bundled exercise library, own exercises included. */
  exerciseLibrary: (
    query: string | null = null,
    muscle: Muscle | null = null,
    commonOnly = false,
    limit: number | null = null,
  ): Promise<ExerciseInfo[]> =>
    call('exerciseLibrary', {
      query: query ?? undefined,
      muscle: muscle ?? undefined,
      commonOnly,
      limit: limit ?? undefined,
    }),
  exerciseHistory: (exercise: string, limit: number | null = null): Promise<ExerciseSession[]> =>
    call('exerciseHistory', { exercise, limit: limit ?? undefined }),
  /** The body's composition as of the end of `date`: scans, readings and
   *  check-ins put together, with ranges and suggested daily targets. */
  healthComposition: (date: string): Promise<BodyComposition> =>
    call('healthComposition', { date }),
  /** Name and paused only; what arrival learned (`status`) is kept as stored. */
  saveHealthSource: (source: HealthSource) => call('saveHealthSource', { source }),
  /** What the source brought stays. */
  deleteHealthSource: (id: HealthSourceId) => call('deleteHealthSource', { id }),
  /** Start importing an Apple `export.zip` by path. The shell's picker
   *  (`healthImportApple`) is how a window gets one; this is the vault's half. */
  importAppleHealth: (path: string, sourceId: HealthSourceId | null = null) =>
    call('importAppleHealth', { path, sourceId: sourceId ?? undefined }),
  /** Start importing an `export.zip` that is in Files: one a sync tool
   *  brought from the phone, or one uploaded from a window on another
   *  machine. `trashAfter` puts it in the Files trash once imported. */
  importAppleHealthFile: (
    file: FileId,
    sourceId: HealthSourceId | null = null,
    trashAfter = false,
  ) => call('importAppleHealthFile', { file, sourceId: sourceId ?? undefined, trashAfter }),
  /** Answers whether there was an import to stop. */
  cancelAppleImport: () => call('cancelAppleImport', {}),
  /** Every connector this application knows, described. */
  healthConnectors: () => call('healthConnectors', {}),
  /** Sign in with a fetched connector and connect a source -- or, with
   *  `sourceId`, sign an existing one in again. `fields` are keyed as the
   *  connector's sign-in form declares. Answers `choices` and stores nothing
   *  when there is more than one thing to connect and `choice` picked none. */
  connectHealthSource: (args: {
    connector: Connector
    fields: SignInFields
    choice?: string | null
    sourceId?: HealthSourceId | null
    name?: string | null
  }) =>
    call('connectHealthSource', {
      connector: args.connector,
      fields: args.fields,
      choice: args.choice ?? undefined,
      sourceId: args.sourceId ?? undefined,
      name: args.name ?? undefined,
    }),
  /** Fetch a fetched source now, whatever its schedule says. */
  syncHealthSource: (id: HealthSourceId) => call('syncHealthSource', { id }),
  /** Import a file with an imported connector; `tz` is the zone its times
   *  were written in (the window's own). */
  importHealthFile: (
    connector: Connector,
    content: string,
    tz: string,
    sourceId: HealthSourceId | null = null,
  ) => call('importHealthFile', { connector, content, tz, sourceId: sourceId ?? undefined }),
  /** Whether the food-lookup key is set, and its last four characters. */
  healthKeys: () => call('healthKeys', {}),

  healthDashboard: (date: string, days: number, tz: string) =>
    call('healthDashboard', { date, days, tz }),
  /** Every sample of a metric between two instants -- at most three days. */
  healthSamples: (metric: Metric, from: string, to: string) =>
    call('healthSamples', { metric, from, to }),
  /** The latest value of each metric at or before the end of `on`. */
  healthLatest: (metrics: Metric[], on: string) => call('healthLatest', { metrics, on }),
  /** Between two instants, only `source`'s when given; answers how many went. */
  deleteHealthSamples: (metric: Metric, from: string, to: string, source: string | null = null) =>
    call('deleteHealthSamples', { metric, from, to, source: source ?? undefined }),

  /** Between two instants. */
  listWorkouts: (from: string, to: string) => call('listWorkouts', { from, to }),

  /** Its doses go with it. */
  deleteMedication: (id: MedicationId) => call('deleteMedication', { id }),
  /** Between two instants. */
  listDoses: (from: string, to: string, medicationId: MedicationId | null = null) =>
    call('listDoses', { from, to, medicationId: medicationId ?? undefined }),
  /** Every due time on a day, and the dose that answered it. */
  dosesDue: (date: string, tz: string) => call('dosesDue', { date, tz }),
  medicationAdherence: (medicationId: MedicationId | null, from: string, to: string, tz: string) =>
    call('medicationAdherence', { medicationId: medicationId ?? undefined, from, to, tz }),

  /** `removeTrackers` also deletes the trackers its plan made. */
  deleteCondition: (id: ConditionId, removeTrackers: boolean) =>
    call('deleteCondition', { id, removeTrackers }),

  /** Every result, or the results of one test (`key`, as `LabTrend.key`). */
  listLabs: (key: string | null = null) => call('listLabs', { key: key ?? undefined }),
  /** The files are added through Files first (`addFiles`, sealed, origin
   *  `health`); this makes one document of them. */
  addHealthDocument: (title: string, kind: DocKind, date: string | null, files: FileId[]) =>
    call('addHealthDocument', { title, kind, date: date ?? undefined, files }),
  /** `deleteLabs` also deletes the results accepted from it. */
  deleteHealthDocument: (id: HealthDocumentId, deleteLabs: boolean) =>
    call('deleteHealthDocument', { id, deleteLabs }),
  /** Read lab results out of it with the model. `text` is a PDF's own text
   *  layer, read here; without it the model reads the pages. */
  extractHealthDocument: (id: HealthDocumentId, text?: string) =>
    call('extractHealthDocument', { id, text }),

  /** Only the search text leaves the machine. */
  searchFoods: (query: string) => call('searchFoods', { query }),
  /** Between two instants. */
  listMeals: (from: string, to: string) => call('listMeals', { from, to }),
  listBodyCheckins: (from?: string | null, to?: string | null) =>
    call('listBodyCheckins', { from: from ?? undefined, to: to ?? undefined }),
  /** A meal worked out from what was said, a picture of it added through Files
   *  (sealed, origin `health`), or both; and with `change`, what is wrong with the
   *  `items` there are. Every item is an estimate. */
  estimateMeal: (words: string, photo: FileId | null, change = '', items: MealItem[] = []) =>
    call('estimateMeal', { words, photo, change, items }),
  /** A picture of a supplement label, read by the medium model. */
  readSupplementLabel: (photo: FileId) => call('readSupplementLabel', { photo }),
  listHealthEntries: (from?: string, to?: string, kinds?: string[] | null) =>
    call('listHealthEntries', { from, to, kinds: kinds ?? undefined }),
  logMeditation: (minutes: number, at?: string) =>
    call('logMeditation', { minutes, at: at ?? undefined }),
  /** A summary for a clinic visit, from the vault's own numbers. */
  healthVisitBrief: (conditionId: ConditionId | null, since: string, tz: string) =>
    call('healthVisitBrief', { conditionId: conditionId ?? undefined, since, tz }),

  // This machine's half: the file dialog an Apple export is picked in. By
  // name, not through `call`: it is the shell's own, and the path of the
  // chosen file never reaches the webview.

  /** Ask for an `export.zip` and start importing it; `null` when nothing was picked. */
  healthImportApple: () => invoke<ImportStatus | null>('health_import_apple'),
}

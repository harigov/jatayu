import type { FileId } from './files'
import type { BlobId, ItemId, TrackerId } from './ids'

// ── Health -- docs/plans/health.md ───────────────────────────────────────
//
// `jatayu_core::health`. Every value is in its metric's canonical unit
// (see `MetricEntry.unit`); `lib/health/health.ts` converts for display from
// `HealthUnits`. Times are RFC 3339 strings, dates `YYYY-MM-DD`, local
// times `HH:MM:SS`.

export type HealthSourceId = string
export type WorkoutId = string
export type MedicationId = string
export type DoseId = string
export type ConditionId = string
export type LabResultId = string
export type HealthDocumentId = string
export type AllergyId = string
export type FoodId = string
export type MealId = string
export type BodyCheckinId = string
export type HealthEntryId = string

export type Metric =
  | 'steps'
  | 'walking_running_distance'
  | 'cycling_distance'
  | 'swimming_distance'
  | 'active_energy'
  | 'basal_energy'
  | 'exercise_time'
  | 'stand_time'
  | 'stand_hour'
  | 'flights_climbed'
  | 'time_in_daylight'
  | 'heart_rate'
  | 'resting_heart_rate'
  | 'walking_heart_rate'
  | 'heart_rate_variability'
  | 'heart_rate_recovery'
  | 'vo2_max'
  | 'respiratory_rate'
  | 'oxygen_saturation'
  | 'weight'
  | 'body_fat'
  | 'lean_body_mass'
  | 'visceral_fat'
  | 'bone_density'
  | 'bmi'
  | 'height'
  | 'waist_circumference'
  | 'neck_circumference'
  | 'chest_circumference'
  | 'hip_circumference'
  | 'upper_arm_circumference'
  | 'forearm_circumference'
  | 'thigh_circumference'
  | 'calf_circumference'
  | 'body_temperature'
  | 'wrist_temperature'
  | 'blood_pressure_systolic'
  | 'blood_pressure_diastolic'
  | 'blood_glucose'
  | 'insulin_basal'
  | 'insulin_bolus'
  | 'dietary_energy'
  | 'dietary_carbs'
  | 'dietary_protein'
  | 'dietary_fat'
  | 'dietary_fiber'
  | 'dietary_sugar'
  | 'dietary_sodium'
  | 'dietary_caffeine'
  | 'water'
  | 'sleep_stage'
  | 'mindful_minutes'

export type MetricKind = 'cumulative' | 'discrete' | 'category'
export type MetricGroup =
  | 'activity'
  | 'heart'
  | 'respiratory'
  | 'body'
  | 'vitals'
  | 'metabolic'
  | 'nutrition'
  | 'sleep'
  | 'mind'

/** How samples add up. `inRange` bounds are whole canonical units. */
export type Stat =
  | { type: 'auto' }
  | { type: 'sum' }
  | { type: 'mean' }
  | { type: 'min' }
  | { type: 'max' }
  | { type: 'last' }
  | { type: 'count' }
  | { type: 'inRange'; low: number; high: number }

export type BucketSize = 'raw' | 'quarterHour' | 'hour' | 'day' | 'week' | 'month'

export interface MetricEntry {
  metric: Metric
  name: string
  /** The canonical unit every value of it is in. */
  unit: string
  kind: MetricKind
  group: MetricGroup
  stat: Stat
}

export interface SamplePoint {
  start: string
  end: string
  value: number
  source: string
}

export interface ManualReading {
  metric: Metric
  at: string
  value: number
  /** The unit `value` is in; empty is canonical. */
  unit: string
  /** The diastolic half, when `metric` is the systolic one. */
  second?: number | null
  tz: string
}

export interface SeriesQuery {
  metric: Metric
  from: string
  to: string
  tz: string
  bucket: BucketSize
  stat: Stat
}

export interface SeriesPoint {
  at: string
  value: number
  min?: number | null
  max?: number | null
  count: number
}

export interface SeriesResult {
  metric: Metric
  unit: string
  stat: Stat
  points: SeriesPoint[]
  latest?: SamplePoint | null
}

/**
 * Which connector a health source is, by id. The application's own are
 * `appleExport`, `healthAutoExport` (retired, for old sources), `manual`, `appleHealth` (this app on an
 * iPhone) and `healthConnect` (this app on Android); every other id is one
 * `health_connectors` describes (`libre`, `libreView`, one day a plugin's).
 * Draw a source from its connector's `ConnectorInfo`, never from its id.
 */
export type Connector = string

/** How a connector's data reaches the vault. */
export type ConnectorWay = 'native' | 'fetched' | 'imported'

/** What a source may send in, declared up front (`jatayu_sources::Writes`). */
export interface Writes {
  /** Health metrics, by Health's own names (`blood_glucose`). */
  readings: string[]
}

/** What a connector says of itself: everything needed to show it. Texts are
 *  plain, with `**bold**` the only markup -- never HTML. */
export interface ConnectorInfo {
  id: Connector
  /** "FreeStyle Libre": a new source's name, "Connect FreeStyle Libre". */
  name: string
  /** A card's subtitle: "FreeStyle Libre, through LibreLinkUp". */
  describe: string
  /** An icon name from the app's set; unknown names fall back. */
  icon: string
  way: ConnectorWay
  /** How often a fetched connector is fetched; 0 otherwise. */
  everyMinutes: number
  /** The only hosts a fetched connector may reach. */
  hosts: string[]
  /** What a source sends in; the host refuses anything else. Empty for the
   *  application's own ways in. */
  writes: Writes
  /** What a quiet notice says is missing ("glucose"); empty is "readings". */
  quietWords: string
  quietHint: string
  signIn?: SignInForm | null
  import?: ImportForm | null
}

/** A fetched connector's sign-in form. */
export interface SignInForm {
  lead: string
  /** The disclosure the steps sit under; empty with no steps. */
  stepsTitle: string
  steps: string[]
  fields: FormField[]
  /** The question over the choices, when an answer has them. */
  choose: string
  /** Small print under the form. */
  note: string
}

export type FieldKind = 'text' | 'email' | 'password'

/** What a person typed into a sign-in form, by each field's `key`. */
export type SignInFields = Record<string, string>

/** One field of a sign-in form; every field is required. */
export interface FormField {
  /** What the value is sent under in `connectHealthSource`'s `fields`. */
  key: string
  label: string
  kind: FieldKind
  maxLen: number
}

/** How an imported connector's file is chosen. */
export interface ImportForm {
  title: string
  lead: string
  stepsTitle: string
  steps: string[]
  /** Extensions the chooser offers (".csv"). */
  accept: string[]
  button: string
  maxBytes: number
}

export interface AutomationSeen {
  id: string
  name: string
  period: string
  aggregation: string
  lastAt?: string | null
  lastCount: number
}

export interface SourceStatus {
  lastReceivedAt?: string | null
  newestSampleAt?: string | null
  lastError: string
  samplesTotal: number
  automations: AutomationSeen[]
  devices: string[]
  /** A fetched source whose sign-in was refused, or has terms to accept:
   *  nothing is fetched until the person signs in again. */
  needsSignIn: boolean
}

/** One thing to pick from when a sign-in found several: a person a
 *  LibreLinkUp account follows, say. */
export interface ConnectChoice {
  /** Sent back as `choice`. */
  id: string
  label: string
}

/** What `connect_health_source` answers: the source it connected, or -- more
 *  than one thing to connect and none chosen -- the choices, with nothing
 *  stored. */
export interface HealthConnect {
  source?: HealthSource | null
  choices: ConnectChoice[]
}

export interface HealthSource {
  id: HealthSourceId
  connector: Connector
  name: string
  paused: boolean
  status: SourceStatus
  /** For a phone-app source, the pairing device id it is bound to; empty
   *  when none. Written only by the vault. */
  tokenId: string
  /** Fetched by a connector on a timer, with a sealed sign-in beside it. */
  fetched?: boolean
  createdAt: string
  updatedAt: string
}

export interface HealthIngestReport {
  samplesAdded: number
  samplesDuplicate: number
  samplesRejected: number
  workoutsAdded: number
  workoutsUpdated: number
  dosesAdded: number
  dosesUnmatched: number
  documentsAdded: number
  profileFilled?: string[]
  skipped: Record<string, number>
  first?: string | null
  last?: string | null
}

export interface ImportStatus {
  /** `idle`, `running`, `done`, `failed`, `cancelled`. */
  state: string
  fileName: string
  read: number
  total: number
  report: HealthIngestReport
  error: string
  startedAt?: string | null
  finishedAt?: string | null
}

export interface HealthUnits {
  /** `mg/dL` or `mmol/L`. */
  glucose: string
  /** `kg` or `lb`. */
  weight: string
  /** `kg` or `lb` for what is lifted, where that is not what a body is
   *  weighed in: the plates of one gym are in pounds and those of the next in
   *  kilograms. Missing is as `weight`. */
  lifting?: string | null
  /** `km` or `mi`. */
  distance: string
  /** `kcal` or `kJ`. */
  energy: string
  /** `C` or `F`. */
  temperature: string
  /** `cm` or `in`. */
  length: string
}

export interface ActivityGoals {
  moveKcal: number
  exerciseMin: number
  standHours: number
  steps: number
  sleepHours: number
}

export type DailyValues = 'label' | 'manUnder51' | 'man51Plus' | 'womanUnder51' | 'woman51Plus'

export interface NutritionTargets {
  kcal?: number | null
  proteinG?: number | null
  carbsG?: number | null
  fatG?: number | null
  fiberG?: number | null
  sodiumMg?: number | null
  carbsPerMealG?: number | null
  dailyValues?: DailyValues | null
}

export type Sex = 'female' | 'male'

export interface BodyLook {
  build?: number | null
  shapeFromWeight: boolean
}

export interface HealthProfile {
  sex?: Sex | null
  birthDate?: string | null
  heightCm?: number | null
  skinTone?: number | null
  look: BodyLook
}

export type SetKind = 'working' | 'warmup' | 'drop' | 'failure'

export interface WorkSet {
  reps?: number | null
  weightKg?: number | null
  seconds?: number | null
  metres?: number | null
  rpe?: number | null
  kind: SetKind
  doneAt?: string | null
}

export interface ExerciseLog {
  /** A library id, or an own exercise's id ("own:<uuid>"). */
  exercise: string
  name: string
  sets: WorkSet[]
  note: string
  /** What the day was planned at, for one done step by step. */
  plan?: ExercisePlan
}

/** What an exercise was planned at, to hold what was lifted to. */
export interface ExercisePlan {
  sets: number
  reps?: number
  weightKg?: number
  /** Made lighter on the day by choice, which is not a miss. */
  eased?: boolean
}

export type Muscle =
  | 'abdominals'
  | 'abductors'
  | 'adductors'
  | 'biceps'
  | 'calves'
  | 'chest'
  | 'forearms'
  | 'glutes'
  | 'hamstrings'
  | 'lats'
  | 'lower_back'
  | 'middle_back'
  | 'neck'
  | 'quadriceps'
  | 'shoulders'
  | 'traps'
  | 'triceps'

export type ExerciseMeasure = 'weightReps' | 'reps' | 'time' | 'distanceTime'

export interface ExerciseInfo {
  id: string
  name: string
  category: string
  equipment: string
  level: string
  mechanic: string
  primary: Muscle[]
  secondary: Muscle[]
  measure: ExerciseMeasure
  common: boolean
  own: boolean
  instructions: string[]
  /** The three or four things worth remembering while doing it, short enough
   *  to read between sets. Missing where nobody has written any. */
  cues?: string[]
  /** Done one side at a time. */
  sides?: boolean
}

export interface OwnExercise {
  id: string
  name: string
  primary: Muscle[]
  secondary: Muscle[]
  measure: ExerciseMeasure
  equipment: string
}

export interface RoutineItem {
  exercise: string
  name: string
  sets: number
  reps?: number | null
  weightKg?: number | null
  seconds?: number | null
  /** How long to rest between its sets; missing is the usual rest. */
  restSeconds?: number | null
  /** What goes on after a day when every rep was made. */
  stepKg?: number | null
  /** How many warm-up sets come first. Missing is what the weight asks for on
   *  a barbell and none for anything else. */
  warmupSets?: number | null
}

export interface TrainingRoutine {
  id: string
  name: string
  items: RoutineItem[]
}

export interface TrainingSettings {
  weeklySetsLow: number
  weeklySetsHigh: number
  restSeconds: number
  /** Whether a session puts warm-up sets before a heavy barbell exercise. */
  warmup: boolean
}

export interface HealthSettings {
  units: HealthUnits
  goals: ActivityGoals
  profile: HealthProfile
  nutrition: NutritionTargets
  exercises: OwnExercise[]
  routines: TrainingRoutine[]
  training: TrainingSettings
  mind: MindSettings
  bodyCheckinWeeks: number
  /** Source names, most trusted first. */
  priority: string[]
  priorityByMetric: Partial<Record<Metric, string[]>>
  glucoseLow?: number | null
  glucoseHigh?: number | null
  doseReminders: boolean
  staleHours: number
}

export interface HealthKeysInfo {
  fdcKeySet: boolean
  fdcKeyHint: string
}

export type Activity =
  | 'walking'
  | 'running'
  | 'cycling'
  | 'swimming'
  | 'hiking'
  | 'rowing'
  | 'elliptical'
  | 'stair_climbing'
  | 'strength_training'
  | 'functional_training'
  | 'core_training'
  | 'hiit'
  | 'yoga'
  | 'pilates'
  | 'dance'
  | 'martial_arts'
  | 'tennis'
  | 'soccer'
  | 'basketball'
  | 'golf'
  | 'cooldown'
  | 'mindfulness'
  | 'flexibility'
  | 'other'

export interface Workout {
  id: WorkoutId
  activity: Activity
  name: string
  start: string
  end: string
  offsetMin: number
  activeEnergyKcal?: number | null
  totalEnergyKcal?: number | null
  distanceM?: number | null
  elevationUpM?: number | null
  avgHr?: number | null
  maxHr?: number | null
  effort?: number | null
  indoor?: boolean | null
  source: string
  sourceId?: HealthSourceId | null
  externalId: string
  route?: BlobId | null
  note: string
  exercises?: ExerciseLog[]
  key: string
  /** Deleted by the person, kept so the key still matches when the phone
   *  sends it again. Left out of every list and report. */
  hidden: boolean
  createdAt: string
  updatedAt: string
}

export interface RoutePoint {
  at: string
  lat: number
  lon: number
  alt?: number | null
}

export interface WorkoutDetail {
  workout: Workout
  heartRate: SamplePoint[]
  route: RoutePoint[]
}

export interface MuscleVolume {
  muscle: Muscle
  sets: number
  lastTrained?: string | null
}

export type Freshness = 'fresh' | 'recovering' | 'fatigued'

export interface MuscleState {
  muscle: Muscle
  fatigue: number
  state: Freshness
  recoveredAt?: string | null
}

export interface ExerciseSession {
  workoutId: WorkoutId
  at: string
  sets: number
  bestE1rm?: number | null
  volumeKg: number
}

export type PersonalRecordKind =
  'heaviestWeight' | 'bestE1rm' | 'mostReps' | 'longestDistance' | 'longestDuration' | 'fastestPace'

export interface PersonalRecord {
  exercise: string
  name: string
  kind: PersonalRecordKind
  value: number
  at: string
  workoutId: WorkoutId
}

export type LoadBand = 'building' | 'steady' | 'easing' | 'unknown'

export interface TrainingLoad {
  acute: number
  chronic: number
  ratio?: number | null
  band: LoadBand
  byDay: [string, number][]
}

export interface TrainingSummary {
  volume: MuscleVolume[]
  freshness: MuscleState[]
  records: PersonalRecord[]
  load: TrainingLoad
  sessions: Workout[]
}

export interface WorkoutZones {
  maxHr: number
  minutes: number[]
}

export interface ReadinessPart {
  key: string
  label: string
  value: number
  baseline: number
  unit: string
  score: number
}

export interface Readiness {
  date: string
  score?: number | null
  parts: ReadinessPart[]
}

export type MedKind = 'prescription' | 'overTheCounter' | 'supplement'
export type MedStatus = 'active' | 'paused' | 'stopped'

/** `times` are local `HH:MM:SS`; `days` 1 = Monday .. 7 = Sunday. */
export type MedSchedule =
  | { type: 'daily'; times: string[] }
  | { type: 'weekly'; days: number[]; times: string[] }
  | { type: 'everyNDays'; n: number; from: string; times: string[] }
  | { type: 'asNeeded' }

export type MedRule =
  | { type: 'emptyStomach'; minutes: number }
  | { type: 'withFood'; minutes: number }
  | { type: 'apartFrom'; tags: string[]; hours: number }

export interface DoseChange {
  on: string
  dose: number
  strength: string
  note: string
}

export interface Supply {
  remaining: number
  refillDays: number
  lastRefill?: string | null
}

export interface Code {
  system: string
  code: string
  display: string
}

export interface Medication {
  id: MedicationId
  name: string
  kind: MedKind
  form: string
  strength: string
  dose: number
  doseUnit: string
  schedule: MedSchedule
  rules: MedRule[]
  tags: string[]
  contents?: Nutrients | null
  status: MedStatus
  started?: string | null
  stopped?: string | null
  stopReason: string
  history: DoseChange[]
  /** Dose changes still to come, soonest first: a taper written ahead. */
  doseSteps?: DoseChange[]
  /** What its status and schedule were from each day they changed, written by
   *  the vault. None until the first change. */
  terms?: MedicationTerm[]
  conditionIds: ConditionId[]
  prescriber: string
  pharmacy: string
  supply?: Supply | null
  remind: boolean
  codes: Code[]
  sourceNames: string[]
  notes: string
  sortOrder: number
  createdAt: string
  updatedAt: string
}

/** A medication's status and schedule from one day on. */
export interface MedicationTerm {
  from: string
  status: MedStatus
  schedule: MedSchedule
}

export type DoseStatus = 'taken' | 'skipped' | 'missed'
export type DoseOrigin = 'manual' | 'reminder' | 'source' | 'assistant'

export interface Dose {
  id: DoseId
  medicationId: MedicationId
  scheduledAt?: string | null
  at: string
  /** Minutes east of UTC where it was taken; not known when absent. */
  offsetMin?: number | null
  status: DoseStatus
  amount?: number | null
  origin: DoseOrigin
  note: string
  key: string
  /** A source's dose event the person deleted, kept so its key still matches
   *  when the phone sends it again. Left out of every list. */
  hidden: boolean
  createdAt: string
  updatedAt: string
}

export interface DueDose {
  medicationId: MedicationId
  name: string
  dueAt: string
  dose?: Dose | null
  overdue: boolean
}

export interface RuleAlert {
  medicationId: MedicationId
  at: string
  rule: MedRule
  message: string
  mealId?: MealId | null
  otherMedicationId?: MedicationId | null
}

export interface Adherence {
  due: number
  taken: number
  skipped: number
  missed: number
  onTime: number
}

export type AllergyKind = 'drug' | 'food' | 'environment' | 'other'
export type Severity = 'mild' | 'moderate' | 'severe'

export interface Allergy {
  id: AllergyId
  substance: string
  kind: AllergyKind
  reaction: string
  severity: Severity
  noted?: string | null
  notes: string
  createdAt: string
  updatedAt: string
}

export type TemplateKey = 'type1Diabetes' | 'type2Diabetes' | 'hypothyroidism'
export type ConditionStatus = 'active' | 'remission' | 'resolved'

export type Measure = { type: 'metric'; metric: Metric; stat: Stat } | { type: 'lab'; code: string }

export interface CareTarget {
  label: string
  measure: Measure
  low?: number | null
  high?: number | null
  useReferenceRange: boolean
  windowDays: number
  note: string
}

export interface LabSchedule {
  code: string
  name: string
  everyDays: number
  afterChangeDays?: number | null
  afterChangeTag: string
}

export interface CarePlan {
  watch: Measure[]
  targets: CareTarget[]
  labs: LabSchedule[]
  /** Timing rules suggested for medications carrying each tag. */
  medRules: Record<string, MedRule[]>
  trackerIds: TrackerId[]
  templateVersion: number
}

export interface Condition {
  id: ConditionId
  name: string
  template?: TemplateKey | null
  status: ConditionStatus
  diagnosed?: string | null
  codes: Code[]
  plan: CarePlan
  notes: string
  createdAt: string
  updatedAt: string
}

export interface TemplateInfo {
  key: TemplateKey
  name: string
  summary: string
  version: number
  plan: CarePlan
  symptoms: string[]
  codes: Code[]
}

export interface TemplateChoice {
  plan?: CarePlan | null
  symptoms: string[]
  diagnosed?: string | null
}

export interface TargetStanding {
  target: CareTarget
  value?: number | null
  at?: string | null
  /** `met`, `notMet`, `unknown`. */
  state: string
}

export interface LabDue {
  schedule: LabSchedule
  last?: string | null
  due?: string | null
  reason: string
  overdue: boolean
}

export interface ConditionReport {
  condition: Condition
  targets: TargetStanding[]
  labsDue: LabDue[]
  medications: Medication[]
  adherence: Adherence
  alerts: RuleAlert[]
}

export type LabFlag = 'none' | 'normal' | 'low' | 'high' | 'abnormal' | 'critical'
export type LabOrigin = 'manual' | 'extracted' | 'fhir'

export interface LabResult {
  id: LabResultId
  code: string
  name: string
  value?: number | null
  text: string
  unit: string
  refLow?: number | null
  refHigh?: number | null
  refText: string
  flag: LabFlag
  collected: string
  collectedAt?: string | null
  lab: string
  panel: string
  documentId?: HealthDocumentId | null
  origin: LabOrigin
  note: string
  createdAt: string
  updatedAt: string
}

export interface LabTrend {
  /** LOINC code, or `name:<lower-cased name>`. */
  key: string
  name: string
  unit: string
  results: LabResult[]
}

export type DocKind =
  | 'labReport'
  | 'visitNote'
  | 'imaging'
  | 'discharge'
  | 'prescription'
  | 'immunization'
  | 'insurance'
  | 'fhir'
  | 'ecg'
  | 'other'

/** One of a document's pages: a file in the files catalog, sealed as
 *  Health's. Name, type and size are the catalog's when it was added. */
export interface DocFile {
  file: FileId
  name: string
  mime: string
  size: number
}

/** What a connector sent for a document (a FHIR resource's JSON, an ECG's
 *  CSV), sealed in the vault as it arrived. Not a file in the catalog. */
export interface DocSource {
  blob: BlobId
  name: string
  mime: string
  size: number
}

export interface FhirEntry {
  resourceType: string
  display: string
  date?: string | null
  codes: Code[]
  value: string
}

export type ExtractionState = 'none' | 'running' | 'proposed' | 'done' | 'failed'

export interface HealthDocument {
  id: HealthDocumentId
  title: string
  kind: DocKind
  date?: string | null
  provider: string
  /** What somebody added: its pages, in order. */
  files: DocFile[]
  /** What a connector sent, when one brought it. */
  source?: DocSource
  text: string
  fhir: FhirEntry[]
  extraction: ExtractionState
  extractionError: string
  pendingLabs: LabResult[]
  conditionIds: ConditionId[]
  externalId: string
  notes: string
  createdAt: string
  updatedAt: string
}

export interface Nutrients {
  kcal: number
  proteinG: number
  carbsG: number
  fatG: number
  fiberG?: number | null
  sugarG?: number | null
  satFatG?: number | null
  sodiumMg?: number | null
  extra: Record<string, number>
}

export interface Serving {
  name: string
  grams: number
}

export interface SupplementLabel {
  name: string
  brand: string
  serving: string
  contents: Nutrients
  other: LabelLine[]
}

export interface LabelLine {
  name: string
  amount: number
  unit: string
}

export type MicroGroup = 'vitamin' | 'mineral' | 'other'
export type MicroKind = 'aim' | 'limit' | 'info'
export type UpperScope = 'total' | 'supplementsOnly'

export interface UpperInfo {
  under51: number
  from51: number
  scope: UpperScope
}

export interface MicroInfo {
  key: string
  label: string
  unit: string
  group: MicroGroup
  kind: MicroKind
  daily: Record<string, number>
  upper?: UpperInfo | null
}

export interface ReferenceFood {
  fdcId: number
  name: string
  per100g: Nutrients
}

export interface FoodMatch {
  food: ReferenceFood
  score: number
  cover: number
}

export type FoodSource =
  | { type: 'own' }
  | { type: 'usda'; fdcId: number }
  | { type: 'openFoodFacts'; code: string }
  | { type: 'recipe'; itemId: ItemId }
  | { type: 'estimate' }

export interface Food {
  id: FoodId
  name: string
  brand: string
  barcode: string
  source: FoodSource
  /** Per 100 g (or 100 ml). */
  per100g: Nutrients
  servings: Serving[]
  favorite: boolean
  lastUsed?: string | null
  useCount: number
  createdAt: string
  updatedAt: string
}

export interface FoodHit {
  food: Food
  /** `mine`, `usda`, `openFoodFacts`. */
  origin: string
}

export type MealSlot = 'breakfast' | 'lunch' | 'dinner' | 'snack'

export interface MealItem {
  foodId?: FoodId | null
  name: string
  amount: number
  unit: string
  grams?: number | null
  nutrients: Nutrients
  estimated: boolean
  /** Why this item should be looked at before it is believed (what else it
   *  might be, the range its portion could be in, or that its energy and
   *  nutrients disagree). Left out when there is none. */
  doubt?: string
  reference?: FoodRef | null
}

export interface FoodRef {
  fdcId: number
  name: string
}

export interface Meal {
  id: MealId
  at: string
  offsetMin: number
  slot: MealSlot
  name: string
  items: MealItem[]
  /** A photograph of the plate: a sealed file in the files catalog. */
  photo?: FileId | null
  note: string
  createdAt: string
  updatedAt: string
}

/** What a meal comes to, worked out from what was said and shown. */
export interface MealEstimate {
  /** The meal in a few words, or empty. */
  name: string
  /** With no food in the picture, what it is of. */
  saw: string
  /** Which model answered. */
  by: string
  items: MealGuess[]
  /** The photo couldn't be looked at, so this is from the words alone. */
  unseen?: boolean
}

export interface MealGuess {
  item: MealItem
  /** What else it could be, the likeliest first, for the same portion. */
  choices: MealItem[]
}

export interface NutritionDay {
  date: string
  logged: Nutrients
  imported: Nutrients
  meals: number
  /** Of those, the ones with no foods yet, which `logged` leaves out. */
  unfilled: number
  items: number
  itemsWithMicros: number
  supplements: Nutrients
  supplementDoses: number
}

export interface MealResponse {
  mealId: MealId
  baseline?: number | null
  peak?: number | null
  peakAfterMin?: number | null
  rise?: number | null
  recoveredAfterMin?: number | null
  iauc?: number | null
  points: SamplePoint[]
  carbsG: number
}

export type SizeGroup =
  'chest' | 'back' | 'shoulders' | 'arms' | 'forearms' | 'waist' | 'glutes' | 'thighs' | 'calves'

export type PhotoView = 'front' | 'side' | 'back'

export interface CheckinPhoto {
  file: FileId
  view: PhotoView
}

export type CheckinSource = 'photos' | 'hand'

export interface BodyCheckin {
  id: BodyCheckinId
  at: string
  offsetMin: number
  source: CheckinSource
  photos?: CheckinPhoto[]
  bodyFatPct?: number | null
  /** Where the body fat came from; not known when absent. */
  bodyFatFrom?: BodyFatFrom | null
  sizes?: Partial<Record<SizeGroup, number>>
  summary?: string
  note?: string
  createdAt: string
  updatedAt: string
}

/** Where a check-in's body fat came from. `carried` is an earlier check-in's
 *  number, dated the day it was first given. */
export type BodyFatFrom =
  | { type: 'typed' }
  | { type: 'model'; name: string }
  | { type: 'scan' }
  | { type: 'carried'; from: string }

export interface BodyEstimate {
  bodyFatPct: number | null
  bodyFatFrom?: BodyFatFrom | null
  sizes: Partial<Record<SizeGroup, number>>
  summary: string
  problems: string[]
  comparedWith: BodyCheckinId | null
}

export interface MindSettings {
  checkins: boolean
}

export type Instrument = 'phq9' | 'gad7'
export type Side = 'left' | 'right' | 'both' | 'centre'
export type BodyRegion =
  | 'abdominals'
  | 'abductors'
  | 'adductors'
  | 'biceps'
  | 'calves'
  | 'chest'
  | 'forearms'
  | 'glutes'
  | 'hamstrings'
  | 'lats'
  | 'lowerBack'
  | 'middleBack'
  | 'neck'
  | 'quadriceps'
  | 'shoulders'
  | 'traps'
  | 'triceps'
  | 'head'
  | 'hand'
  | 'foot'
  | 'elbow'
  | 'wrist'
  | 'knee'
  | 'ankle'
  | 'hip'

export type EntryKind =
  | {
      type: 'mood'
      valence: number
      feelings?: string[]
      about?: string[]
      momentary?: boolean
    }
  | {
      type: 'checkin'
      instrument: Instrument
      answers: number[]
      score: number
      needsSupport?: boolean
    }
  | {
      type: 'pain'
      region: BodyRegion
      side?: Side
      intensity: number
      quality?: string
    }
  | {
      type: 'injury'
      region: BodyRegion
      side?: Side
      name: string
      since: string
      healed?: string | null
      avoidLoading?: boolean
    }

export interface HealthEntry {
  id: HealthEntryId
  at: string
  offsetMin: number
  kind: EntryKind
  note: string
  createdAt: string
  updatedAt: string
}

export interface MindfulDay {
  date: string
  minutes: number
  sessions: number
}

export interface MoodDay {
  date: string
  mean: number
  count: number
}

export interface LatestCheckin {
  id: HealthEntryId
  at: string
  instrument: Instrument
  score: number
  band: string
  needsSupport: boolean
}

export interface MindSummary {
  from: string
  to: string
  mindfulByDay: MindfulDay[]
  streak: number
  sessions: number
  moodByDay: MoodDay[]
  latestCheckins: LatestCheckin[]
  due: Instrument[]
}

export interface ActivityDay {
  date: string
  activeKcal: number
  exerciseMin: number
  standHours: number
  steps: number
  distanceM: number
  flights: number
  restingHr?: number | null
  hrvMs?: number | null
  workouts: number
}

export type SleepStage = 'inBed' | 'awake' | 'asleep' | 'core' | 'deep' | 'rem'

export interface SleepSegment {
  stage: SleepStage
  start: string
  end: string
}

export interface SleepNight {
  date: string
  inBedStart?: string | null
  sleepStart?: string | null
  sleepEnd?: string | null
  asleepMin: number
  inBedMin: number
  awakeMin: number
  coreMin: number
  deepMin: number
  remMin: number
  efficiency?: number | null
  hr?: number | null
  hrvMs?: number | null
  respiratoryRate?: number | null
  score?: number | null
  scoreParts: Record<string, number>
  segments: SleepSegment[]
}

export interface AgpSlot {
  minute: number
  p5: number
  p25: number
  p50: number
  p75: number
  p95: number
}

export interface GlucoseEvent {
  start: string
  end: string
  extreme: number
  /** `low`, `veryLow`, `high`, `veryHigh`. */
  kind: string
}

export interface GlucoseReport {
  from?: string | null
  to?: string | null
  readings: number
  coverage: number
  mean?: number | null
  gmi?: number | null
  cv?: number | null
  veryLow: number
  low: number
  inRange: number
  high: number
  veryHigh: number
  agp: AgpSlot[]
  events: GlucoseEvent[]
}

export interface DayTimeline {
  date: string
  glucose: SamplePoint[]
  heartRate: SeriesPoint[]
  meals: Meal[]
  doses: Dose[]
  insulin: SamplePoint[]
  workouts: Workout[]
  sleep: SleepSegment[]
}

export interface Latest {
  metric: Metric
  value: number
  at: string
  source: string
  previous?: number | null
}

/** The source a body scan's readings are filed under (`SCAN_SOURCE`). */
export const SCAN_SOURCE = 'Body scan'

/** Where one body figure came from. */
export type FigureSource = 'scan' | 'reading' | 'checkin' | 'worked'

/** Where a value lies against its ranges; each figure words it its own way. */
export type Standing = 'below' | 'within' | 'above' | 'wellAbove'

/** The ranges a meter is drawn against, in the figure's own unit. */
export interface Bands {
  min: number
  max: number
  /** The healthy (or typical) range. */
  low: number
  high: number
  /** Where "above" becomes "well above", when the figure has such a line. */
  veryHigh?: number | null
  /** Who the ranges are for: "Men 40–59". */
  basis: string
}

/** One body figure, in its metric's canonical unit (a ratio or kcal for the
 *  worked-out ones). */
export interface Figure {
  value: number
  at?: string | null
  source: FigureSource
  /** A reading's device or app; empty otherwise. */
  device: string
  /** About a month earlier, for a trend. */
  previous?: number | null
  bands?: Bands | null
  standing?: Standing | null
}

export type RestingMethod = 'leanMass' | 'profile'

/** Something that would fill a blank in the composition. */
export type CompositionGap = 'sex' | 'birthDate' | 'height' | 'weight' | 'bodyFat' | 'waist'

/** Daily targets for keeping weight steady -- only ever offered. */
export interface SuggestedTargets {
  kcal?: number | null
  proteinG?: number | null
}

/** `health_composition`: the body's composition as of the end of a day. */
export interface BodyComposition {
  on: string
  /** Percent. */
  bodyFat?: Figure | null
  /** kg. */
  leanMass?: Figure | null
  /** kg/m². */
  leanMassIndex?: Figure | null
  /** A ratio. */
  waistToHeight?: Figure | null
  /** kg, from a scan only. */
  visceralFat?: Figure | null
  /** g/cm², from a scan only. */
  boneDensity?: Figure | null
  /** kcal a day. */
  restingEnergy?: Figure | null
  restingMethod?: RestingMethod | null
  /** Mean daily active energy over the last 14 days with any, kcal. */
  activeEnergy?: number | null
  suggested: SuggestedTargets
  /** When the newest body scan was taken. */
  lastScan?: string | null
  gaps: CompositionGap[]
}

export interface HealthDay {
  date: string
  activity: ActivityDay
  goals: ActivityGoals
  sleep?: SleepNight | null
  latest: Latest[]
  dosesDue: DueDose[]
  nutrition: NutritionDay
  workouts: Workout[]
  glucose?: GlucoseReport | null
  alerts: RuleAlert[]
  labsDue: LabDue[]
  staleSources: HealthSource[]
}

export type TrendReference = 'smoothed' | 'baseline'

export interface TrendPoint {
  date: string
  value: number
  /** A trailing 7-day mean or 30-day baseline, when the series has one. */
  reference?: number | null
}

export interface TrendSeries {
  key: string
  label: string
  /** The metric whose units the values are in, when it is a metric reading. */
  metric?: Metric | null
  unit: string
  reference?: TrendReference | null
  points: TrendPoint[]
}

export interface NutritionCoverage {
  daysWithMeals: number
  items: number
  itemsWithMicros: number
}

export interface Insight {
  key: string
  text: string
  withDays: number
  otherDays: number
  differencePercent: number
}

export interface HealthDashboard {
  date: string
  days: number
  readiness: Readiness
  training: TrainingSummary
  mind: MindSummary
  nutrition: NutritionDay
  nutritionCoverage: NutritionCoverage
  dosesDue: DueDose[]
  trends: TrendSeries[]
  insights: Insight[]
}

export interface VisitBrief {
  markdown: string
  since: string
  conditionId?: ConditionId | null
}

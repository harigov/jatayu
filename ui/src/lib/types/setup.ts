// ---- setting up (crates/jatayu-core/src/setup.rs) ----------------------------

/** Who will use this Jatayu -- `Audience` in `setup.rs`. */
export type Audience = 'justMe' | 'household'

/** Somebody in the family, as the interview asks for them. */
export interface FamilyMember {
  name: string
  /** The person's own word: "Partner", "Daughter". */
  relationship: string
  /** `YYYY-MM-DD`, or `MM-DD` without a year; empty when not said. */
  birthday: string
}

/**
 * The interview's answers -- `InterviewAnswers` in `setup.rs`. Chips are ids the
 * interface names; everything else is the person's words. Every field may be
 * empty.
 */
export interface InterviewAnswers {
  callMe: string
  /** Roughly where they live: About you's location, which the weather reads. */
  city: string
  tone: string[]
  /** 'gentle' | 'steady' | 'firm', or empty. */
  push: string
  dislikes: string
  language: string
  interests: string[]
  interestsMore: string
  /** `HH:MM` or empty. */
  wake: string
  sleep: string
  /** 'mon' ... 'sun'. */
  workDays: string[]
  workStart: string
  workEnd: string
  scheduleMore: string
  family: FamilyMember[]
  familyMore: string
  /** One thing to a line. */
  priorities: string
  hobbies: string[]
  hobbiesMore: string
  soulMore: string
}

/** How far the setup wizard has got -- `SetupProgress` in `setup.rs`. */
export interface SetupProgress {
  done: string[]
  skipped: string[]
  finished: boolean
  dismissed: boolean
  audience: Audience
  devices: boolean
  /** App section ids switched off; the journal is never among them. */
  appsOff: string[]
  answers?: InterviewAnswers
  updatedAt?: string
}

export interface DraftGoal {
  title: string
  area: string
}

export interface DraftHabit {
  name: string
  /** 1..=7. */
  perWeek: number
}

/** What the model made of the answers -- `InterviewDraft` in `setup.rs`. */
export interface InterviewDraft {
  soul: string
  about: string
  month: string
  goals: DraftGoal[]
  habits: DraftHabit[]
}

/** Which kind of model a provider's list is read for -- `ModelKind` in `modellist.rs`. */
export type ModelKind = 'chat' | 'decision' | 'transcription' | 'speech' | 'image'

/** One model a provider offers. */
export interface ModelChoice {
  id: string
  name: string
  /** The voices a speech model offers, when the provider says. */
  voices?: string[]
}

export interface GpuInfo {
  name: string
  freeBytes: number
}

/** What this machine has for local models. */
export interface MachineInfo {
  memoryBytes: number | null
  cpus: number
  gpus: GpuInfo[]
}

/** A Jatayu server found nearby -- `jatayu_server::discovery::FoundServer`. */
export interface FoundServer {
  name: string
  /** `host:port`. */
  host: string
  /**
   * How it was found. `tailnet` is a machine logged in to the tailnet as the
   * same person, untagged and not shared in, and may be paired by code.
   * `tailnet-other` (another person's, tagged or shared in) and `lan` need
   * the pairing link, which carries the certificate's fingerprint.
   */
  via: 'lan' | 'tailnet' | 'tailnet-other'
  fingerprint: string
  multiUser: boolean
  locked: boolean
}

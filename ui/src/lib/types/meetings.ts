import type { Attendee, AttendeeResponse } from './calendar'
import type {
  AreaId,
  CalendarId,
  EventId,
  ItemId,
  NoteId,
  RecordingId,
  TaskId,
  TemplateId,
  TranscriptId,
  VoiceprintId,
} from './ids'
import type { LLMConfig } from './models'
import type { Observation } from './tracking'
import type { SpeechConfig } from './voice'

// ── Meeting notes ─────────────────────────────────────────────────────────
// Mirrors `jatayu_core::meeting`. See docs/plans/meeting-notes.md.

/** Which side of a call audio came from: the microphone, or what the computer played. */
export type Track = 'mic' | 'system'

/** Which call a recording was of, copied out of the event when it began. */
export interface EventRef {
  calendarId: CalendarId
  uid: string
  title: string
  start: string
  end: string
  tz: string
  organizer: string
  attendees: string[]
  /** Copied from the event's own `guests`. */
  guests?: Attendee[]
  joinUrl: string
  calendarName: string
  /** A durable series id, for sources whose per-occurrence `uid` is not. */
  series?: string | null
}

export type Stage =
  | { type: 'recording' }
  | { type: 'transcribing' }
  | { type: 'identifying' }
  | { type: 'summarising' }
  | { type: 'done' }
  | { type: 'failed'; reason: string; at: Stage }

export interface ChunkMeta {
  track: Track
  seq: number
  startMs: number
  samples: number
  transcribed: boolean
}

export interface TrackSegment {
  track: Track
  startMs: number
  endMs: number
  text: string
  speakerHint?: string | null
  hintScope: number
}

export interface Recording {
  id: RecordingId
  event?: EventRef | null
  title: string
  startedAt: string
  endedAt?: string | null
  stage: Stage
  templateId: TemplateId
  /** Started by "Always" rather than by a press. */
  automatic: boolean
  chunks: ChunkMeta[]
  partial: TrackSegment[]
  noteId?: NoteId | null
  /** What the person wrote down while it was recorded (from the panel's
   *  recording card), in the order written. The note keeps them. */
  notes?: RecordingNote[]
  /** The earlier recording of the same meeting this one carries on (a
   *  rejoin after trouble); its note is the one written into. */
  continues?: RecordingId | null
  /** The earlier recording the person said this one is not part of ("New
   *  note", "Separate note"): never carried on, nor filed under its meeting. */
  apartFrom?: RecordingId | null
  /** The recording whose call this one's took over from, when the shell
   *  could not tell whether it was the same conversation: the pipeline
   *  settles it, setting `continues` or `apartFrom`. */
  follows?: RecordingId | null
  /** The call application the recording began with, as the platform named it. */
  app?: string | null
  /** The pipeline already looked for the calendar meeting this belongs to. */
  linkChecked?: boolean
  /** The note's `updatedAt` as the pipeline last wrote it; a note still at
   *  that time has not been edited by the person. */
  noteWrittenAt?: string | null
  /** The microphone, as the shell that recorded it says; known once it ends. */
  mic?: MicHeard | null
  /** The computer or phone it was recorded on. */
  machine?: string | null
  /** The time zone it was recorded in. */
  tz?: string | null
  /** The next steps not suggested as tasks, because of something learned. */
  leftOut?: LeftOutStep[]
  updatedAt: string
}

/**
 * A next step Jatayu did not suggest as a task, because of something it has
 * learned. The note keeps it, and it can be made into a task from there.
 */
export interface LeftOutStep {
  /** Which of the recording's it is, from 1. */
  id: number
  /** The step as the notes put it. */
  words: string
  /** The task it makes. */
  title: string
  due?: string | null
  /** The learned line that left it out, and that line's words then. */
  line: string
  lineText: string
  at: string
  /** The task made of it. */
  made?: string | null
}

export type MicHeard = { type: 'named'; name: string } | { type: 'mixed' }

/** A line the person wrote down during a recording. */
export interface RecordingNote {
  /** How far into the recording it was written, in milliseconds. */
  atMs: number
  text: string
}

/** What `askRecording` answers: a question about a meeting while it is
 *  still being recorded, answered from what has been transcribed so far. */
export interface RecordingAnswer {
  answer: string
  /** Something had been transcribed to answer from; false when the answer
   *  only says that nothing has yet. */
  heard: boolean
}

/** Filter for `listRecordings`. */
export interface RecordingQuery {
  /** `Stage.type` values; empty means any. */
  stages?: string[]
  calendarId?: CalendarId | null
  /** Started at or after. */
  from?: string | null
  /** Started before. */
  to?: string | null
  limit?: number | null
}

export type Attribution =
  | { type: 'owner' }
  | { type: 'matched'; score: number }
  | { type: 'inferred' }
  | { type: 'named' }
  | { type: 'unknown' }

export interface Speaker {
  key: number
  label: string
  email?: string | null
  voiceprintId?: VoiceprintId | null
  how: Attribution
}

export interface Segment {
  startMs: number
  endMs: number
  speaker: number
  text: string
  /** How loud the line was, in dBFS; absent when it was not measured. */
  levelDb?: number | null
  /** How high the voice was; only on the owner's own microphone. */
  pitch?: PitchHistogram | null
}

/** Frames with a pitch, counted by semitone from `lowest` (as MIDI numbers). */
export interface PitchHistogram {
  lowest: number
  counts: number[]
}

/** One recording's share of a transcript. */
export interface TranscriptPart {
  recordingId?: RecordingId | null
  offsetMs: number
  startedAt: string
  endedAt?: string | null
  tz: string
  final: boolean
  inRoom?: boolean
  recogniser?: string
  callApp?: string | null
  machine?: string | null
  invited?: number | null
  series?: string | null
  mic?: MicHeard | null
  /** When there was a voice, in frames of 20 ms: quiet, voice, quiet, ... */
  micSpeech?: number[] | null
  systemSpeech?: number[] | null
}

/** One area of an eloquence score, with the words it was judged on. */
export interface AreaScore {
  /** 1 to 10. */
  score: number
  quote: string
  why?: string
}

/** How well the owner put it in a meeting. */
export interface Eloquence {
  clarity: AreaScore
  concision: AreaScore
  structure: AreaScore
  wording: AreaScore
  suggestion?: string
  model: string
  rubric: number
  judgedFrom: string
  judgedAt: string
}

/** What checking the scores keeps beside them. */
export interface EloquenceCheck {
  again?: [number, number, number, number] | null
  own?: number | null
  /** They have seen a score since, though it has gone with the lines it was
   *  of. Absent is no. */
  seen?: boolean
}

/** Settings > Meetings > Eloquence. */
export interface EloquenceSettings {
  enabled: boolean
  /** Its own model; absent is the assistant's. */
  model?: LLMConfig | null
  /** The model and rubric whose scores are drawn and tracked. The vault's to
   *  set (`trustEloquence`); a save cannot change it. */
  trusted?: string | null
}

/** Whether the scores mean anything. */
export interface EloquenceReport {
  meetings: number
  rated: number
  /** How far apart meetings are. */
  spread: number
  /** How far apart two scorings of one meeting are. */
  repeat: number
  /** Agreement with the owner's own order, -1 to 1. */
  agreement?: number | null
  /** The share of meetings whose four areas are all one number. */
  allOneNumber: number
  passed: boolean
  /** What it fell short on, in sentences; empty when it passed. */
  shortOn: string[]
}

export interface EloquenceCheckMeeting {
  noteId: NoteId
  title: string
  startedAt: string
  scored: boolean
  own?: number | null
  /** Its score has been seen since it was rated, so the rating stands. */
  locked: boolean
}

/** How checking the scores is going. */
export interface EloquenceCheckView {
  method?: string | null
  meetings: EloquenceCheckMeeting[]
  running: boolean
  problem?: string | null
  report?: EloquenceReport | null
  trusted: boolean
}

/** How the owner spoke in one meeting, as its note shows it. */
export interface MeetingSpeaking {
  observation?: Observation | null
  whyNone?: string | null
  leftOut: boolean
  eloquence?: Eloquence | null
  /** Its score is held back until the owner has rated it blind. */
  rateFirst: boolean
  scoring: boolean
}

export interface Transcript {
  id: TranscriptId
  noteId: NoteId
  recordingId?: RecordingId | null
  language?: string | null
  backend: string
  speakers: Speaker[]
  segments: Segment[]
  /** Everybody was heard on one microphone: a meeting in a room, not a call.
   *  Absent when false. */
  room?: boolean
  /** One per recording, in order; what how somebody spoke is worked out from. */
  parts?: TranscriptPart[]
  eloquence?: Eloquence | null
  eloquenceCheck?: EloquenceCheck | null
  /** Kept out of the owner's figures. */
  leftOut?: boolean
  createdAt: string
  updatedAt: string
}

/** A voice, without its vectors. */
export interface VoiceprintInfo {
  id: VoiceprintId
  name: string
  email?: string | null
  isOwner: boolean
  model: string
  samples: number
  /** A sample of the voice is kept with it, which taking other voices out of
   *  the microphone needs. */
  hasSample: boolean
  createdAt: string
  updatedAt: string
}

export type Offer = 'off' | 'ask' | 'always'

export interface CalendarFilter {
  calendarIds: CalendarId[]
  areaIds: AreaId[]
}

export interface MeetingSettings {
  enabled: boolean
  offer: Offer
  /** Also offer when another app starts using the microphone, not only when a
   *  calendar meeting starts. Off when `offer` is `off`, whatever this says. */
  micOffer: boolean
  calendars: CalendarFilter
  skippedSeries: string[]
  /** Whether an older build's transcriber, language and key have moved to the
   *  speech model in Settings → Models. The vault's to set; a save cannot
   *  change it. (Those three old fields still arrive from a vault that has not
   *  moved them yet; nothing here reads or writes them.) */
  speechMoved?: boolean
  /** The template a recording is written up from when nobody picked one. */
  defaultTemplate?: TemplateId | null
  /** Whether the old in-settings template list has moved to the shared
   *  templates. The vault's to set; a save cannot turn it off. */
  templatesMoved?: boolean
  voiceprints: boolean
  autoStop: boolean
  /** When `offer` is `ask`: a card in the corner of the screen, and a 15
   *  second countdown once the meeting is joined, before recording starts. */
  autoRecord: boolean
  summaryBudget?: number | null
  /** Names, products and acronyms to spell right in every meeting. Saved
   *  trimmed, each once, at most 100; the panel edits it one per line. */
  vocabulary: string[]
  /** The brief prepared before each meeting. */
  brief: MeetingBriefSettings
  /** Scoring how well you put it. */
  eloquence: EloquenceSettings
}

/** How meeting briefs are made. */
export interface MeetingBriefSettings {
  /** Prepare a brief before each meeting with other people in it. */
  enabled: boolean
  /** How long before a meeting its brief is prepared, in minutes. */
  leadMinutes: number
  /** Look on the web for an organisation nothing in the vault knows about.
   *  Sends only the organisation's name. */
  web: boolean
}

/** What to know before a meeting: where things stand, what is open between
 *  the person and the people coming, the invitation's agenda, who is coming,
 *  context, and what the person meant to raise. Made by the service before the
 *  meeting. */
export interface MeetingBrief {
  /** `event:{calendarId}:{uid}`, the key the meeting's offer has too. */
  key: string
  eventId: EventId
  calendarId: CalendarId
  uid: string
  title: string
  start: string
  end: string
  location?: string
  /** One line on where things stand, or what the meeting needs to settle. */
  summary?: string
  /** Open loops between the person and the people coming, most pressing
   *  first, each saying who owes what and since when: "You owe Jake the
   *  revised deck (you said by 21 Nov)". */
  open: string[]
  /** What the invitation says will be covered; empty when it says nothing. */
  agenda: string[]
  people: MeetingBriefPerson[]
  context: string[]
  talkingPoints: TalkingPoint[]
  sources: MeetingBriefSource[]
  /** Written up by a model, rather than the facts alone. */
  written: boolean
  /** What could not be looked at, in words. */
  gaps: string[]
  preparedAt: string
  /** The zone the person's times are told in; absent on an older brief. */
  tz?: string
  /**
   * The one thing the person is trying that matters walking into this
   * meeting: feedback about somebody coming, in a line. Private to them.
   */
  forYou?: string | null
}

export interface MeetingBriefPerson {
  name: string
  email?: string
  contact?: ItemId
  /** Who they are, in a line. */
  line: string
  /** Their answer to the invitation, from the event's guest list, when the
   *  calendar says. */
  response?: AttendeeResponse
}

export interface TalkingPoint {
  taskId: TaskId
  text: string
  /** Who it is to be raised with. */
  with: string
  done: boolean
}

export type MeetingBriefSourceKind =
  'invite' | 'mail' | 'note' | 'meeting' | 'contact' | 'task' | 'web'

export interface MeetingBriefSource {
  kind: MeetingBriefSourceKind
  /** A record's id, or a page's address. */
  id: string
  title: string
}

/** What `meetingSettings` answers: the settings, and what they add up to. */
export interface MeetingSettingsView {
  settings: MeetingSettings
  /** The platform's speech model meeting notes transcribe through, chosen in
   *  Settings → Models. `null` when none is. */
  speech: SpeechConfig | null
  /** A key is stored for where the speech model points. The key itself never
   *  leaves the vault. */
  hasKey: boolean
  /** The speech model is chosen and can run; the switch may be turned on. */
  usable: boolean
  /** Why not, in words, when `usable` is false. */
  problem?: string | null
  /** Audio leaves this machine with the chosen speech model. */
  remote: boolean
  /** Local speech is compiled into this build. */
  localSpeech: boolean
}

/**
 * A calendar meeting worth offering notes for, as the service describes it --
 * `jatayu_service::events::MeetingOffer`. The shell turns one of these into
 * a `MeetingOfferPayload` (see `api.ts`) by adding a `key`, a `source` and
 * the rest of what only it knows.
 */
export interface MeetingOffer {
  eventId: EventId
  calendarId: CalendarId
  uid: string
  series?: string | null
  title: string
  start: string
  end: string
  calendarName: string
  automatic: boolean
  joinUrl?: string | null
  /** Meeting notes are set up and a recording could start now. */
  ready: boolean
  /** The corner card, when offers ask first and the setting is on. */
  autoRecord?: boolean
}

/**
 * What `meeting_now` answers. The interface never calls it -- the desktop
 * shell does, when another application takes the microphone -- but it is on
 * the generated command surface, so its return type has to exist here.
 */
export interface MeetingNow {
  /** Offers are wanted at all: not switched off, and notes on or never set up. */
  offers: boolean
  /** `MeetingSettings.micOffer`. */
  micOffer: boolean
  /** A recording could start now. */
  ready: boolean
  /** The corner card, when offers ask first and the setting is on. */
  autoRecord?: boolean
  /** The calendar meeting on now, if there is one worth tying a recording to. */
  event: MeetingOffer | null
}

/** A downloadable model on this computer: a recogniser, the speech kit, or a
 *  decision model. */
export interface LocalModelInfo {
  /** `LocalModel` for a recogniser, `"speechKit"`, a `LocalDecisionModel`, or
   *  `"tinyAsr.…"` for one of TinyASR's packs. */
  id: string
  name: string
  description: string
  languages: string
  bytes: number
  installed: boolean
  /** The codes one of TinyASR's packs hears; absent on every other model. */
  languageCodes?: string[]
  /** Present while a download is running. */
  progress?: { done: number; total: number } | null
  /** The last download's failure, if it failed. */
  error?: string | null
}

export interface ModelBenchmark {
  /** Seconds of audio transcribed per second of work. */
  realtimeFactor: number
  /** The graphics cards it ran on; absent on the processor. */
  gpu?: string | null
}

/** Live state of the shell's capture, for the recording pill. */
export interface CaptureStatus {
  recordingId: RecordingId
  title: string
  automatic: boolean
  elapsedMs: number
  /** 0..1, recent RMS. */
  micLevel: number
  systemLevel: number
  /** The call track has been flat this long while the mic was live. */
  systemSilentMs: number
  /** System audio could not be opened on this machine; mic only. */
  systemUnavailable?: string | null
  /** When auto-stop will act, if armed. */
  autoStopAt?: string | null
}

/** `talk_stats`: the person's part in one meeting, from its transcript. */
export interface TalkStats {
  minutes: number
  speakers: number
  /** 0 to 1. */
  yourShare: number
  yourWords: number
  theirWords: number
  yourQuestions: number
  theirQuestions: number
  /** Longest stretch talking alone, in minutes. */
  longestMinutes: number
}

/** `meeting_voices`: one person's part in a meeting. */
export interface Voice {
  /** The speaker's key in the transcript. */
  key: number
  name: string
  you: boolean
  words: number
  /** Of the words spoken, 0 to 1. */
  share: number
  level?: VoiceLevel | null
  /** Words a minute; absent with too little of them to say. */
  pace?: number | null
}

/**
 * How loud somebody was, in dBFS: 0 is the loudest a recording can hold.
 * Never comparable between the person and the others on the call.
 */
export interface VoiceLevel {
  medianDb: number
  /** Their quiet lines (10th percentile), and their loud ones (90th). */
  lowDb: number
  highDb: number
  /** How many of their lines were measured: with few, the two above say nothing. */
  lines: number
  /** The person's own usual level; only on their own voice. */
  usualDb?: number | null
}

/**
 * The owner's recorded voice, for the desktop's microphone filter: a desk of
 * theirs connected from another computer asks for it (`owner_voice`).
 * Biometric -- never shown, only handed to the shell.
 */
export interface OwnerVoice {
  centroids: number[][]
  /** Base64 of little-endian 16-bit samples. */
  sample?: string | null
}

/** The tray's current or next meeting (`tray_summary`). */
export interface MeetingLine {
  text: string
  title: string
  joinUrl?: string | null
}

/** The tray's lines, worked out where the vault is (`tray_summary`). */
export interface TraySummary {
  assistant?: string | null
  meeting?: MeetingLine | null
}

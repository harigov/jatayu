// The meeting-notes half of the in-memory backend.
//
// Split out from `mock.ts` the way `mock-mail.ts` is, and for the same
// reason: this is a whole domain's worth of state -- settings, a recording
// history in every stage, transcripts, voiceprints, a model catalogue with a
// download that actually progresses -- and it deserves its own file rather
// than four hundred more lines in the one everything else already shares.
//
// One thing here that mail's mock does not need: a *capture* simulation.
// There is no native shell in a browser, so `meeting_start` / `meeting_stop`
// / `meeting_status` and the three events they drive
// (`meeting-status`, `meeting-still-on`, `meeting-offer`) are all reproduced
// here in JavaScript -- a `setInterval` standing in for the real four-times-
// a-second status poll, and `setTimeout`s standing in for a pipeline that
// would otherwise take minutes. The switch at the foot of this file answers the
// wire-name commands; `api.ts` wires the three event names to
// `mockOnMeetingStatus` and its two siblings.
//
// The shell owns pending offers in the real app (`meeting_offers`,
// `meeting_offer_answer`, and the `meeting-offer-settled` / `-failed` /
// `-setup` events); `pendingOffers` below stands in for that list.
//
// Dev-only triggers -- `mock_trigger_meeting_offer`,
// `mock_trigger_mic_offer` and `mock_trigger_still_on` -- are mock-only commands, called through
// `meetings.svelte.ts`'s own use of the untyped `callCommand` escape hatch
// in `api.ts`, the same one a real build never has a reason to reach for.
// There is no real command of either name; they exist so the offer banner
// and the "still on the call?" prompt can be exercised from a browser with
// nothing running underneath. `MeetingsPanel.svelte` draws the buttons for
// them, guarded on `isMock`.

import { VaultError } from '../types'
import type {
  CalendarFilter,
  CaptureStatus,
  DecisionBenchmark,
  EventRef,
  MeetingSettings,
  MeetingSettingsView,
  ModelBenchmark,
  Note,
  Recording,
  RecordingAnswer,
  RecordingId,
  RecordingNote,
  RecordingQuery,
  Segment,
  Speaker,
  SpeechConfig,
  LocalModelInfo,
  LeftOutStep,
  Stage,
  Transcript,
  VoiceprintId,
  VoiceprintInfo,
} from '../types'
import type { MeetingOfferAnswer, MeetingOfferPayload } from '../api'
import { mockRaiseChange } from './mock-jobs'
import { mockTemplate, mockTemplates } from './mock-templates'
import { mockMeetingBrief, mockPrepareMeetingBrief } from './mock-meeting-brief'
import { str, tasks, events, seedTask } from './mock-db'
import { isDownloaded } from '../models/tiny-asr'

// ── Small local helpers, independent of mock-db.ts's ────────────────────

let counter = 0
function newId(prefix: string): string {
  counter += 1
  return `${prefix}-${counter}`
}

function minutesAgo(n: number): string {
  return new Date(Date.now() - n * 60_000).toISOString()
}

function minutesFromNow(n: number): string {
  return new Date(Date.now() + n * 60_000).toISOString()
}

function para(...lines: string[]) {
  return lines.map((text) => ({
    type: 'paragraph',
    content: text ? [{ type: 'text', text }] : [],
  }))
}

// ── Settings ─────────────────────────────────────────────────────────

let settings: MeetingSettings = {
  enabled: false,
  offer: 'ask',
  micOffer: true,
  calendars: { calendarIds: [], areaIds: [] } satisfies CalendarFilter,
  skippedSeries: [],
  speechMoved: true,
  defaultTemplate: 'tpl-default',
  templatesMoved: true,
  voiceprints: false,
  autoStop: true,
  autoRecord: false,
  summaryBudget: null,
  vocabulary: ['Kubernetes', 'OKRs'],
  brief: { enabled: true, leadMinutes: 15, web: true },
  eloquence: { enabled: false },
}

/**
 * The platform's speech model as meeting notes see it: the speech card's
 * choice, and whether a key is stored for where it points. It lives with the
 * models in `mock-db.ts`, as it does in the real app, and is read from there --
 * see `mockMeetingsReadSpeechFrom` -- so this file never keeps a second copy.
 */
export interface MockSpeech {
  speech: SpeechConfig | null
  hasKey: boolean
}

let speechNow: () => MockSpeech = () => ({ speech: null, hasKey: false })

/** Where the speech model is read from: `mock.ts` says, once, at start. */
export function mockMeetingsReadSpeechFrom(read: () => MockSpeech): void {
  speechNow = read
}

function view(): MeetingSettingsView {
  const m = speechNow()
  const t = m.speech?.transcriber
  let usable = false
  let problem: string | null = 'Choose a speech model in Settings → Models first.'
  if (t) {
    if (t.type === 'local') {
      const kit = speechModels.find((x) => x.id === 'speechKit')
      if (isDownloaded(speechModels, t.model) && kit?.installed) {
        usable = true
        problem = null
      } else {
        problem = 'Download the speech kit and this recogniser in Settings → Models first.'
      }
    } else if (t.type === 'compatible') {
      if (t.baseUrl.trim() && t.model.trim()) {
        usable = true
        problem = null
      } else {
        problem = 'Give the speech model’s server an address and a model in Settings → Models.'
      }
    } else {
      // openAi or google
      if (m.hasKey) {
        usable = true
        problem = null
      } else {
        problem = 'Add a key for the speech model in Settings → Models.'
      }
    }
  }
  return {
    settings,
    speech: m.speech,
    hasKey: m.hasKey,
    usable,
    problem,
    remote: t != null && t.type !== 'local',
    localSpeech: true,
  }
}

export function mockMeetingSettings(): MeetingSettingsView {
  return view()
}

export function mockSaveMeetingSettings(next: MeetingSettings): MeetingSettingsView {
  const previous = settings
  settings = {
    ...next,
    templatesMoved: true,
    speechMoved: true,
    // Set by `trust_eloquence` alone, whatever a save carries.
    eloquence: { ...next.eloquence, trusted: previous.eloquence.trusted ?? null },
  }
  const v = view()
  if (next.enabled && !previous.enabled && !v.usable) {
    // Mirrors the real command's own refusal: turning them on with nothing
    // to transcribe with is rejected rather than silently accepted and left
    // dark. The attempted write does not stick.
    settings = previous
    throw new VaultError('unusable', v.problem ?? 'Meeting notes are not set up yet.')
  }
  return v
}

/** `trust_eloquence`: the method whose scores are used, or none. */
export function mockTrustEloquence(method: string | null): void {
  settings = { ...settings, eloquence: { ...settings.eloquence, trusted: method } }
}

/** A meeting from before, with its note and a short transcript, once. */
export function mockAddPastMeeting(noteId: string, title: string, at: string): void {
  if (transcripts.has(noteId)) return
  transcripts.set(noteId, {
    id: `tr-${noteId}`,
    noteId,
    recordingId: null,
    language: 'en',
    backend: 'local',
    speakers: [
      { key: 0, label: 'You', how: { type: 'owner' } },
      { key: 1, label: 'Unknown 1', how: { type: 'unknown' } },
    ],
    segments: [
      { startMs: 0, endMs: 3000, speaker: 1, text: 'Where did we get to last time?' },
      {
        startMs: 3100,
        endMs: 9000,
        speaker: 0,
        text: 'We agreed the order of the work, and I said I would write it up.',
      },
    ],
    createdAt: at,
    updatedAt: at,
  })
  sink?.addNote({
    id: noteId,
    title,
    body: { type: 'doc', content: para('Notes from the call.') },
    tags: ['meeting'],
    pinned: false,
    attachments: [],
    origin: 'meeting',
    createdAt: at,
    updatedAt: at,
  })
}

function fillPlaceholders(body: string): string {
  const values: Record<string, string> = {
    title: 'Design sync',
    date: 'Wednesday 16 September',
    start: '10:00',
    end: '10:30',
    duration: '30 minutes',
    organizer: 'Petra Iyer',
    attendees: 'You, Petra Iyer, Sam Okafor',
    present: 'You, Petra Iyer',
    calendar: 'Petra — Work',
  }
  return body.replace(/\{\{(\w+)\}\}/g, (m, name: string) => values[name] ?? m)
}

export async function mockPreviewMeetingTemplate(body: string): Promise<string> {
  // The real thing calls the assistant's model and can be slow or fail; the
  // mock just takes a moment, so the "Preview" button's loading state is
  // exercised without an actual model to ask.
  await new Promise((r) => setTimeout(r, 500))
  const filled = fillPlaceholders(body)
  // Replace an instruction paragraph -- the non-empty text under a heading
  // that is not itself a placeholder line -- with a canned sentence, the
  // same shape the real render produces: the heading survives, the
  // instruction does not.
  return filled
    .split('\n')
    .map((line) => {
      if (
        line.startsWith('#') ||
        line.startsWith('{{') ||
        line.trim() === '' ||
        line.startsWith('-')
      ) {
        return line
      }
      return 'Sample content the model would have written here, from the actual call.'
    })
    .join('\n')
}

export async function mockTestTranscriber(): Promise<void> {
  const v = view()
  if (!v.usable) throw new VaultError('unusable', v.problem ?? 'Nothing is configured yet.')
  await new Promise((r) => setTimeout(r, 400))
}

// ── Speech models ────────────────────────────────────────────────────

const speechModels: (LocalModelInfo & { installed: boolean })[] = [
  {
    id: 'speechKit',
    name: 'Speech kit',
    description:
      'Voice detection and speaker separation. Needed by every transcriber, local or not.',
    languages: '',
    bytes: 42_000_000,
    installed: false,
    progress: null,
    error: null,
  },
  {
    id: 'parakeetV3',
    name: 'Parakeet TDT v3',
    description: 'English & European languages, faster',
    languages: 'English & the major European languages',
    bytes: 660_000_000,
    installed: false,
    progress: null,
    error: null,
  },
  {
    id: 'voiceIsolation',
    name: 'Voice isolation (VoxLock)',
    description: 'Keeps your voice in the microphone and takes out other people talking over you.',
    languages: 'Any',
    bytes: 72_508_647,
    installed: false,
    progress: null,
    error: null,
  },
  {
    id: 'noiseFilter',
    name: 'Noise filter (DPDFNet)',
    description:
      'Takes noise that comes and goes out of the microphone: a fan, dishes, a keyboard.',
    languages: 'Any',
    bytes: 10_249_356,
    installed: false,
    progress: null,
    error: null,
  },
  {
    id: 'whisperTurbo',
    name: 'Whisper large-v3 turbo',
    description: 'Any language, slower',
    languages: 'Any language',
    bytes: 1_620_000_000,
    installed: false,
    progress: null,
    error: null,
  },
  {
    id: 'qwen3Asr17b',
    name: 'Qwen3-ASR 1.7B',
    description: 'The most accurate here, best with accents such as Indian English.',
    languages: 'English, Chinese, Hindi and 27 other languages',
    bytes: 2_520_744_288,
    installed: false,
    progress: null,
    error: null,
  },
  {
    id: 'qwen3Asr06b',
    name: 'Qwen3-ASR 0.6B',
    description: 'A smaller Qwen3-ASR: about a third of the size and quicker, and less accurate.',
    languages: 'English, Chinese, Hindi and 27 other languages',
    bytes: 1_019_141_728,
    installed: false,
    progress: null,
    error: null,
  },
  {
    id: 'cohereNano',
    name: 'Cohere Transcribe Nano',
    description:
      'Small and accurate: close to the largest models here in about half a gigabyte. Quick on a graphics card.',
    languages: 'English, Spanish, French, German and 10 other languages',
    bytes: 473_022_432,
    installed: false,
    progress: null,
    error: null,
  },
  {
    id: 'cohereLarge',
    name: 'Cohere Transcribe',
    description:
      'The full-size Cohere recognizer: more accurate than Nano, and more than twice the size. Best on a graphics card.',
    languages: 'English, Spanish, French, German and 10 other languages',
    bytes: 1_213_466_336,
    installed: false,
    progress: null,
    error: null,
  },
  // TinyASR's packs: the service lists all of them; a few are enough here.
  ...(
    [
      ['en-es-it-pt', 'English, Spanish, Italian and Portuguese', 38_016_698],
      ['hi-mr-ur', 'Hindi, Marathi and Urdu', 37_660_439],
      ['ta-te-kn-ml', 'Tamil, Telugu, Kannada and Malayalam', 44_564_251],
    ] as const
  ).map(([group, name, bytes]) => ({
    id: `tinyAsr.${group}`,
    name,
    description: 'TinyASR, a small recognizer that runs on the processor.',
    languages: name,
    languageCodes: group.split('-'),
    bytes,
    installed: false,
    progress: null,
    error: null,
  })),
  // The decision models share the catalogue, as in `local::files`; listed by
  // `decision_models`, not `speech_models`.
  {
    id: 'd3Lite',
    name: 'd3-lite',
    description:
      'The smallest and quickest, and the least sure: in testing it put about one plain message in ten in the wrong category.',
    languages: 'English, best',
    bytes: 1_082_017_408,
    installed: false,
    progress: null,
    error: null,
  },
  {
    id: 'd3Nano',
    name: 'd3-nano',
    description:
      'Recommended. As good as d3-mini in testing, in about two thirds of the time and under half the memory.',
    languages: 'English, best',
    bytes: 1_560_462_944,
    installed: false,
    progress: null,
    error: null,
  },
  {
    id: 'd3Mini',
    name: 'd3-mini',
    description:
      'The largest and most accurate, and the slowest: several seconds a message on most computers.',
    languages: 'English, best',
    bytes: 3_707_523_584,
    installed: false,
    progress: null,
    error: null,
  },
]

const DECISION_MODELS = ['d3Lite', 'd3Nano', 'd3Mini']

const downloadTimers = new Map<string, ReturnType<typeof setInterval>>()

export function mockSpeechModels(): LocalModelInfo[] {
  return speechModels.filter((m) => !DECISION_MODELS.includes(m.id)).map((m) => ({ ...m }))
}

export function mockDecisionModels(): LocalModelInfo[] {
  return speechModels.filter((m) => DECISION_MODELS.includes(m.id)).map((m) => ({ ...m }))
}

export async function mockBenchmarkDecisionModel(id: string): Promise<DecisionBenchmark> {
  await new Promise((r) => setTimeout(r, 600))
  const ms = id === 'd3Lite' ? 900 : id === 'd3Nano' ? 1800 : 4200
  return { loadMs: 400, msPerMessage: ms, gpu: null }
}

export function mockDownloadSpeechModel(id: string): void {
  const model = speechModels.find((m) => m.id === id)
  if (!model || model.installed) return
  const existing = downloadTimers.get(id)
  if (existing) return
  model.error = null
  model.progress = { done: 0, total: model.bytes }
  const timer = setInterval(() => {
    if (!model.progress) return
    model.progress = {
      done: Math.min(model.bytes, model.progress.done + model.bytes / 8),
      total: model.bytes,
    }
    if (model.progress.done >= model.bytes) {
      clearInterval(timer)
      downloadTimers.delete(id)
      model.installed = true
      model.progress = null
    }
  }, 300)
  downloadTimers.set(id, timer)
}

export function mockCancelSpeechModelDownload(id: string): void {
  const timer = downloadTimers.get(id)
  if (timer) clearInterval(timer)
  downloadTimers.delete(id)
  const model = speechModels.find((m) => m.id === id)
  if (model) model.progress = null
}

export function mockDeleteSpeechModel(id: string): void {
  const model = speechModels.find((m) => m.id === id)
  if (!model) return
  mockCancelSpeechModelDownload(id)
  model.installed = false
}

export async function mockBenchmarkSpeechModel(id: string): Promise<ModelBenchmark> {
  await new Promise((r) => setTimeout(r, 600))
  if (id.startsWith('qwen3Asr')) {
    return { realtimeFactor: id === 'qwen3Asr17b' ? 18 : 31, gpu: 'NVIDIA GeForce RTX 3070' }
  }
  const factor = id === 'parakeetV3' ? 4.2 : id === 'whisperTurbo' ? 1.1 : 2.5
  return { realtimeFactor: factor }
}

// ── Voiceprints ──────────────────────────────────────────────────────

let voiceprints: VoiceprintInfo[] = [
  {
    id: 'vp-you',
    name: 'You',
    isOwner: true,
    model: 'v1',
    samples: 4,
    hasSample: false,
    createdAt: minutesAgo(60 * 24 * 20),
    updatedAt: minutesAgo(60 * 24 * 2),
  },
  {
    id: 'vp-petra',
    name: 'Petra Iyer',
    email: 'petra@example.com',
    isOwner: false,
    model: 'v1',
    samples: 2,
    hasSample: false,
    createdAt: minutesAgo(60 * 24 * 10),
    updatedAt: minutesAgo(60 * 24 * 10),
  },
]

export function mockListVoiceprints(): VoiceprintInfo[] {
  return voiceprints
}

export function mockDeleteVoiceprint(id: VoiceprintId): void {
  voiceprints = voiceprints.filter((v) => v.id !== id)
}

export function mockDeleteAllVoiceprints(): void {
  voiceprints = []
}

// ── The microphone (the shell's, per machine) ──────────────────────────

let microphone = {
  onlyMyVoice: false,
  strictness: 'balanced' as 'lenient' | 'balanced' | 'strict',
  isolateVoice: false,
  strongNoiseFilter: false,
}

export function mockMicrophoneSettings() {
  const owner = voiceprints.find((v) => v.isOwner)
  return {
    ...microphone,
    voiceRecorded: !!owner,
    voiceSample: !!owner?.hasSample,
    problem: null,
    models: filterModels.map((m) => ({ ...m })),
  }
}

const filterModels: LocalModelInfo[] = [
  {
    id: 'voiceIsolation',
    name: 'Voice isolation (VoxLock)',
    description: 'Keeps your voice in the microphone and takes out other people talking over you.',
    languages: 'Any',
    bytes: 72_508_647,
    installed: false,
  },
  {
    id: 'noiseFilter',
    name: 'Noise filter (DPDFNet)',
    description:
      'Takes noise that comes and goes out of the microphone: a fan, dishes, a keyboard.',
    languages: 'Any',
    bytes: 10_000_000,
    installed: false,
  },
]

/** A download finishes at once here. */
export function mockMicrophoneModel(args: Record<string, unknown>) {
  const model = filterModels.find((m) => m.id === args.id)
  if (!model) throw new VaultError('invalid', `${str(args.id)} is not a microphone filter`)
  if (args.action !== 'cancel') model.installed = args.action === 'download'
  return mockMicrophoneSettings()
}

export function mockSetMicrophoneSettings(args: Record<string, unknown>) {
  const pick = <T>(v: unknown, was: T): T => (v === null || v === undefined ? was : (v as T))
  microphone = {
    onlyMyVoice: pick(args.onlyMyVoice, microphone.onlyMyVoice),
    strictness: pick(args.strictness, microphone.strictness),
    isolateVoice: pick(args.isolateVoice, microphone.isolateVoice),
    strongNoiseFilter: pick(args.strongNoiseFilter, microphone.strongNoiseFilter),
  }
  return mockMicrophoneSettings()
}

export async function mockEnrolVoice(): Promise<VoiceprintInfo> {
  await new Promise((r) => setTimeout(r, 300))
  const existing = voiceprints.find((v) => v.isOwner)
  if (existing) {
    existing.samples += 1
    existing.hasSample = true
    existing.updatedAt = new Date().toISOString()
    return existing
  }
  const v: VoiceprintInfo = {
    id: newId('vp'),
    name: 'You',
    isOwner: true,
    model: 'v1',
    samples: 1,
    hasSample: true,
    createdAt: new Date().toISOString(),
    updatedAt: new Date().toISOString(),
  }
  voiceprints = [...voiceprints, v]
  return v
}

// ── The seed recordings and their notes/transcripts ─────────────────

function sampleEvent(overrides: Partial<EventRef> = {}): EventRef {
  return {
    calendarId: 'c-work',
    uid: 'evt-design-sync',
    title: 'Design sync',
    start: minutesAgo(45),
    end: minutesAgo(15),
    tz: Intl.DateTimeFormat().resolvedOptions().timeZone,
    organizer: 'petra@example.com',
    attendees: ['you@example.com', 'petra@example.com', 'sam@example.com'],
    joinUrl: 'https://meet.google.com/abc-defg-hij',
    calendarName: 'Petra — Work',
    ...overrides,
  }
}

const DONE_NOTE_ID = 'n-meeting-done'

const doneNote: Note = {
  id: DONE_NOTE_ID,
  title: 'Design sync',
  body: {
    type: 'doc',
    content: [
      { type: 'heading', attrs: { level: 2 }, content: [{ type: 'text', text: 'Summary' }] },
      ...para(
        'Petra and Sam walked through the new onboarding flow. The empty state was the main sticking point; everything else is close to ready.',
      ),
      { type: 'heading', attrs: { level: 2 }, content: [{ type: 'text', text: 'Decisions' }] },
      ...para('Ship the simplified empty state — agreed by Petra and you.'),
      { type: 'heading', attrs: { level: 2 }, content: [{ type: 'text', text: 'Action items' }] },
      ...para('Sam — mock up the empty state — by Friday.'),
    ],
  },
  tags: ['meeting'],
  pinned: false,
  attachments: [],
  origin: 'meeting',
  createdAt: minutesAgo(15),
  updatedAt: minutesAgo(15),
}

function doneTranscript(): Transcript {
  const speakers: Speaker[] = [
    { key: 0, label: 'You', how: { type: 'owner' } },
    {
      key: 1,
      label: 'Petra Iyer',
      email: 'petra@example.com',
      voiceprintId: 'vp-petra',
      how: { type: 'matched', score: 0.91 },
    },
    { key: 2, label: 'Unknown 1', how: { type: 'unknown' } },
  ]
  const segments: Segment[] = [
    { startMs: 0, endMs: 4200, speaker: 1, text: "Let's start with the onboarding flow." },
    {
      startMs: 4300,
      endMs: 9800,
      speaker: 0,
      text: 'Sure — the main thing I want to get to is the empty state.',
    },
    {
      startMs: 9900,
      endMs: 15600,
      speaker: 2,
      text: 'I think the current one is a bit bare, honestly.',
    },
    { startMs: 15700, endMs: 22000, speaker: 1, text: 'Agreed. Can we simplify it before Friday?' },
    {
      startMs: 22100,
      endMs: 26000,
      speaker: 0,
      text: "Let's do that — I'll get Sam to mock it up.",
    },
  ]
  return {
    id: 'tr-done',
    noteId: DONE_NOTE_ID,
    recordingId: 'rec-done',
    language: 'en',
    backend: 'openAi',
    speakers,
    segments,
    createdAt: minutesAgo(14),
    updatedAt: minutesAgo(14),
  }
}

const transcripts = new Map<string, Transcript>([[DONE_NOTE_ID, doneTranscript()]])

/** The finished meeting's steps that something learned kept from being
 *  suggested, by note. */
const leftOut = new Map<string, LeftOutStep[]>([
  [
    DONE_NOTE_ID,
    [
      {
        id: 1,
        words: 'Thank Sam for joining on short notice',
        title: 'Thank Sam',
        line: 'courtesies',
        lineText: 'Leave a thank-you in the notes.',
        at: minutesAgo(14),
      },
      {
        id: 2,
        words: 'Keep an eye on how the empty state reads',
        title: 'Watch how the empty state reads',
        line: 'watching',
        lineText: 'Leave things to keep an eye on in the notes.',
        at: minutesAgo(14),
      },
    ],
  ],
])

function mockLeftOutSteps(noteId: string): LeftOutStep[] {
  return structuredClone((leftOut.get(noteId) ?? []).filter((s) => !s.made))
}

function mockMakeLeftOutTask(noteId: string, id: number) {
  const step = leftOut.get(noteId)?.find((s) => s.id === id && !s.made)
  if (!step) throw new VaultError('not_found', 'That step isn’t there any more.')
  const now = new Date().toISOString()
  const task = seedTask({
    title: step.title,
    dueDate: step.due ?? undefined,
    createdAt: now,
    updatedAt: now,
  })
  tasks.push(task)
  step.made = task.id
  mockRaiseChange({ kind: 'task', op: 'created', id: task.id, origin: 'mock-meetings' })
  mockRaiseChange({ kind: 'recording', op: 'updated', id: 'rec-done', origin: 'mock-meetings' })
  return structuredClone(task)
}

let recordings: Recording[] = [
  {
    id: 'rec-transcribing',
    event: sampleEvent({
      uid: 'evt-standup',
      title: 'Morning standup',
      start: minutesAgo(8),
      end: minutesFromNow(7),
    }),
    title: 'Morning standup',
    startedAt: minutesAgo(8),
    endedAt: minutesAgo(0),
    stage: { type: 'transcribing' } satisfies Stage,
    templateId: 'tpl-default',
    automatic: true,
    chunks: [],
    partial: [],
    noteId: null,
    updatedAt: minutesAgo(0),
  },
  {
    id: 'rec-identifying',
    event: sampleEvent({
      uid: 'evt-1-1',
      title: '1:1 with Sam',
      start: minutesAgo(35),
      end: minutesAgo(5),
    }),
    title: '1:1 with Sam',
    startedAt: minutesAgo(35),
    endedAt: minutesAgo(4),
    stage: { type: 'identifying' } satisfies Stage,
    templateId: 'tpl-default',
    automatic: false,
    chunks: [],
    partial: [],
    noteId: null,
    updatedAt: minutesAgo(4),
  },
  {
    id: 'rec-summarising',
    event: sampleEvent({
      uid: 'evt-retro',
      title: 'Sprint retro',
      start: minutesAgo(70),
      end: minutesAgo(20),
    }),
    title: 'Sprint retro',
    startedAt: minutesAgo(70),
    endedAt: minutesAgo(19),
    stage: { type: 'summarising' } satisfies Stage,
    templateId: 'tpl-brief',
    automatic: false,
    chunks: [],
    partial: [],
    noteId: null,
    updatedAt: minutesAgo(19),
  },
  {
    id: 'rec-failed',
    event: sampleEvent({
      uid: 'evt-planning',
      title: 'Quarterly planning',
      start: minutesAgo(150),
      end: minutesAgo(90),
    }),
    title: 'Quarterly planning',
    startedAt: minutesAgo(150),
    endedAt: minutesAgo(89),
    stage: {
      type: 'failed',
      reason: 'The transcription service returned an error: rate limited. Try again in a minute.',
      at: { type: 'transcribing' },
    } satisfies Stage,
    templateId: 'tpl-default',
    automatic: false,
    chunks: [],
    partial: [],
    noteId: null,
    updatedAt: minutesAgo(89),
  },
  {
    id: 'rec-done',
    event: sampleEvent(),
    title: 'Design sync',
    startedAt: minutesAgo(45),
    endedAt: minutesAgo(15),
    stage: { type: 'done' } satisfies Stage,
    templateId: 'tpl-default',
    automatic: false,
    chunks: [],
    partial: [],
    noteId: DONE_NOTE_ID,
    updatedAt: minutesAgo(15),
  },
]

export function mockMeetingsSeedNotes(): Note[] {
  return [doneNote]
}

// ── The note sink: how the live simulation's pipeline writes a note ────
//
// `notes` is `mock-db.ts`'s array. `mock.ts` hands this file one closure at
// load time that can add to it -- the smallest surface that lets a pipeline
// finishing here produce a note there.

interface NoteSink {
  addNote(note: Note): void
}
let sink: NoteSink | null = null
export function mockMeetingsInit(s: NoteSink) {
  sink = s
}

export function mockListRecordings(query: RecordingQuery): Recording[] {
  return recordings
    .filter((r) => {
      if (query.stages?.length && !query.stages.includes(r.stage.type)) return false
      if (query.calendarId && r.event?.calendarId !== query.calendarId) return false
      if (query.from && r.startedAt < query.from) return false
      if (query.to && r.startedAt > query.to) return false
      return true
    })
    .sort((a, b) => b.startedAt.localeCompare(a.startedAt))
    .slice(0, query.limit ?? undefined)
}

export function mockGetRecording(id: RecordingId): Recording {
  const r = recordings.find((x) => x.id === id)
  if (!r) throw new VaultError('notFound', 'no such recording')
  return r
}

export function mockActiveRecording(): Recording | null {
  if (!activeCapture) return null
  return recordings.find((r) => r.id === activeCapture!.recordingId) ?? null
}

export function mockDeleteRecording(id: RecordingId): void {
  recordings = recordings.filter((r) => r.id !== id)
}

export function mockRetryRecording(id: RecordingId): Recording {
  const r = recordings.find((x) => x.id === id)
  if (!r) throw new VaultError('notFound', 'no such recording')
  if (r.stage.type !== 'failed') return r
  // Back into the pipeline. The real backend resumes at the stage that
  // failed; the mock always restarts from transcribing, which is close
  // enough to exercise "Retry" without a second copy of the stage table.
  r.stage = { type: 'transcribing' }
  r.updatedAt = new Date().toISOString()
  runPipeline(r)
  return r
}

export function mockDiscardRecording(id: RecordingId): void {
  recordings = recordings.filter((r) => r.id !== id)
}

/** `separate_recording`: a recording being made that carries on an earlier
 *  one becomes a note of its own, as the real one does -- refused once it has
 *  stopped, or when it carries nothing on. */
export function mockSeparateRecording(id: RecordingId, title: string | null): Recording {
  const r = recordings.find((x) => x.id === id)
  if (!r) throw new VaultError('notFound', 'no such recording')
  if (r.stage.type !== 'recording') {
    throw new VaultError('invalid', 'Only a recording still being made can be kept apart.')
  }
  if (!r.continues) throw new VaultError('invalid', 'This recording does not carry on another one.')
  const earlier = recordings.find((x) => x.id === r.continues)
  const same = !r.event || (earlier?.event != null && earlier.event.uid === r.event.uid)
  if (same) {
    r.event = null
    r.title = title?.trim() || 'Recording'
  }
  r.apartFrom = r.continues
  r.continues = null
  r.updatedAt = new Date().toISOString()
  return r
}

/** A line written on the panel's recording card: kept on the recording, at
 *  how far into it it was written. Refused once it has stopped, as the real
 *  one is. */
export function mockAddRecordingNote(id: RecordingId, text: string): RecordingNote {
  const r = recordings.find((x) => x.id === id)
  if (!r) throw new VaultError('notFound', 'no such recording')
  if (r.stage.type !== 'recording') {
    throw new VaultError('invalid', 'That meeting is no longer being recorded.')
  }
  const line = text.trim()
  if (!line) throw new VaultError('invalid', 'There is nothing to write down.')
  const note: RecordingNote = {
    atMs: Math.max(0, Date.now() - Date.parse(r.startedAt)),
    text: line,
  }
  r.notes = [...(r.notes ?? []), note]
  r.updatedAt = new Date().toISOString()
  return note
}

/** A question about the meeting so far. Nothing is transcribed in a browser,
 *  so the answer says so, as the real one does before anything is heard. */
export async function mockAskRecording(
  id: RecordingId,
  question: string,
): Promise<RecordingAnswer> {
  const r = recordings.find((x) => x.id === id)
  if (!r) throw new VaultError('notFound', 'no such recording')
  if (!question.trim()) throw new VaultError('invalid', 'Ask something about the meeting.')
  await new Promise((resolve) => setTimeout(resolve, 400))
  if (r.partial.length === 0) {
    return {
      answer: 'Nothing has been transcribed yet, so there is nothing to go on.',
      heard: false,
    }
  }
  const last = r.partial[r.partial.length - 1]!
  return { answer: `So far the last thing said was: “${last.text}”`, heard: true }
}

export function mockGetTranscript(noteId: string): Transcript | null {
  return transcripts.get(noteId) ?? null
}

export function mockNameSpeaker(opts: {
  noteId: string
  speakerKey: number
  name: string
  email?: string | null
}): Transcript {
  const t = transcripts.get(opts.noteId)
  if (!t) throw new VaultError('notFound', 'no transcript for that note')
  const speaker = t.speakers.find((s) => s.key === opts.speakerKey)
  if (!speaker) throw new VaultError('notFound', 'no such speaker')
  speaker.label = opts.name
  speaker.email = opts.email ?? speaker.email ?? null
  speaker.how = { type: 'named' }
  t.updatedAt = new Date().toISOString()
  return t
}

export async function mockRewriteMeetingNote(noteId: string, templateId: string): Promise<string> {
  const tpl =
    mockTemplate(templateId) ??
    mockTemplates().find((t) => t.uses.includes('meetings')) ??
    mockTemplates()[0]!
  await new Promise((r) => setTimeout(r, 500))
  const t = transcripts.get(noteId)
  const present = t
    ? [
        ...new Set(
          t.segments.map((s) => t.speakers.find((sp) => sp.key === s.speaker)?.label ?? 'Unknown'),
        ),
      ].join(', ')
    : 'You'
  return fillPlaceholders(tpl.body)
    .replace('{{present}}', present)
    .split('\n')
    .map((line) => {
      if (line.startsWith('#') || line.trim() === '' || line.startsWith('-')) return line
      return 'Rewritten from the transcript, now that a speaker has been named.'
    })
    .join('\n')
}

export function mockDismissMeetingOffer(uid: string, series: string | null, never: boolean): void {
  const key = series ?? uid
  if (never && !settings.skippedSeries.includes(key)) {
    settings = { ...settings, skippedSeries: [...settings.skippedSeries, key] }
  }
}

// ── Capture simulation ──────────────────────────────────────────────

let activeCapture: CaptureStatus | null = null
let captureTimer: ReturnType<typeof setInterval> | null = null

const statusHandlers = new Set<(s: CaptureStatus | null) => void>()
const stillOnHandlers = new Set<(id: RecordingId) => void>()
const offerHandlers = new Set<(o: MeetingOfferPayload) => void>()
const offerSettledHandlers = new Set<(key: string) => void>()
const offerFailedHandlers = new Set<(key: string, message: string) => void>()
const offerSetupHandlers = new Set<(key: string) => void>()
const countdownHandlers = new Set<(key: string, seconds: number | null) => void>()
const countdowns = new Map<string, ReturnType<typeof setInterval>>()
/** The shell's list of unanswered offers, oldest first. */
const pendingOffers: MeetingOfferPayload[] = []

export function mockOnMeetingStatus(handler: (s: CaptureStatus | null) => void): void {
  statusHandlers.add(handler)
}
export function mockOnMeetingStillOn(handler: (id: RecordingId) => void): void {
  stillOnHandlers.add(handler)
}
export function mockOnMeetingOffer(handler: (o: MeetingOfferPayload) => void): void {
  offerHandlers.add(handler)
}

export function mockOnMeetingOfferSettled(handler: (key: string) => void): void {
  offerSettledHandlers.add(handler)
}
export function mockOnMeetingOfferFailed(handler: (key: string, message: string) => void): void {
  offerFailedHandlers.add(handler)
}
export function mockOnMeetingOfferSetup(handler: (key: string) => void): void {
  offerSetupHandlers.add(handler)
}
export function mockOnMeetingCountdown(
  handler: (key: string, seconds: number | null) => void,
): void {
  countdownHandlers.add(handler)
}

function emitCountdown(key: string, seconds: number | null): void {
  for (const h of countdownHandlers) h(key, seconds)
}

function clearCountdown(key: string): void {
  const timer = countdowns.get(key)
  if (timer) clearInterval(timer)
  countdowns.delete(key)
  emitCountdown(key, null)
}

function emitStatus() {
  const snapshot = activeCapture ? { ...activeCapture } : null
  for (const h of statusHandlers) h(snapshot)
}

export function mockMeetingStatus(): CaptureStatus | null {
  return activeCapture ? { ...activeCapture } : null
}

export function mockMeetingStart(opts: {
  eventId?: string | null
  title?: string | null
  templateId?: string | null
  automatic?: boolean
}): Recording {
  if (activeCapture) throw new VaultError('busy', 'Already recording a call.')
  const event = opts.eventId
    ? sampleEvent({ uid: opts.eventId, title: opts.title ?? undefined })
    : null
  const r: Recording = {
    id: newId('rec'),
    event,
    title: opts.title ?? event?.title ?? 'Recording',
    startedAt: new Date().toISOString(),
    endedAt: null,
    stage: { type: 'recording' },
    templateId: opts.templateId ?? settings.defaultTemplate ?? 'tpl-default',
    automatic: opts.automatic ?? false,
    chunks: [],
    partial: [],
    noteId: null,
    updatedAt: new Date().toISOString(),
  }
  recordings = [r, ...recordings]
  activeCapture = {
    recordingId: r.id,
    title: r.title,
    automatic: r.automatic,
    elapsedMs: 0,
    micLevel: 0,
    systemLevel: 0,
    systemSilentMs: 0,
    systemUnavailable: null,
    // Armed against the event's own end, when there is one to arm against.
    autoStopAt: settings.autoStop && event ? event.end : null,
  }
  if (captureTimer) clearInterval(captureTimer)
  captureTimer = setInterval(() => {
    if (!activeCapture) return
    activeCapture = {
      ...activeCapture,
      elapsedMs: activeCapture.elapsedMs + 300,
      micLevel: 0.15 + Math.random() * 0.5,
      systemLevel: 0.1 + Math.random() * 0.45,
    }
    emitStatus()
  }, 300)
  emitStatus()
  return r
}

export function mockMeetingStop(discard: boolean): void {
  if (!activeCapture) return
  const id = activeCapture.recordingId
  if (captureTimer) clearInterval(captureTimer)
  captureTimer = null
  activeCapture = null
  emitStatus()
  const r = recordings.find((x) => x.id === id)
  if (!r) return
  if (discard) {
    recordings = recordings.filter((x) => x.id !== id)
    return
  }
  r.endedAt = new Date().toISOString()
  r.stage = { type: 'transcribing' }
  r.updatedAt = new Date().toISOString()
  runPipeline(r)
}

/**
 * The line a call's draft note carries until its summary lands -- what the
 * pipeline writes as a placeholder body the moment the call ends.
 */
const DRAFT_LINE = 'The summary is being written.'

/** Walk a recording through the rest of the pipeline, a second or so a stage. */
function runPipeline(r: Recording) {
  const STAGE_MS = 900
  // The mock has no event stream of its own, so the pipeline raises the
  // changes a real one would: the router then refreshes what is on screen
  // exactly as it does for the real service.
  const raise = (
    kind: 'recording' | 'note' | 'transcript',
    op: 'created' | 'updated',
    id: string,
  ) => mockRaiseChange({ kind, op, id, origin: 'mock-meetings' })
  const advance = (next: Stage) => {
    const live = recordings.find((x) => x.id === r.id)
    if (!live) return
    live.stage = next
    live.updatedAt = new Date().toISOString()
    raise('recording', 'updated', live.id)
  }
  setTimeout(() => {
    // Transcription ended: the draft note exists now, with the transcript and
    // a placeholder body, and the recording points at it.
    const live = recordings.find((x) => x.id === r.id)
    if (!live) return
    const noteId = newId('n-meeting')
    const now = new Date().toISOString()
    transcripts.set(noteId, {
      id: newId('tr'),
      noteId,
      recordingId: live.id,
      language: 'en',
      backend: 'local',
      speakers: [
        { key: 0, label: 'You', how: { type: 'owner' } },
        { key: 1, label: 'Others', how: { type: 'unknown' } },
      ],
      segments: [
        { startMs: 0, endMs: 3000, speaker: 1, text: 'Right, shall we get started?' },
        { startMs: 3100, endMs: 7000, speaker: 0, text: "Yes — let's go through the agenda." },
      ],
      createdAt: now,
      updatedAt: now,
    })
    const note: Note = {
      id: noteId,
      title: live.title,
      body: { type: 'doc', content: para(DRAFT_LINE) },
      tags: ['meeting'],
      pinned: false,
      attachments: [],
      origin: 'meeting',
      createdAt: now,
      updatedAt: now,
    }
    sink?.addNote(note)
    live.noteId = noteId
    advance({ type: 'identifying' })
    raise('note', 'created', noteId)
    raise('transcript', 'created', noteId)
    setTimeout(() => {
      advance({ type: 'summarising' })
      setTimeout(() => {
        const finished = recordings.find((x) => x.id === r.id)
        if (!finished) return
        const t = transcripts.get(noteId)
        if (t) {
          t.speakers = [
            { key: 0, label: 'You', how: { type: 'owner' } },
            { key: 1, label: 'Unknown 1', how: { type: 'unknown' } },
          ]
          t.updatedAt = new Date().toISOString()
          raise('transcript', 'updated', noteId)
        }
        // The summary replaces the placeholder in place, as the pipeline
        // does: the same note, a newer `updatedAt`.
        note.body = {
          type: 'doc',
          content: [
            {
              type: 'heading',
              attrs: { level: 2 },
              content: [{ type: 'text', text: 'Summary' }],
            },
            ...para('Written from the recording just finished.'),
          ],
        }
        note.updatedAt = new Date().toISOString()
        raise('note', 'updated', noteId)
        finished.stage = { type: 'done' }
        finished.updatedAt = new Date().toISOString()
        raise('recording', 'updated', finished.id)
      }, STAGE_MS)
    }, STAGE_MS)
  }, STAGE_MS)
}

// ── Dev-only triggers ────────────────────────────────────────────────
//
// `mock_trigger_meeting_offer` and `mock_trigger_still_on` are not real
// commands -- see the module doc. Called by `MeetingsPanel`'s "Simulate"
// section, shown only when `isMock`.

/** Could a recording start now -- what the shell's `ready` says. */
function offersReady(): boolean {
  return settings.enabled && view().usable
}

function raiseOffer(payload: MeetingOfferPayload): void {
  if (!payload.automatic) pendingOffers.push(payload)
  for (const h of offerHandlers) h(payload)
}

export function mockTriggerMeetingOffer(automatic: boolean): void {
  const eventId = newId('evt-offer')
  const calendarId = newId('cal-offer')
  const uid = `evt-offer-${eventId}`
  const payload: MeetingOfferPayload = {
    key: `event:${calendarId}:${uid}`,
    source: 'calendar',
    eventId,
    calendarId,
    uid,
    title: 'Design sync',
    start: new Date().toISOString(),
    end: minutesFromNow(30),
    calendarName: 'Petra — Work',
    app: null,
    // Half of them have a link, so both button layouts can be seen.
    joinUrl: counter % 2 === 0 ? 'https://meet.google.com/abc-defg-hij' : null,
    ready: automatic || offersReady(),
    automatic,
    autoRecord: !automatic && settings.offer === 'ask' && settings.autoRecord && offersReady(),
  }
  if (automatic) {
    const r = mockMeetingStart({ eventId, title: payload.title, automatic: true })
    payload.recordingId = r.id
  }
  raiseOffer(payload)
}

/** Another app took the microphone, with or without a calendar meeting on. */
export function mockTriggerMicOffer(withEvent: boolean): void {
  const base = {
    source: 'microphone' as const,
    app: 'Zoom',
    ready: offersReady(),
    automatic: false,
    autoRecord: settings.offer === 'ask' && settings.autoRecord && offersReady(),
  }
  // The microphone going live is the join, so the shell counts down.
  const raiseJoined = (payload: MeetingOfferPayload) => {
    raiseOffer(payload)
    if (payload.autoRecord) armMockCountdown(payload)
  }
  if (!withEvent) {
    raiseJoined({
      ...base,
      key: newId('mic'),
      eventId: null,
      calendarId: null,
      uid: null,
      title: 'Call',
      start: null,
      end: null,
      calendarName: null,
      joinUrl: null,
    })
    return
  }
  const eventId = newId('evt-offer')
  const calendarId = newId('cal-offer')
  const uid = `evt-offer-${eventId}`
  raiseJoined({
    ...base,
    key: `event:${calendarId}:${uid}`,
    eventId,
    calendarId,
    uid,
    title: 'Design sync',
    start: new Date().toISOString(),
    end: minutesFromNow(30),
    calendarName: 'Petra — Work',
    joinUrl: null,
  })
}

/** `meeting_offers`: what is still waiting for an answer. */
export function mockMeetingOffers(): MeetingOfferPayload[] {
  return pendingOffers.map((o) => ({ ...o }))
}

/** `meeting_offer_answer`, as the shell would do it. */
export function mockMeetingOfferAnswer(key: string, answer: MeetingOfferAnswer): Recording | null {
  const at = pendingOffers.findIndex((o) => o.key === key)
  const offer = at === -1 ? null : pendingOffers[at]!
  if (!offer) throw new VaultError('not_found', 'That offer has already been answered.')
  let recording: Recording | null = null
  clearCountdown(key)
  if (answer === 'take' || answer === 'fresh' || answer === 'join') {
    if (!offersReady()) {
      throw new VaultError('unusable', 'Meeting notes are not set up yet.')
    }
    recording = mockMeetingStart({ eventId: offer.eventId, title: offer.title })
  } else if (answer === 'never') {
    if (offer.source === 'microphone') {
      settings = { ...settings, micOffer: false }
    } else if (offer.uid) {
      mockDismissMeetingOffer(offer.uid, offer.series ?? null, true)
    }
  }
  pendingOffers.splice(at, 1)
  // The shell settles the notification and the tray item along with it.
  for (const h of offerSettledHandlers) h(key)
  return recording
}

/** Fifteen seconds, then the recording a call that was joined arms. */
function armMockCountdown(offer: MeetingOfferPayload): void {
  clearCountdown(offer.key)
  let left = 15
  emitCountdown(offer.key, left)
  const timer = setInterval(() => {
    left -= 1
    if (left > 0) {
      emitCountdown(offer.key, left)
      return
    }
    clearInterval(timer)
    countdowns.delete(offer.key)
    emitCountdown(offer.key, null)
    const at = pendingOffers.findIndex((o) => o.key === offer.key)
    if (at === -1) return
    pendingOffers.splice(at, 1)
    mockMeetingStart({ eventId: offer.eventId, title: offer.title })
    for (const h of offerSettledHandlers) h(offer.key)
  }, 1000)
  countdowns.set(offer.key, timer)
}

export function mockTriggerStillOn(): void {
  if (!activeCapture) return
  for (const h of stillOnHandlers) h(activeCapture.recordingId)
}

/** So a screenshot can show the warning without waiting a real minute. */
export function mockTriggerSystemSilent(): void {
  if (!activeCapture) return
  activeCapture = { ...activeCapture, systemSilentMs: 70_000 }
  emitStatus()
}

export const MOCK_MEETING_COMMANDS: ReadonlySet<string> = new Set([
  'left_out_steps',
  'make_left_out_task',
  'meeting_settings',
  'save_meeting_settings',
  'preview_meeting_template',
  'test_transcriber',
  'list_recordings',
  'get_recording',
  'active_recording',
  'delete_recording',
  'retry_recording',
  'add_recording_note',
  'separate_recording',
  'ask_recording',
  'discard_recording',
  'get_transcript',
  'name_speaker',
  'rewrite_meeting_note',
  'list_voiceprints',
  'delete_voiceprint',
  'delete_all_voiceprints',
  'enrol_voice',
  'speech_models',
  'download_speech_model',
  'cancel_speech_model_download',
  'delete_speech_model',
  'benchmark_speech_model',
  'dismiss_meeting_offer',
  'meeting_brief',
  'prepare_meeting_brief',
  'meeting_start',
  'meeting_stop',
  'meeting_status',
  'meeting_offers',
  'meeting_offer_answer',
  'voice_enrol',
  'mock_trigger_meeting_offer',
  'mock_trigger_mic_offer',
  'mock_trigger_still_on',
  'mock_trigger_system_silent',
])

export const MOCK_MEETING_SHELL_COMMANDS: ReadonlySet<string> = new Set([
  'microphone_settings',
  'set_microphone_settings',
  'microphone_model',
])

/** Answers the commands above, as the service would. */
export async function mockMeetingCommands(
  cmd: string,
  args: Record<string, unknown>,
): Promise<unknown> {
  switch (cmd) {
    // ── Meeting notes -- docs/plans/meeting-notes.md ────────────────────
    //
    // These are all in `surface.json` now -- `api.ts`'s own "Meeting notes"
    // section calls every one of them through `call`, typed. This switch
    // still matches by the wire (snake_case) name regardless, the same as
    // every other command below: `call` resolves a typed method to its wire
    // name before `invoke` ever reaches this file, in mock mode as much as
    // in a real build.

    case 'meeting_settings':
      return mockMeetingSettings()

    case 'save_meeting_settings':
      return mockSaveMeetingSettings(args.settings as MeetingSettings)

    case 'preview_meeting_template':
      return await mockPreviewMeetingTemplate(str(args.body))

    case 'test_transcriber':
      await mockTestTranscriber()
      return undefined

    case 'list_recordings':
      return mockListRecordings((args.query as RecordingQuery | undefined) ?? {})

    case 'left_out_steps':
      return mockLeftOutSteps(str(args.noteId))

    case 'make_left_out_task':
      return mockMakeLeftOutTask(str(args.noteId), Number(args.id))

    case 'get_recording':
      return mockGetRecording(str(args.id))

    case 'active_recording':
      return mockActiveRecording()

    case 'delete_recording':
      mockDeleteRecording(str(args.id))
      return undefined

    case 'retry_recording':
      return mockRetryRecording(str(args.id))

    case 'add_recording_note':
      return mockAddRecordingNote(str(args.id), str(args.text))

    case 'separate_recording':
      return mockSeparateRecording(str(args.id), typeof args.title === 'string' ? args.title : null)

    case 'ask_recording':
      return await mockAskRecording(str(args.id), str(args.question))

    case 'discard_recording':
      mockDiscardRecording(str(args.id))
      return undefined

    case 'get_transcript':
      return mockGetTranscript(str(args.noteId))

    case 'name_speaker':
      return mockNameSpeaker({
        noteId: str(args.noteId),
        speakerKey: Number(args.speakerKey),
        name: str(args.name),
        email: (args.email as string | null | undefined) ?? null,
      })

    case 'rewrite_meeting_note':
      return await mockRewriteMeetingNote(str(args.noteId), str(args.templateId))

    case 'list_voiceprints':
      return mockListVoiceprints()

    case 'delete_voiceprint':
      mockDeleteVoiceprint(str(args.id))
      return undefined

    case 'delete_all_voiceprints':
      mockDeleteAllVoiceprints()
      return undefined

    case 'enrol_voice':
      return await mockEnrolVoice()

    case 'speech_models':
      return mockSpeechModels()

    case 'download_speech_model':
      mockDownloadSpeechModel(str(args.id))
      return undefined

    case 'cancel_speech_model_download':
      mockCancelSpeechModelDownload(str(args.id))
      return undefined

    case 'delete_speech_model':
      mockDeleteSpeechModel(str(args.id))
      return undefined

    case 'benchmark_speech_model':
      return await mockBenchmarkSpeechModel(str(args.id))

    case 'dismiss_meeting_offer':
      mockDismissMeetingOffer(
        str(args.uid),
        (args.series as string | null | undefined) ?? null,
        Boolean(args.never),
      )
      return undefined

    // The brief before a meeting -- `mock-meeting-brief.ts`.
    case 'meeting_brief':
      return mockMeetingBrief(str(args.calendarId), str(args.uid), tasks)

    case 'prepare_meeting_brief':
      return await mockPrepareMeetingBrief(str(args.eventId), events, tasks)

    // ── The shell's half: capture, called by name -- see `api.ts`'s
    //    "Meeting capture, in the Tauri shell" ───────────────────────────

    case 'meeting_start':
      return mockMeetingStart({
        eventId: (args.eventId as string | null | undefined) ?? null,
        title: (args.title as string | null | undefined) ?? null,
        templateId: (args.templateId as string | null | undefined) ?? null,
      })

    case 'meeting_stop':
      mockMeetingStop(Boolean(args.discard))
      return undefined

    case 'meeting_status':
      return mockMeetingStatus()

    case 'meeting_offers':
      return mockMeetingOffers()

    case 'meeting_offer_answer':
      return mockMeetingOfferAnswer(str(args.key), args.answer as MeetingOfferAnswer)

    case 'voice_enrol':
      return await mockEnrolVoice()

    case 'microphone_settings':
      return mockMicrophoneSettings()

    case 'set_microphone_settings':
      return mockSetMicrophoneSettings(args)

    case 'microphone_model':
      return mockMicrophoneModel(args)

    // ── Dev-only triggers, mock-only -- no real command of either name.
    //    See `mock-meetings.ts`'s own doc. ───────────────────────────────

    case 'mock_trigger_meeting_offer':
      mockTriggerMeetingOffer(Boolean(args.automatic))
      return undefined

    case 'mock_trigger_mic_offer':
      mockTriggerMicOffer(Boolean(args.withEvent))
      return undefined

    case 'mock_trigger_still_on':
      mockTriggerStillOn()
      return undefined

    case 'mock_trigger_system_silent':
      mockTriggerSystemSilent()
      return undefined
    default:
      throw new VaultError('unknown', `no mock for command ${cmd}`)
  }
}

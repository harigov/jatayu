import type {
  CalendarId,
  CaptureStatus,
  EventId,
  IllustrationMarkup,
  ImageShape,
  MeetingSettings,
  NoteId,
  OnScreen,
  Recording,
  RecordingId,
  RecordingQuery,
  TemplateId,
  VoiceprintId,
  VoiceprintInfo,
} from '../types'
import {
  WEB,
  call,
  invoke,
  mockDictation,
  mockListen,
  type MeetingOfferAnswer,
  type MeetingOfferPayload,
} from './transport'
import { cancelBrowserDictation, stopBrowserDictation } from '../voice/web-dictation'

export const meetingsApi = {
  // ── Meeting capture, in the Tauri shell ────────────────────────────
  //
  // Native, not a service command: the webview has no microphone
  // permission, and `capabilities/default.json` does not change that. These
  // three are called by name, the same way `hotkeyStatus` above is, rather
  // than through `call` -- see `docs/plans/meeting-notes.md`'s "Recording is
  // native, in the Tauri shell". In mock mode `mock.ts` answers all three,
  // so the pill still has something to poll in a browser.

  meetingStart: (opts: {
    eventId?: string | null
    title?: string | null
    templateId?: string | null
    /** The recording this one carries on, after leaving and rejoining. */
    continues?: RecordingId | null
  }) => invoke<Recording>('meeting_start', opts),
  meetingStop: (discard: boolean) => invoke<void>('meeting_stop', { discard }),
  meetingStatus: () => invoke<CaptureStatus | null>('meeting_status'),

  /**
   * Answer a pending offer, in the shell, which owns them -- it also raises
   * the notification and tray item for each, and settles all three together.
   * Resolves with the recording a `take` or `join` started, or null for
   * `notNow` and `never`.
   */
  meetingOfferAnswer: (key: string, answer: MeetingOfferAnswer) =>
    invoke<Recording | null>('meeting_offer_answer', { key, answer }),
  /** The offers pending in the shell, oldest first. */
  meetingOffers: () => invoke<MeetingOfferPayload[]>('meeting_offers', {}),

  /**
   * Record a 20-second sample and turn it into a voiceprint, natively.
   *
   * Rejects if the capture engineer's build of this command has not landed
   * yet -- `meetings.svelte.ts` turns that into "Voice enrolment isn't
   * available in this build" rather than a raw Tauri error, per
   * `docs/plans/meeting-notes.md`'s instruction to handle it gracefully.
   */
  voiceEnrol: (seconds = 20) => invoke<VoiceprintInfo>('voice_enrol', { seconds }),

  // Talking to the assistant, in the shell: `voiceStart` above begins a
  // session, and these three reach it. By name, like the capture commands --
  // they are the microphone's, not the vault's.
  voiceStop: () => invoke<void>('voice_stop'),
  voiceSetMuted: (muted: boolean) => invoke<void>('voice_set_muted', { muted }),
  /** What is on screen now, for the next thing the person says. */
  voiceSetScreen: (onScreen: OnScreen | null) => invoke<void>('voice_set_screen', { onScreen }),

  // Listening and dictating, in the shell: `listenStart` and `dictationStart`
  // above begin a session, and these reach it. By name, like the voice ones.
  // In the mock they go to the scripted sessions instead (`mockListen`), as
  // the mock `invoke` knows no such commands.
  listenPause: () => (mockListen ? mockListen.pause() : invoke<void>('listen_pause')),
  listenResume: () => (mockListen ? mockListen.resume() : invoke<void>('listen_resume')),
  /** Skip `by` sentences: -1 back one, 1 forward one. */
  listenSkip: (by: number) =>
    mockListen ? mockListen.skip(by) : invoke<void>('listen_skip', { by }),
  listenSpeed: (speed: number) =>
    mockListen ? mockListen.speed(speed) : invoke<void>('listen_speed', { speed }),
  listenStop: () => (mockListen ? mockListen.stop() : invoke<void>('listen_stop')),
  /** Stop listening and finish with the words heard. */
  dictationStop: () =>
    mockDictation
      ? mockDictation.stop()
      : WEB
        ? stopBrowserDictation()
        : invoke<void>('dictation_stop'),
  /** Stop listening and throw the words away. */
  dictationCancel: () =>
    mockDictation
      ? mockDictation.cancel()
      : WEB
        ? cancelBrowserDictation()
        : invoke<void>('dictation_cancel'),

  // ── Meeting notes -- the service commands ──────────────────────────
  //
  // Everything about meeting notes that is an ordinary vault write, unlike
  // the three above: settings, the recording history, transcripts, local
  // speech models and voiceprints. This used to be `meetings-api.ts`'s own
  // hand-rolled `callCommand` wrappers, kept apart from `surface.json`
  // while the pipeline was still landing; now that it has, these are
  // one-line forwards to `call` like everything else in this object.

  meetingSettings: () => call('meetingSettings', {}),
  saveMeetingSettings: (settings: MeetingSettings) => call('saveMeetingSettings', { settings }),
  /**
   * What to know before a calendar meeting, as already prepared -- or `null`
   * when nothing has been. Never makes one: the service does that a little
   * before the meeting starts, and `prepareMeetingBrief` does it on demand.
   * Named by the event's calendar and uid, the pair its offer carries, not
   * by the occurrence's id, which a resync can replace.
   */
  meetingBrief: (calendarId: CalendarId, uid: string) => call('meetingBrief', { calendarId, uid }),
  /** Prepare the brief for an event now, or again. Gathers, then asks the
   *  medium model to write it up; may take several seconds. */
  prepareMeetingBrief: (eventId: EventId) => call('prepareMeetingBrief', { eventId }),
  /** Renders with the real model -- may be slow, and may fail. */
  previewMeetingTemplate: (body: string) => call('previewMeetingTemplate', { body }),
  /** Probe the platform's speech model, as saved in Settings → Models. Rejects
   *  with the failure text. Still named for the pane it began in. */
  testTranscriber: () => call('testTranscriber', {}),

  listRecordings: (query: RecordingQuery = {}) => call('listRecordings', { query }),
  getRecording: (id: RecordingId) => call('getRecording', { id }),
  activeRecording: () => call('activeRecording', {}),
  deleteRecording: (id: RecordingId) => call('deleteRecording', { id }),
  retryRecording: (id: RecordingId) => call('retryRecording', { id }),
  discardRecording: (id: RecordingId) => call('discardRecording', { id }),

  getTranscript: (noteId: NoteId) => call('getTranscript', { noteId }),
  nameSpeaker: (opts: {
    noteId: NoteId
    speakerKey: number
    name: string
    email?: string | null
  }) => call('nameSpeaker', opts),
  /** Proposed markdown body. The caller shows a diff and applies it itself. */
  rewriteMeetingNote: (noteId: NoteId, templateId: TemplateId) =>
    call('rewriteMeetingNote', { noteId, templateId }),

  listVoiceprints: () => call('listVoiceprints', {}),
  deleteVoiceprint: (id: VoiceprintId) => call('deleteVoiceprint', { id }),
  deleteAllVoiceprints: () => call('deleteAllVoiceprints', {}),

  // The speech card's downloads, in Settings → Models: the recognisers and the
  // speech kit. Under the meetings scope they were born in.
  speechModels: () => call('speechModels', {}),
  downloadSpeechModel: (id: string) => call('downloadSpeechModel', { id }),
  cancelSpeechModelDownload: (id: string) => call('cancelSpeechModelDownload', { id }),
  deleteSpeechModel: (id: string) => call('deleteSpeechModel', { id }),
  benchmarkSpeechModel: (id: string) => call('benchmarkSpeechModel', { id }),

  // The voice card's downloads, and a sample of the saved voice.
  voiceModels: () => call('voiceModels', {}),
  downloadVoiceModel: (id: string) => call('downloadVoiceModel', { id }),
  cancelVoiceModelDownload: (id: string) => call('cancelVoiceModelDownload', { id }),
  deleteVoiceModel: (id: string) => call('deleteVoiceModel', { id }),
  /** A few seconds of the saved voice, as a base64 WAV. */
  voiceSample: () => call('voiceSample', {}),

  // The image card: downloads, and one picture from the saved model.
  imageModels: () => call('imageModels', {}),
  downloadImageModel: (id: string) => call('downloadImageModel', { id }),
  cancelImageModelDownload: (id: string) => call('cancelImageModelDownload', { id }),
  deleteImageModel: (id: string) => call('deleteImageModel', { id }),
  generateImage: (prompt: string, shape?: ImageShape) =>
    call('generateImage', { prompt, shape: shape ?? null }),
  // A drawing from an SVG or an HTML page; no model needed. See
  // `illustrate` in the service.
  renderIllustration: (
    markup: IllustrationMarkup,
    source: string,
    width?: number,
    height?: number,
  ) => call('renderIllustration', { markup, source, width: width ?? null, height: height ?? null }),

  dismissMeetingOffer: (calendarId: string, uid: string, series: string | null, never: boolean) =>
    call('dismissMeetingOffer', { calendarId, uid, series, never }),
}

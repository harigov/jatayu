import type { AgentEvent } from './assistant'
import type { MessageId, RoutineRunId, StoryId } from './ids'
import type { ThreadId } from './mail'

// ── Talking, dictation and speech ────────────────────────────────────────

/** What a talking session is doing -- `jatayu_service::voice::VoiceState`. */
export type VoiceState =
  | 'starting'
  | 'listening'
  | 'hearing'
  | 'understanding'
  | 'thinking'
  | 'speaking'
  | 'asking'
  | 'waitingForClick'
  /** A call or another app has the microphone; it carries on when it is back. */
  | 'interrupted'

/**
 * What a talking session tells the window -- `jatayu_service::voice::VoiceEvent`.
 * Arrives over the channel `voiceStart` opens. `ended` is always the last.
 */
export type VoiceEvent =
  | { type: 'state'; state: VoiceState }
  /** What the person said; the assistant's turn on it follows. */
  | { type: 'heard'; text: string }
  /** Something from the running turn, exactly as `sendMessage` streams it. */
  | { type: 'agent'; event: AgentEvent }
  /** The person talked over the reply: `messageId` now reads `text`, which is
   *  what they actually heard of it. */
  | { type: 'replyCut'; messageId: MessageId; text: string }
  /** Every sentence of reply `messageId` has played: it was heard whole. */
  | { type: 'replyHeard'; messageId: MessageId }
  /** Something went wrong, and the session carries on. */
  | { type: 'trouble'; message: string }
  /** A dictation began (`active`) or finished: what is said meanwhile is
   *  typed where the person was typing, not answered. Only a session from the
   *  talk key or the wake word ever has one. */
  | { type: 'dictation'; active: boolean }
  /** A stretch of a dictation has been typed. */
  | { type: 'typed'; text: string }
  /** The session is over; `error` says why when it did not end on request. */
  | { type: 'ended'; error: string | null }

/** What is read aloud -- `jatayu_service::listen::ListenSource`. */
export type ListenSource =
  | { type: 'mailThread'; threadId: ThreadId }
  /** One email, read as it was written (not a summary). */
  | { type: 'mailMessage'; messageId: string }
  /** An article: its prose read as written, its tables and code put into
   *  words by the model where one may be used. */
  | { type: 'story'; storyId: StoryId }
  /** A daily brief's spoken version, kept on its run. */
  | { type: 'brief'; runId: RoutineRunId }

/** What a listening session is doing --
 *  `jatayu_service::speech::listen::ListenState`. */
export type ListenState = 'preparing' | 'playing' | 'paused'

/**
 * What a listening session tells the window --
 * `jatayu_service::speech::listen::ListenEvent`. Arrives over the channel
 * `listenStart` opens. `ended` is always the last.
 */
export type ListenEvent =
  | { type: 'state'; state: ListenState }
  /** Sentence `index` (over the whole text) has begun playing. */
  | { type: 'saying'; index: number; part: number; text: string }
  /** Something went wrong, and the session carries on. */
  | { type: 'trouble'; message: string }
  /** The session is over; `error` says why when it did not end on request
   *  or at the end. */
  | { type: 'ended'; error: string | null }

/** What a dictation session is doing --
 *  `jatayu_service::speech::dictate::DictationState`. */
export type DictationState = 'listening' | 'hearing' | 'finishing'

/** Why a dictation session ended --
 *  `jatayu_service::speech::dictate::DictationEnd`. */
export type DictationEnd = 'stopped' | 'paused' | 'silence' | 'timeLimit' | 'cancelled' | 'failed'

/**
 * What a dictation session tells the window --
 * `jatayu_service::speech::dictate::DictationEvent`. Arrives over the
 * channel `dictationStart` opens. `ended` is always the last.
 */
export type DictationEvent =
  | { type: 'state'; state: DictationState }
  /** Everything heard so far. `pending` is the end of `text` that may still
   *  change: a guess at what is being said now. */
  | { type: 'heard'; text: string; pending?: string }
  | { type: 'trouble'; message: string }
  /** `text` is everything heard (empty when cancelled). */
  | { type: 'ended'; reason: DictationEnd; text: string; error: string | null }

/** The voices that run on this computer -- `jatayu_core::speech::LocalVoice`. */
export type LocalVoice =
  'phonon' | 'kokoro' | 'chatterboxTurbo' | 'zonos3Mini' | 'caramel2' | 'maya2'

/** Who turns the assistant's words into speech --
 *  `jatayu_core::speech::SynthesiserConfig`. */
export type SynthesiserConfig =
  | { type: 'local'; voice: LocalVoice; speaker: number }
  | { type: 'openAi'; model: string; voice: string }
  /** Gemini speech generation at the Google endpoint (the one Google key). */
  | { type: 'google'; model: string; voice: string }
  | { type: 'compatible'; baseUrl: string; model: string; voice: string }
  /** The system's own voice (macOS, iOS, Android); `voice` is its id, `null`
   *  its usual one. Only ever a device's own choice; never the vault's. */
  | { type: 'builtin'; voice: string | null }

/**
 * The assistant's voice: the sixth card in Settings → Models --
 * `jatayu_core::speech::VoiceConfig`. Its key is filed under where it
 * points, as every model's is.
 */
export interface VoiceConfig {
  synthesiser: SynthesiserConfig
  /** How fast it talks; 1 is the voice's own pace, from 0.5 to 2. */
  speed: number
}

/** A few seconds of the saved voice, to hear it before using it:
 *  `voice_sample`. */
export interface VoiceSample {
  /** A WAV file, base64. */
  wav: string
}

/** The recognisers that run on this computer -- `jatayu_core::speech::LocalModel`. */
export type LocalModel =
  | 'parakeetV3'
  | 'whisperTurbo'
  | 'qwen3Asr17b'
  | 'qwen3Asr06b'
  | 'cohereNano'
  | 'cohereLarge'
  | 'tinyAsr'

/** Who turns speech into text -- `jatayu_core::speech::TranscriberConfig`. */
export type TranscriberConfig =
  | { type: 'local'; model: LocalModel }
  | { type: 'openAi'; model: string }
  | { type: 'google'; model: string }
  | { type: 'compatible'; baseUrl: string; model: string }
  /** The system's own recogniser (macOS, iOS, Android). Only ever a device's
   *  own choice; never the vault's. */
  | { type: 'builtin' }

/**
 * The speech model: the fifth card in Settings → Models, a platform setting
 * rather than meeting notes' -- `jatayu_core::speech::SpeechConfig`. Its key
 * is filed under where it points, as every model's is, so OpenAI speech shares
 * an OpenAI language model's key.
 */
export interface SpeechConfig {
  transcriber: TranscriberConfig
  /** BCP-47-ish code told to the recogniser. `null`: it detects. */
  language?: string | null
}

/** What one device hears and speaks with, over the vault's choice --
 *  `jatayu_core::speech::DeviceSpeech`. Absent or `null` is the same as
 *  everywhere. */
export interface DeviceSpeech {
  speech?: SpeechConfig | null
  voice?: VoiceConfig | null
}

/** Whether a device's own recogniser or voice can be used right now. */
export interface SpeechAvailability {
  available: boolean
  /** Why not, when it is not: "needs macOS 26". */
  reason?: string | null
}

/** One of the device's own voices. */
export interface BuiltinVoice {
  id: string
  name: string
  language: string
  /** One of the better, natural-sounding ones. */
  natural: boolean
}

/** The app shell's view of this device's speech: `device_speech`. */
export interface DeviceSpeechView {
  choice: DeviceSpeech
  /** "Mac", "iPhone", "phone", "computer". */
  device: string
  /** This system has speech of its own at all (macOS, iOS, Android). */
  ownSpeech: boolean
  hearing: SpeechAvailability
  speaking: SpeechAvailability
  /** The device's own voices, its usual one first. */
  voices: BuiltinVoice[]
  /** The vault is on another computer that this device is connected to. */
  remote: boolean
}

// What the lesson on voice (lessons/voice.mjs) stages of its own, over Sam's
// Monday in capture/sam/: a message to Yuki that is said and not typed, and
// the call it moves, moved by voice from a desk full of ink.
// The cards are PanelCard's JSON as the shell lays them out
// (crates/jatayu-app/src/voicetyping/mod.rs `card`, talk/card.rs `build`).
// The demo has no desktop behind it, so the settings of the four keys, the
// name and the microphone are answered here, as a computer with Windows
// would (ui/src/lib/api/desktop.ts).

const TYPE_KEY = 'Ctrl+Alt+M'
const TALK_KEY = 'Ctrl+Alt+A'

// ── What is said ─────────────────────────────────────────────────────────

/** Out loud, as it comes: typed like this where words go in as they are spoken
 *  (voicetyping/live.rs), and tidied where they are not. */
export const RAMBLE = 'um hi Yuki so the the cover’s nearly done can we uh can we talk at four thirty no at five'
/** What clean-up makes of it (crates/jatayu-service/src/domains/writing.rs):
 *  no ums, no repeats, and the time that was settled on. */
export const CLEAN = 'Hi Yuki, the cover’s nearly done. Can we talk at 5?'

export const ASK = 'What’s left today?'
/** As far as it gets: Sam talks over the rest. */
export const DAY = 'You have a call with Yuki at 4, and a run at 6:30. Marcus needs an answer by'
export const MOVE = 'Move my four o’clock to five, and tell me who that affects.'
export const MOVED = 'Done. You’re on with Yuki from 5 to 5:30. Yuki is the only guest, and has been told.'
export const CANCEL = 'And cancel tonight’s run.'
export const CANCELLED = 'Done. Your evening is free.'
/** Asked in the middle of “Printing with fewer inks”, and answered from it. */
export const ASKS = 'Which ink should I start with?'
export const TOLD = 'The dark one. It has to carry the drawing on its own.'
/** The last message of the day, said and then written up. */
export const THANKS_SAID = 'thanks Yuki um send me the the new schedule when you’ve got it'
export const THANKS = 'Thanks, Yuki. Send me the new schedule when you’ve got it.'
export const LATE = 'I’ll be ten minutes late.'

// ── The cards ────────────────────────────────────────────────────────────

const doing = (mode, label, tool) => ({ type: 'activity', mode, ...(label ? { label } : {}), ...(tool ? { tool } : {}) })

/** Voice typing: 'listening', 'writing' or 'typed'. */
export function typingCard(phase, heard = '') {
  const said = heard ? [{ type: 'conversation', turns: [{ who: 'heard', text: heard, pending: phase === 'listening' }] }] : []
  const cancel = { id: 'cancel', label: 'Cancel', icon: 'x' }
  const base = { id: 'voice-typing', owner: 'voiceTyping', kind: 'voiceTyping', kicker: 'Voice typing', meter: false, busy: false }
  if (phase === 'listening')
    return { ...base, tone: 'listening', title: 'Listening', body: `Pause or press ${TYPE_KEY} to finish`, meter: true, blocks: [doing('listening'), ...said], actions: [{ id: 'stop', label: 'Stop', primary: true, icon: 'stop' }, cancel] }
  if (phase === 'writing') return { ...base, tone: 'working', title: 'Writing…', busy: true, blocks: [doing('thinking', 'Writing it up…'), ...said], actions: [cancel] }
  return { ...base, tone: 'success', title: 'Typed', blocks: [doing('done')], actions: [] }
}

const PHASES = {
  listening: ['Listening', 'listening', 'listening'],
  hearing: ['Listening…', 'listening', 'hearing'],
  thinking: ['Thinking…', 'working', 'thinking'],
  speaking: ['Speaking', 'neutral', 'speaking'],
  asking: ['Say yes or no', 'attention', 'waiting'],
  click: ['Needs your OK', 'attention', 'waiting'],
  ended: ['Conversation ended', 'success', 'done'],
  typing: ['Thinking…', 'working', 'working'],
}
const you = (text) => ({ who: 'you', text, pending: false })
const jatayu = (text, pending = false) => ({ who: 'assistant', name: 'Jatayu', text, pending })
export const turns = { you, jatayu }

/** A conversation with Jatayu. The real card keeps the last two exchanges
 *  (EXCHANGES, talk/card.rs), and a yes said to a question is no turn of its
 *  own (answer_confirmation, voice/session/asking.rs). o: { turns, tool: [name, label, icon], quote,
 *  outward: a guest is told, woken: begun by name } */
export function talkCard(phase, o = {}) {
  const [title, tone, mode] = PHASES[phase]
  const asks = phase === 'asking' || phase === 'click'
  const meter = phase === 'listening' || phase === 'hearing'
  return {
    id: 'talk', owner: 'talk', kind: 'assistant', kicker: 'Jatayu', title, tone, meter, busy: phase === 'thinking' || phase === 'typing',
    ...(phase === 'ended' ? {} : { body: asks
      ? o.outward ? 'This goes to someone besides you.' : 'Whatever can be restored goes to Recently deleted; the rest can’t be undone.'
      : o.woken ? 'Say “that’s all” when you’re done' : `Press ${TALK_KEY} to end` }),
    blocks: [
      doing(o.tool ? 'working' : mode, null, o.tool && { name: o.tool[0], label: o.tool[1], icon: o.tool[2] }),
      ...(o.turns?.length ? [{ type: 'conversation', turns: o.turns }] : []),
      ...(o.quote ? [{ type: 'quote', text: o.quote }] : []),
      ...(phase === 'ended' ? [] : [{ type: 'input', id: 'say', placeholder: 'Type to Jatayu…', submit: 'Send', multiline: false, busy: !meter }]),
    ],
    actions: asks
      ? [{ id: 'allow', label: 'Allow', primary: true, icon: 'check' }, { id: 'deny', label: 'Don’t allow', icon: 'x' }, { id: 'later', label: 'Later', icon: 'later' }]
      : phase === 'ended' ? [] : [{ id: 'end', label: 'End', icon: 'close' }, { id: 'mute', label: 'Mute', icon: 'micOff' }, { id: 'open', label: 'Open', icon: 'open' }],
  }
}

/** The approval cards' own words (jatayu-assistant/src/tools/calendar.rs,
 *  `update_event_card` and `describe_delete_event`). */
export const MOVE_ASKS = '“Call with Yuki” on 2026-12-07: change its time. Its guests are told: yuki.tanaka@example.com'
export const CANCEL_ASKS = '“Run, 5 km” on 2026-12-07'

// ── The other app ────────────────────────────────────────────────────────

const bubble = ([who, text]) => `<div class="m${who === 'me' ? ' me' : ''}">${text}</div>`
/** The chat with Yuki: [who, text]. The box keeps what is put in it. */
export const chat = (messages, box = '') => `<style>.chat { font-size: 15px } .chat .m { max-width: 86% } .chat .box { min-height: 46px; font-size: 15px; position: relative } .chat .box.caret:empty::after { position: absolute; left: 12px; top: 12px }</style>${messages.map(bubble).join('')}<div class="box caret">${box}</div>`

export const ON_FOUR = ['yuki', 'Still good for our call at 4?']
export const FIVE = ['yuki', '5 works for me.']

// ── The app's half ───────────────────────────────────────────────────────

const KEY = (shortcut) => `{ on: true, registered: true, shortcut: '${shortcut}', desktopManaged: false, asksDesktop: false, problem: null }`

export const OPEN = {
  // What the demo's voice mode is asked and says, made to be about the story
  // that is being read aloud.
  rewrites: [["What's on my calendar today?", ASKS, /mock-voice/], ['You have standup at ten, and lunch with Petra at half past twelve.', TOLD, /mock-voice/]],
  append: {
    // “Printing with fewer inks” is a long read, as it is in the lesson on the
    // Feed: its own paragraphs again, below what the window shows.
    'mock-feed.ts': `
;(() => {
  const inks = bodies.get('st-inks')
  bodies.set('st-inks', inks + inks.replace(/<figure>.*?<\\/figure>/, '').repeat(7))
})()
`,
    // The demo's voice mode hears its question a second after it starts. Here
    // it goes on listening until the lesson says: __jlVoice.hear(). “That’s
    // all” ends it (close_by_voice, voice/session/hearing.rs): __jlVoice.bye().
    'mock-voice.ts': `
;(() => {
  const was = mockVoiceStart
  mockVoiceStart = (id, screen, on) => {
    let open = false
    const held = []
    __jlVoice.hear = () => { open = true; held.splice(0).forEach(on) }
    __jlVoice.bye = () => mockVoiceStop(null)
    const early = (e) => e.type === 'ended' || (e.type === 'state' && !held.length && (e.state === 'starting' || e.state === 'listening'))
    return was(id, screen, (e) => (open || early(e) ? on(e) : held.push(e)))
  }
})()
`,
  },
  init: `window.__jlVoice = {
    hotkey: ${KEY('Ctrl+Shift+Space')},
    writing: { enabled: true, shortcut: 'Ctrl+Alt+Space', key: ${KEY('Ctrl+Alt+Space')}, platform: 'windows' },
    typing: { enabled: true, shortcut: '${TYPE_KEY}', mode: 'toggle', clean: true, finishAfterPause: 2, live: true, key: ${KEY(TYPE_KEY)}, platform: 'windows' },
    talk: { enabled: false, shortcut: '${TALK_KEY}', mode: 'toggle', keepReady: true, continueMinutes: 10, key: ${KEY(TALK_KEY)} },
    wake: { enabled: false, name: 'Jatayu', pauseInCalls: true, listening: false, waiting: null, problem: null },
    mic: { onlyMyVoice: false, strictness: 'balanced', isolateVoice: false, strongNoiseFilter: false, voiceRecorded: false, voiceSample: false, problem: null },
    /** Every setter: what is null stays as it is. */
    set(which, change) {
      for (const [k, v] of Object.entries(change)) if (v !== null && v !== undefined) this[which][k] = v
      return { ...this[which] }
    },
  }`,
  answers: {
    // The demo is a Mac to its Models page, which has a part for one. This
    // computer has no speech of its own (worthShowing, device-speech.ts).
    device_speech: 'async (a, was) => ({ ...(await was()), device: "computer", ownSpeech: false, voices: [] })',
    hotkey_status: 'async () => ({ ...__jlVoice.hotkey })',
    writing_settings: 'async () => ({ ...__jlVoice.writing })',
    voice_typing_settings: 'async () => ({ ...__jlVoice.typing })',
    set_voice_typing_settings: 'async (a) => __jlVoice.set("typing", a)',
    talk_settings: 'async () => ({ ...__jlVoice.talk })',
    set_talk_settings: 'async (a) => __jlVoice.set("talk", a)',
    wake_settings: 'async () => ({ ...__jlVoice.wake })',
    set_wake_settings: 'async (a) => __jlVoice.set("wake", { ...a, listening: a.enabled })',
    microphone_settings: 'async () => ({ ...__jlVoice.mic })',
    set_microphone_settings: 'async (a) => __jlVoice.set("mic", a)',
    // Twenty seconds go by between two pictures: the lesson lets it finish.
    voice_enrol: 'async () => { await new Promise((r) => (__jlVoice.recorded = r)); __jlVoice.set("mic", { voiceRecorded: true, voiceSample: true }); return {} }',
  },
}

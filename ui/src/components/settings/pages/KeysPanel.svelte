<script lang="ts">
  // Settings → Keyboard & voice: the keys that work from any application, and
  // what the microphone behind three of them listens for.
  //
  // All of it is this computer's, kept by the shell, and saves as it is
  // changed. Where there is no shell to ask a setting answers nothing, and its
  // section, or the whole tab, is left out. A phone has none of these; what it
  // has is its own keyboard.

  import { api, mobileShell } from '../../../lib/api'
  import { agent } from '../../../lib/assistant/agent.svelte'
  import { errorMessage } from '../../../lib/errors'
  import { panels } from '../../../lib/ui/panels.svelte'
  import { settingsParts } from '../../../lib/settings/settings-map'
  import { settingsPartShown } from '../../../lib/settings/settings-shown'
  import { takesPart } from '../../../lib/settings/settings-part.svelte'
  import { shownTab } from '../../../lib/ui/subtabs'
  import type {
    KeyStatus,
    TalkSettings,
    VoiceTypingKeyMode,
    VoiceTypingSettings,
    WakeSettings,
    WritingSettings,
  } from '../../../lib/types'
  import KeyboardCard from '../parts/KeyboardCard.svelte'
  import KeysMicrophone from '../parts/KeysMicrophone.svelte'
  import KeysShortcutRow from '../parts/KeysShortcutRow.svelte'
  import SubTabs from '../../ui/SubTabs.svelte'
  import ActionRow from '../ActionRow.svelte'
  import AssistantOff from '../AssistantOff.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import LinkRow from '../LinkRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'

  void agent.loadSettings()

  // ── The palette's key ──────────────────────────────────────────────────

  /**
   * `null` until it has been asked for, and after a failure: a build with no
   * shell to ask has no switch to draw. `registered` false with nothing else
   * to say means the desktop refused it, which is the ordinary answer on a
   * Wayland session with no portal.
   */
  let hotkey = $state<KeyStatus | null>(null)
  let hotkeyKey = $state('')
  let hotkeyNotice = $state<string | null>(null)
  /** Has claiming it ever worked? A refusal leaves the switch stuck off. */
  let hotkeyAvailable = $state(true)

  async function setHotkey(on: boolean) {
    hotkeyNotice = null
    try {
      hotkey = await api.setHotkey(on)
      hotkeyKey = paletteBoxed(hotkey)
      if (on && !hotkey.registered) {
        hotkeyAvailable = false
        hotkeyNotice =
          'This desktop did not grant that key. On Wayland it needs a portal the ' +
          'compositor may not provide; the tray is the way in instead.'
      }
    } catch (e) {
      hotkeyNotice = errorMessage(e)
    }
  }

  /** What its box starts with: a Mac's signs are not words that can be typed. */
  function paletteBoxed(key: KeyStatus): string {
    return platform === 'macos' ? '' : key.shortcut
  }

  /** Another key for the palette, where Jatayu claims it itself. */
  async function usePaletteKey() {
    hotkeyNotice = null
    try {
      hotkey = await api.chooseShortcut('palette', hotkeyKey)
      hotkeyKey = paletteBoxed(hotkey)
    } catch (e) {
      hotkeyNotice = errorMessage(e)
    }
  }

  // ── Writing help ───────────────────────────────────────────────────────

  /** The OS-wide key over text selected in any application. */
  let writing = $state<WritingSettings | null>(null)
  let writingNotice = $state<string | null>(null)
  let writingKey = $state('')
  let writingBusy = $state(false)

  async function saveWriting(enabled: boolean, shortcut: string | null = null) {
    writingNotice = null
    writingBusy = true
    try {
      writing = await api.setWritingSettings(enabled, shortcut)
      writingKey = boxed(writing.key, writing.shortcut)
      if (writing.enabled && !writing.key.registered && writing.key.problem) {
        writingNotice = writing.key.problem
      }
    } catch (e) {
      writingNotice = errorMessage(e)
    } finally {
      writingBusy = false
    }
  }

  /** What the (i) adds, by desktop. */
  function writingInfo(w: WritingSettings): string {
    const what = 'Improves, corrects or shortens the selection. Every use is kept in this vault.'
    switch (w.platform) {
      case 'wayland':
        return `${what} The desktop asks once for the key and once to allow pasting. Switched off, the key stays reserved and does nothing.`
      case 'macos':
        return `${what} macOS asks once for Accessibility access, which is how text is copied and pasted.`
      default:
        return what
    }
  }

  // ── Choosing a key ─────────────────────────────────────────────────────

  /** What may be typed as a shortcut. `talking`: a key that can be held, so Fn too on a Mac. */
  function shortcutHint(example: string, talking: boolean): string {
    return talking && platform === 'macos'
      ? `Like ${example}, or one key on its own: Fn, or F9.`
      : `Like ${example}, or an F-key on its own.`
  }

  /** What the box starts with: the key in force, where the desktop says which that is. */
  function boxed(key: KeyStatus, chosen: string): string {
    return key.desktopManaged && key.registered ? key.shortcut : chosen
  }

  /** Why a key the desktop keeps is not working, while it is wanted. */
  function keptProblem(key: KeyStatus): string | null {
    return key.desktopManaged && key.on && !key.registered ? (key.problem ?? null) : null
  }

  /** What the (i) adds about a key to hold, by desktop. */
  function talkingKeyInfo(): string | null {
    switch (platform) {
      case 'wayland':
        return 'An F-key works on its own, which is easier to hold. Fn cannot be a shortcut here, but a remapper such as keyd can make it send F16 on keyboards that report it. GNOME calls that key Launch7.'
      case 'macos':
        return 'To use Fn, first set “Press 🌐 key to” to Do Nothing in System Settings, under Keyboard. macOS asks for Accessibility access to hear it.'
      default:
        return null
    }
  }

  // ── Voice typing ───────────────────────────────────────────────────────

  /** The OS-wide key that types what is said into any text field. */
  let voiceTyping = $state<VoiceTypingSettings | null>(null)
  /** The desktop, as the shell names it. */
  const platform = $derived(voiceTyping?.platform ?? writing?.platform)
  let voiceTypingNotice = $state<string | null>(null)
  let voiceTypingKey = $state('')
  let voiceTypingBusy = $state(false)

  const VOICE_TYPING_MODES: { value: VoiceTypingKeyMode; label: string }[] = [
    { value: 'toggle', label: 'Press on, press off' },
    { value: 'hold', label: 'Hold to talk' },
  ]

  /** Seconds of quiet after speaking that finish a dictation; 0 waits for the key. */
  const VOICE_TYPING_PAUSES = [0, 1.5, 2, 3, 5]

  /** The choices, with one saved outside them (by hand, or by an older list) kept on it. */
  const voiceTypingPauses = $derived(
    (voiceTyping && !VOICE_TYPING_PAUSES.includes(voiceTyping.finishAfterPause)
      ? [...VOICE_TYPING_PAUSES, voiceTyping.finishAfterPause].sort((a, b) => a - b)
      : VOICE_TYPING_PAUSES
    ).map((seconds) => ({ value: seconds, label: seconds === 0 ? 'Never' : `${seconds} s` })),
  )

  /** Where words go in as they are said, by desktop. */
  const LIVE_HINTS: Record<VoiceTypingSettings['platform'], string> = {
    wayland: 'On GNOME, the words show where you are typing as you say them.',
    x11: 'Hands-free, the words are typed as you say them.',
    windows: 'Hands-free, the words are typed as you say them.',
    macos: 'Hands-free, the words are typed as you say them.',
  }

  // A menu keeps showing what was picked, so after a refused change these are
  // drawn again from what is stored.
  let refusals = $state(0)

  async function saveVoiceTyping(
    enabled: boolean,
    shortcut: string | null = null,
    mode: VoiceTypingKeyMode | null = null,
    clean: boolean | null = null,
    finishAfterPause: number | null = null,
    live: boolean | null = null,
  ) {
    voiceTypingNotice = null
    voiceTypingBusy = true
    try {
      voiceTyping = await api.setVoiceTypingSettings(
        enabled,
        shortcut,
        mode,
        clean,
        finishAfterPause,
        live,
      )
      voiceTypingKey = boxed(voiceTyping.key, voiceTyping.shortcut)
      if (voiceTyping.enabled && !voiceTyping.key.registered && voiceTyping.key.problem) {
        voiceTypingNotice = voiceTyping.key.problem
      }
    } catch (e) {
      voiceTypingNotice = errorMessage(e)
      refusals += 1
    } finally {
      voiceTypingBusy = false
    }
  }

  /** What the (i) adds, by desktop. */
  function voiceTypingInfo(d: VoiceTypingSettings): string {
    const what = 'What is heard is typed where the cursor is. Every use is kept in this vault.'
    switch (d.platform) {
      case 'wayland':
        return `${what} The desktop asks once for the key and once to allow pasting.`
      case 'macos':
        return `${what} macOS asks once for Accessibility access, which is how text is pasted.`
      default:
        return what
    }
  }

  // ── The voice assistant ────────────────────────────────────────────────

  /** The OS-wide key that opens a spoken conversation from anywhere. */
  let talk = $state<TalkSettings | null>(null)
  let talkNotice = $state<string | null>(null)
  let talkKey = $state('')
  let talkBusy = $state(false)
  let talkTrying = $state(false)

  const TALK_MODES: { value: VoiceTypingKeyMode; label: string }[] = [
    { value: 'toggle', label: 'Press on, press off' },
    { value: 'hold', label: 'Hold to talk' },
  ]

  /** How long after a conversation ends a press still carries it on, in minutes. */
  const TALK_CONTINUE = [0, 5, 10, 30]

  /** The choices, and the one in force if it is none of them -- set by hand in the file. */
  const talkContinue = $derived(
    (talk && !TALK_CONTINUE.includes(talk.continueMinutes)
      ? [...TALK_CONTINUE, talk.continueMinutes].sort((a, b) => a - b)
      : TALK_CONTINUE
    ).map((minutes) => ({ value: minutes, label: minutes === 0 ? 'Never' : `${minutes} min` })),
  )

  /** `null` leaves a field as it is, as the command does. */
  async function saveTalk(
    enabled: boolean,
    shortcut: string | null = null,
    mode: VoiceTypingKeyMode | null = null,
    keepReady: boolean | null = null,
    continueMinutes: number | null = null,
  ) {
    talkNotice = null
    talkBusy = true
    try {
      talk = await api.setTalkSettings(enabled, shortcut, mode, keepReady, continueMinutes)
      talkKey = boxed(talk.key, talk.shortcut)
    } catch (e) {
      talkNotice = errorMessage(e)
      refusals += 1
    } finally {
      talkBusy = false
    }
  }

  /** "Try it": the same thing the key does, from here -- start, or end the one under way. */
  async function tryTalk() {
    talkNotice = null
    talkTrying = true
    try {
      await api.talkToggle()
    } catch (e) {
      talkNotice = errorMessage(e)
    } finally {
      talkTrying = false
    }
  }

  /** Why the key is not working, while it is wanted. */
  const talkKeyProblem = $derived(
    talk?.enabled && !talk.key.registered
      ? talk.key.problem || 'The desktop has not taken the key yet.'
      : null,
  )

  // ── The wake word ──────────────────────────────────────────────────────

  /**
   * Calling the assistant by name, with the microphone listened to whenever
   * nothing else needs it.
   */
  let wake = $state<WakeSettings | null>(null)
  let wakeNotice = $state<string | null>(null)
  let wakeBusy = $state(false)

  async function saveWake(enabled: boolean, pauseInCalls: boolean | null = null) {
    wakeNotice = null
    wakeBusy = true
    try {
      wake = await api.setWakeSettings(enabled, pauseInCalls)
    } catch (e) {
      wakeNotice = errorMessage(e)
    } finally {
      wakeBusy = false
    }
  }

  /** Why it is not listening, or that it is, and where what it hears goes. */
  function wakeHint(w: WakeSettings): string {
    if (w.enabled && w.problem) return w.problem
    if (w.enabled && !w.listening && w.waiting) return w.waiting
    const kept = 'Heard on this computer. Nothing said without the name is kept or sent.'
    return w.enabled && w.listening ? `Listening now. ${kept}` : kept
  }

  // ── Loading, and the tabs ──────────────────────────────────────────────

  /** The four keys: at first, and again when the desktop's dialog may have changed any of them. */
  async function loadKeys() {
    await Promise.all([
      api
        .hotkeyStatus()
        .then((s) => {
          hotkey = s
          hotkeyKey = paletteBoxed(s)
          hotkeyNotice = keptProblem(s)
          if (s.registered) hotkeyAvailable = true
        })
        .catch(() => (hotkey = null)),
      api
        .writingSettings()
        .then((s) => {
          writing = s
          writingKey = boxed(s.key, s.shortcut)
          writingNotice = keptProblem(s.key)
        })
        .catch(() => (writing = null)),
      api
        .voiceTypingSettings()
        .then((s) => {
          voiceTyping = s
          voiceTypingKey = boxed(s.key, s.shortcut)
          voiceTypingNotice = keptProblem(s.key)
        })
        .catch(() => (voiceTyping = null)),
      api
        .talkSettings()
        .then((s) => {
          talk = s
          talkKey = boxed(s.key, s.shortcut)
        })
        .catch(() => (talk = null)),
    ])
  }

  // A phone has none of these commands, so it is not asked.
  if (!mobileShell) {
    void loadKeys()
    void api
      .wakeSettings()
      .then((s) => (wake = s))
      .catch(() => (wake = null))
  }

  let micThere = $state(false)

  /** All but the first need the assistant's models, and a shell that answers. */
  const tabs = $derived(
    settingsParts('keys').filter(
      (p) =>
        p.id === 'shortcuts' ||
        (settingsPartShown('keys', p.id) &&
          ((p.id === 'typing' && voiceTyping) ||
            (p.id === 'talk' && (talk || wake)) ||
            (p.id === 'microphone' && micThere))),
    ),
  )
  let picked = $state('shortcuts')
  takesPart(
    settingsParts('keys').map((p) => p.id),
    (id) => (picked = id),
  )
  const sub = $derived(shownTab(tabs, picked))
</script>

{#snippet problem(text: string | null)}
  {#if text}<p class="set-pad set-problem" role="alert">{text}</p>{/if}
{/snippet}

{#snippet speechModel()}
  <LinkRow
    label="Speech model"
    hint="Which model turns what you say into words."
    tab="models"
    part="speech"
  />
{/snippet}

{#if mobileShell}
  <KeyboardCard />
{:else}
  {#if tabs.length > 1}
    <SubTabs
      {tabs}
      bind:value={() => sub, (v: string) => (picked = v)}
      label="Keyboard and voice sections"
    />
  {/if}

  {#if sub === 'shortcuts'}
    <SettingsSection title="Shortcuts">
      {#if hotkey}
        <SwitchRow
          label="Open Jatayu from anywhere"
          hint={`${hotkey.shortcut} raises the window with the command palette open.`}
          checked={hotkey.registered}
          disabled={!hotkey.registered && !hotkeyAvailable}
          onchange={setHotkey}
        />
        {@render problem(hotkeyNotice)}
        {#if hotkey.on && (hotkey.asksDesktop || !hotkey.desktopManaged)}
          <KeysShortcutRow
            name="Command palette shortcut"
            binding="palette"
            keyStatus={hotkey}
            current={hotkey.shortcut}
            bind:draft={hotkeyKey}
            placeholder="Ctrl+Shift+Space"
            hint={shortcutHint('Ctrl+Shift+Space', false)}
            busy={false}
            onuse={usePaletteKey}
            onchosen={loadKeys}
          />
        {/if}
      {/if}
      <ActionRow
        label="Keys inside Jatayu"
        hint="G then J for the journal, C to start the next thing, / to search."
        button="Show every shortcut"
        onclick={() => {
          panels.closeSettings()
          panels.shortcuts = true
        }}
      />
    </SettingsSection>

    {#if agent.supported && writing}
      <SettingsSection title="Writing help">
        <SwitchRow
          label="Rewrite selected text anywhere"
          hint={`Select text, press ${writing.key.shortcut || writing.shortcut}. The medium model rewrites it.`}
          info={writingInfo(writing)}
          checked={writing.enabled}
          disabled={writingBusy}
          onchange={(on: boolean) => saveWriting(on)}
        />
        {#if writing.enabled}
          <KeysShortcutRow
            name="Writing help shortcut"
            binding="writing"
            keyStatus={writing.key}
            current={writing.shortcut}
            bind:draft={writingKey}
            placeholder="Ctrl+Alt+Space"
            hint={shortcutHint('Ctrl+Alt+Space', false)}
            busy={writingBusy}
            onuse={() => saveWriting(true, writingKey)}
            onchosen={loadKeys}
          />
        {/if}
        {@render problem(writingNotice)}
      </SettingsSection>
    {/if}
  {:else if sub === 'typing' && voiceTyping}
    <SettingsSection title="Voice typing">
      <SwitchRow
        label="Type what you say anywhere"
        hint={`${voiceTyping.mode === 'hold' ? 'Hold' : 'Press'} ${voiceTyping.key.shortcut || voiceTyping.shortcut} and speak. Your speech model hears it.`}
        info={voiceTypingInfo(voiceTyping)}
        checked={voiceTyping.enabled}
        disabled={voiceTypingBusy}
        onchange={(on: boolean) => saveVoiceTyping(on)}
      />
      {@render problem(voiceTypingNotice)}
      {#if voiceTyping.enabled}
        {#key refusals}
          <ChoiceRow
            label="How the voice typing key works"
            hint="Held, it types when you let go. A quick tap is hands-free."
            value={voiceTyping.mode}
            options={VOICE_TYPING_MODES}
            disabled={voiceTypingBusy}
            child
            onchange={(mode: VoiceTypingKeyMode) => saveVoiceTyping(true, null, mode)}
          />
        {/key}
        <KeysShortcutRow
          name="Voice typing shortcut"
          binding="voiceTyping"
          keyStatus={voiceTyping.key}
          current={voiceTyping.shortcut}
          bind:draft={voiceTypingKey}
          placeholder="Ctrl+Alt+M"
          hint={shortcutHint('Ctrl+Alt+M', true)}
          info={talkingKeyInfo()}
          busy={voiceTypingBusy}
          onuse={() => saveVoiceTyping(true, voiceTypingKey)}
          onchosen={loadKeys}
        />
        {#key refusals}
          <ChoiceRow
            label="Type it when you stop talking"
            hint="After this much quiet. Never waits for the key."
            value={voiceTyping.finishAfterPause}
            options={voiceTypingPauses}
            disabled={voiceTypingBusy}
            child
            onchange={(seconds: number) => saveVoiceTyping(true, null, null, null, seconds)}
          />
        {/key}
        <SwitchRow
          label="Type while you speak"
          hint={LIVE_HINTS[voiceTyping.platform]}
          info={voiceTyping.platform === 'wayland'
            ? 'Needs the GNOME extension from Settings → Screen time, and you must log out and back in once after installing or updating it. In other apps and desktops, the words show in the corner of the screen until you finish.'
            : 'While you hold the key to talk, the words show in the corner of the screen and are typed when you let go. Words typed as you speak are not written up.'}
          checked={voiceTyping.live}
          disabled={voiceTypingBusy}
          child
          onchange={(on: boolean) => saveVoiceTyping(true, null, null, null, null, on)}
        />
        <SwitchRow
          label="Write it up with the medium model"
          hint="Cleans up and punctuates. Off, it types exactly what was heard."
          info="Takes out the ums and false starts, applies your own corrections and punctuates."
          checked={voiceTyping.clean}
          disabled={voiceTypingBusy}
          child
          onchange={(on: boolean) => saveVoiceTyping(true, null, null, on)}
        />
      {/if}
      {@render speechModel()}
    </SettingsSection>
  {:else if sub === 'talk'}
    <AssistantOff />
    {#if talk}
      <SettingsSection title="Voice assistant">
        <SwitchRow
          label="Talk to the assistant from anywhere"
          hint={`${talk.mode === 'hold' ? 'Hold' : 'Press'} ${talk.key.shortcut || talk.shortcut}. Your speech and assistant models hear and answer.`}
          info="The answer is spoken and shown in the corner of the screen, and the conversation carries on in a chat of its own."
          checked={talk.enabled}
          disabled={talkBusy}
          onchange={(on: boolean) => saveTalk(on)}
        />
        {@render problem(talkKeyProblem)}
        {@render problem(talkNotice)}
        {#if talk.enabled}
          {#key refusals}
            <ChoiceRow
              label="How the voice assistant key works"
              hint="Held, it mutes when you let go. A quick tap is hands-free."
              value={talk.mode}
              options={TALK_MODES}
              disabled={talkBusy}
              child
              onchange={(mode: VoiceTypingKeyMode) => saveTalk(true, null, mode)}
            />
          {/key}
          <KeysShortcutRow
            name="Voice assistant shortcut"
            binding="talk"
            keyStatus={talk.key}
            current={talk.shortcut}
            bind:draft={talkKey}
            placeholder="Ctrl+Alt+A"
            hint={shortcutHint('Ctrl+Alt+A', true)}
            info={talkingKeyInfo()}
            busy={talkBusy}
            onuse={() => saveTalk(true, talkKey)}
            onchosen={loadKeys}
          />
          <SwitchRow
            label="Keep ready"
            hint="Answers at once. The speech models stay in memory while unlocked."
            checked={talk.keepReady}
            disabled={talkBusy}
            child
            onchange={(on: boolean) => saveTalk(true, null, null, on)}
          />
          <ChoiceRow
            label="Carry on the last conversation"
            hint="If it ended within this long."
            value={talk.continueMinutes}
            options={talkContinue}
            disabled={talkBusy}
            child
            onchange={(minutes: number) => saveTalk(true, null, null, null, minutes)}
          />
          <ActionRow
            label="Start a conversation now"
            hint="As the key would. Press it again to end the conversation."
            button="Try it"
            disabled={talkTrying}
            child
            onclick={tryTalk}
          />
        {/if}
        {@render speechModel()}
      </SettingsSection>
    {/if}

    {#if wake}
      <SettingsSection title="Wake word">
        <SwitchRow
          label={`Answer when called by name: “${wake.name}”`}
          hint={wakeHint(wake)}
          info={`Say “${wake.name}” and then what you want, like “${wake.name}, type I won’t be available tomorrow”. It answers as the talk key would, and listens whenever nothing else is using the microphone.`}
          checked={wake.enabled}
          disabled={wakeBusy}
          onchange={(on: boolean) => saveWake(on)}
        />
        {@render problem(wakeNotice)}
        {#if wake.enabled}
          <SwitchRow
            label="Stop listening during calls"
            hint="While another app has the microphone, what is said is for the call."
            checked={wake.pauseInCalls}
            disabled={wakeBusy}
            child
            onchange={(on: boolean) => saveWake(true, on)}
          />
        {/if}
      </SettingsSection>
    {/if}
  {/if}

  {#if agent.supported}
    <KeysMicrophone shown={sub === 'microphone'} bind:there={micThere} />
  {/if}
{/if}

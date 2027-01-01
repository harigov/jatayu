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
  import { app } from '../../../lib/state.svelte'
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
          'Your computer didn’t allow that shortcut. Open Jatayu from its tray icon instead.'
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
    const what =
      'Improve, correct or shorten selected text, or have Jatayu carry out an instruction you wrote. Each use is saved in your vault.'
    switch (w.platform) {
      case 'wayland':
        return `${what} Your computer asks once for the shortcut and once to allow pasting.`
      case 'macos':
        return `${what} macOS asks once for Accessibility access so Jatayu can copy and paste.`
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
        return 'A single F-key is easy to hold. Fn can’t be used here, but a tool such as keyd can turn it into F16, which GNOME calls Launch7.'
      case 'macos':
        return 'To use Fn, first set “Press 🌐 key to” to Do Nothing in System Settings, under Keyboard. macOS also asks for Accessibility access.'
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
    wayland: 'On GNOME, words appear where you’re typing as you say them.',
    x11: 'Hands-free, words are typed as you say them.',
    windows: 'Hands-free, words are typed as you say them.',
    macos: 'Words are typed as you say them.',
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
    const what = 'Your words are typed where the cursor is. Each use is saved in your vault.'
    switch (d.platform) {
      case 'wayland':
        return `${what} Your computer asks once for the shortcut and once to allow pasting.`
      case 'macos':
        return `${what} macOS asks once for Accessibility access so Jatayu can paste.`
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
      ? talk.key.problem || 'Your computer hasn’t accepted the shortcut yet.'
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
    const kept = 'Listens on this computer. Nothing said without the name is saved or sent.'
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
    hint="The model that turns your speech into text."
    tab="models"
    part="speech"
  />
{/snippet}

{#snippet talkRest(t: TalkSettings, child: boolean)}
  <!-- What is kept ready is the models, which are on the computer with the
       vault and not this one's to keep. -->
  {#if !app.remote}
    <SwitchRow
      label="Keep ready"
      hint="Answers faster. Uses more memory while your vault is unlocked."
      checked={t.keepReady}
      disabled={talkBusy}
      {child}
      onchange={(on: boolean) => saveTalk(true, null, null, on)}
    />
  {/if}
  <ChoiceRow
    label="Carry on the last chat"
    hint="If it ended less than this long ago."
    value={t.continueMinutes}
    options={talkContinue}
    disabled={talkBusy}
    {child}
    onchange={(minutes: number) => saveTalk(true, null, null, null, minutes)}
  />
  <ActionRow
    label="Start talking now"
    hint={t.key.unavailable ? 'Press again to end.' : 'Same as the shortcut. Press again to end.'}
    button="Try it"
    disabled={talkTrying}
    {child}
    onclick={tryTalk}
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
      {#if hotkey?.unavailable}
        <p class="set-pad">
          This desktop doesn’t let apps take a key. In your system’s keyboard settings, add a
          shortcut that runs <code>{hotkey.command ?? 'jatayu-app'}</code> to open Jatayu.
        </p>
      {:else if hotkey}
        <SwitchRow
          label="Open Jatayu from anywhere"
          hint={`${hotkey.shortcut} brings up Jatayu, ready to search.`}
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
        hint="G then J opens the journal, C creates something new, / searches."
        button="Show every shortcut"
        onclick={() => {
          panels.closeSettings()
          panels.shortcuts = true
        }}
      />
    </SettingsSection>

    {#if agent.supported && writing?.key.unavailable}
      <SettingsSection title="Writing help">
        <p class="set-pad">
          Writing help needs a system-wide key, which this desktop doesn’t give.
        </p>
      </SettingsSection>
    {:else if agent.supported && writing}
      <SettingsSection title="Writing help">
        <SwitchRow
          label="Rewrite selected text anywhere"
          hint={`Select text, press ${writing.key.shortcut || writing.shortcut}. Jatayu rewrites it.`}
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
  {:else if sub === 'typing' && voiceTyping?.key.unavailable}
    <SettingsSection title="Voice typing">
      <p class="set-pad">Voice typing needs a system-wide key, which this desktop doesn’t give.</p>
      {@render speechModel()}
    </SettingsSection>
  {:else if sub === 'typing' && voiceTyping}
    <SettingsSection title="Voice typing">
      <SwitchRow
        label="Type what you say anywhere"
        hint={`${voiceTyping.mode === 'hold' ? 'Hold' : 'Press'} ${voiceTyping.key.shortcut || voiceTyping.shortcut} and speak. Jatayu types what you say.`}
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
            hint="Hold to talk, let go to type. A quick tap is hands-free."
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
            hint="Types after this much quiet. With Never, it waits for the key, up to 3 minutes."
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
            ? 'On GNOME, install the extension in Settings → Screen time, then log out and back in. Elsewhere, words show in a corner until you finish.'
            : voiceTyping.platform === 'macos'
              ? 'Words typed as you speak aren’t cleaned up. Turn this off to have them cleaned up.'
              : 'While you hold the key, words show in a corner and are typed when you let go. Words typed as you speak aren’t cleaned up.'}
          checked={voiceTyping.live}
          disabled={voiceTypingBusy}
          child
          onchange={(on: boolean) => saveVoiceTyping(true, null, null, null, null, on)}
        />
        <SwitchRow
          label="Clean up the text"
          hint="Punctuates and tidies. When off, your words are typed exactly."
          info="Removes ums and false starts, applies your corrections and punctuates."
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
      <SettingsSection title="Talk to Jatayu">
        {#if talk.key.unavailable}
          <!-- No key to set up, but a conversation can still be started here. -->
          <p class="set-pad">A talk key needs a desktop that gives apps a system-wide key.</p>
          {@render talkRest(talk, false)}
          {@render problem(talkNotice)}
        {:else}
          <SwitchRow
            label="Talk to Jatayu from anywhere"
            hint={`${talk.mode === 'hold' ? 'Hold' : 'Press'} ${talk.key.shortcut || talk.shortcut}. Jatayu listens and answers.`}
            info="Jatayu speaks the answer, shows it in a corner and keeps it in a chat of its own."
            checked={talk.enabled}
            disabled={talkBusy}
            onchange={(on: boolean) => saveTalk(on)}
          />
          {@render problem(talkKeyProblem)}
          {@render problem(talkNotice)}
          {#if talk.enabled}
            {#key refusals}
              <ChoiceRow
                label="How the talk key works"
                hint="Hold to talk, let go to mute. A quick tap is hands-free."
                value={talk.mode}
                options={TALK_MODES}
                disabled={talkBusy}
                child
                onchange={(mode: VoiceTypingKeyMode) => saveTalk(true, null, mode)}
              />
            {/key}
            <KeysShortcutRow
              name="Talk shortcut"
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
            {@render talkRest(talk, true)}
          {/if}
        {/if}
        {@render speechModel()}
      </SettingsSection>
    {/if}

    {#if wake}
      <SettingsSection title="Call by name">
        <SwitchRow
          label={`Answer when you say “${wake.name}”`}
          hint={wakeHint(wake)}
          info={`Say “${wake.name}” and what you want, like “${wake.name}, type I won’t be free tomorrow”. ${
            wake.micWatched === false
              ? 'Jatayu never listens while this computer is locked.'
              : 'Jatayu listens whenever no other app is using the microphone, and never while this computer is locked.'
          }`}
          checked={wake.enabled}
          disabled={wakeBusy}
          onchange={(on: boolean) => saveWake(on)}
        />
        {@render problem(wakeNotice)}
        {#if wake.enabled && wake.micWatched !== false}
          <SwitchRow
            label="Stop listening during calls"
            hint="Ignores you while another app is using the microphone."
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

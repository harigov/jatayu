<script lang="ts">
  // Settings → Notifications → Panel: what becomes a card in the corner of the
  // screen and what stays the desktop's own notification, how long the cards
  // that time out stay up, the card for a meeting being recorded, and putting
  // the panel back where it started after it has been dragged somewhere.
  //
  // Per machine, kept by the shell (`panel/settings.rs`, `panel.json`), like
  // the keys under Keyboard & voice: the panel is this
  // computer's, whichever vault the window is looking at. A phone and a
  // browser on web access have no panel, and the command is refused there,
  // so the section is not drawn -- as those keys are not. Each change is
  // saved as it is made; there is no Save.

  import { api, isWeb, mobileShell } from '../lib/api'
  import { errorMessage } from '../lib/errors'
  import { plural } from '../lib/format'
  import { app } from '../lib/state.svelte'
  import type { PanelRoute, PanelSettings } from '../lib/types'
  import ActionRow from './settings/ActionRow.svelte'
  import ChoiceRow from './settings/ChoiceRow.svelte'
  import SettingsSection from './settings/SettingsSection.svelte'
  import SwitchRow from './settings/SwitchRow.svelte'

  /** `null` until it has been read, and where there is no panel to set. */
  let settings = $state<PanelSettings | null>(null)
  let busy = $state(false)
  /** What went wrong with the last change, said in the section. */
  let notice = $state<string | null>(null)
  /** What "Put the panel back" did. */
  let placeNotice = $state<string | null>(null)

  if (!isWeb && !mobileShell) {
    void api
      .panelSettings()
      .then((s) => (settings = s))
      .catch(() => (settings = null))
  }

  type RouteKey = 'mail' | 'notes' | 'asks'

  const ROUTES: { key: RouteKey; label: string; hint: string }[] = [
    {
      key: 'mail',
      label: 'New mail',
      hint: 'A new message with a box to reply in, and invitations with Accept and Decline.',
    },
    {
      key: 'notes',
      label: 'Meeting notes and action items',
      hint: 'A recorded meeting’s notes, with each action item to accept or reject.',
    },
    {
      key: 'asks',
      label: 'Assistant questions',
      hint: 'A yes, no or answer it needs while working alone, or in a chat you’re not viewing.',
    },
  ]

  const ROUTE_CHOICES: { value: PanelRoute; label: string }[] = [
    { value: 'panel', label: 'Panel' },
    { value: 'notification', label: 'System notification' },
  ]

  /** How long a mail card stays up, in seconds. */
  const MAIL_SECONDS = [10, 20, 45, 90, 180]
  /** How long the action items stay up to be decided, in seconds. */
  const NOTES_SECONDS = [60, 120, 300, 600]

  /** The choices, and the one in force if it is none of them -- set by hand
   *  in the file. */
  function withCurrent(choices: number[], current: number): number[] {
    return choices.includes(current) ? choices : [...choices, current].sort((a, b) => a - b)
  }

  /** "45 seconds", "3 minutes": whole minutes as minutes. */
  function duration(seconds: number): string {
    return seconds >= 60 && seconds % 60 === 0
      ? plural(seconds / 60, 'minute')
      : plural(seconds, 'second')
  }

  function durations(choices: number[], current: number) {
    return withCurrent(choices, current).map((value) => ({ value, label: duration(value) }))
  }

  /** One route changed, as the rest of the settings are. */
  function routed(key: RouteKey, value: PanelRoute): Partial<PanelSettings> {
    const change: Partial<PanelSettings> = {}
    change[key] = value
    return change
  }

  /** Save a change: drawn at once, and put back as it was if the shell
   *  refuses it. */
  async function save(change: Partial<PanelSettings>) {
    if (!settings) return
    const was = settings
    const next: PanelSettings = { ...settings, ...change }
    settings = next
    notice = null
    busy = true
    try {
      settings = await api.setPanelSettings(next)
    } catch (e) {
      settings = was
      notice = errorMessage(e)
    } finally {
      busy = false
    }
  }

  async function resetPlace() {
    placeNotice = null
    try {
      await api.panelResetPlace()
      placeNotice = 'The panel opens in the top-right corner again.'
    } catch (e) {
      placeNotice = errorMessage(e)
    }
  }
</script>

{#if settings}
  <!-- Not `desktop-only`: the desktop app in a narrow window is laid out as
       a phone is, and its panel is still there to set. -->
  <SettingsSection
    title="Panel"
    note="Cards in a corner of the screen, for what you can deal with in a moment."
    info="Choose what goes on a card, without coming back to this window, and what stays a notification from your desktop."
  >
    <!-- Cards for an app that is switched off are never raised, so their
       choice is not offered. -->
    {#each ROUTES.filter((r) => (r.key !== 'mail' || app.canShow('mail')) && (r.key !== 'notes' || app.canShow('notes'))) as r (r.key)}
      <ChoiceRow
        label={r.label}
        hint={r.hint}
        value={settings[r.key]}
        options={ROUTE_CHOICES}
        disabled={busy}
        onchange={(value: PanelRoute) => save(routed(r.key, value))}
      />
      {#if r.key === 'mail' && settings.mail === 'panel'}
        <ChoiceRow
          child
          label="Keep mail cards up for"
          info="A card waits while the pointer is on it or it holds words you have not sent."
          value={settings.mailSeconds}
          options={durations(MAIL_SECONDS, settings.mailSeconds)}
          disabled={busy}
          onchange={(mailSeconds: number) => save({ mailSeconds })}
        />
      {:else if r.key === 'notes' && settings.notes === 'panel'}
        <ChoiceRow
          child
          label="Leave action items to decide for"
          hint="Then the card goes, and what you did not decide waits in Proposals."
          value={settings.notesSeconds}
          options={durations(NOTES_SECONDS, settings.notesSeconds)}
          disabled={busy}
          onchange={(notesSeconds: number) => save({ notesSeconds })}
        />
      {/if}
    {/each}

    <SwitchRow
      label="Show a card while a meeting is recorded"
      hint="Time, sound level, your own notes, and questions about what’s been said."
      checked={settings.recordingCard}
      disabled={busy}
      onchange={(recordingCard: boolean) => save({ recordingCard })}
    />

    <ActionRow
      label="Panel position"
      hint={placeNotice ?? 'Drag a card by its top to move it; it opens where you leave it.'}
      button="Put the panel back in its corner"
      onclick={resetPlace}
    />

    {#if notice}<p class="set-pad" role="status">{notice}</p>{/if}
  </SettingsSection>
{/if}

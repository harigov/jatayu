<script lang="ts">
  // Settings → General: the app itself. Which apps are on, what it does on
  // this computer, the time zone, setup, and what this copy and this vault
  // are.

  import { agent } from '../../../lib/assistant/agent.svelte'
  import { APP_ORDER, APPS, BAR_ORDER, type Section } from '../../../lib/apps'
  import { humanBytes, plural } from '../../../lib/format'
  import { api, isWeb, mobileShell } from '../../../lib/api'
  import { errorMessage } from '../../../lib/errors'
  import { onboarding } from '../../../lib/onboarding/onboarding.svelte'
  import { trayWord } from '../../../lib/platform'
  import { app } from '../../../lib/state.svelte'
  import { tray } from '../../../lib/shell/tray.svelte'
  import type { LoginStart } from '../../../lib/types'
  import ActionRow from '../ActionRow.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import FactRow from '../FactRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'
  import AppIconRows from '../parts/AppIconRows.svelte'
  import UpdatesSection from '../parts/UpdatesSection.svelte'

  if (agent.supported) void agent.load()

  /** Whether this computer starts Jatayu at sign-in, asked of its system each
   *  time the page opens. */
  const computer = !isWeb && !mobileShell
  let login = $state<LoginStart | null>(null)
  if (computer) {
    void api
      .startAtLogin()
      .then((s) => (login = s))
      .catch(() => {})
  }

  async function setLogin(on: boolean) {
    try {
      login = await api.setStartAtLogin(on)
    } catch (e) {
      login = { on: login?.on ?? false, problem: errorMessage(e) }
    }
  }
  const settings = $derived(agent.supported ? agent.settings : null)
  const status = $derived(app.status)

  const localZone = Intl.DateTimeFormat().resolvedOptions().timeZone

  /**
   * Every zone the platform knows, with this machine's first if it is not
   * already in the list.
   *
   * `supportedValuesOf` is in every engine this application runs in; the
   * fallback is a short list rather than an empty picker, because a select
   * with one option in it reads as broken.
   */
  const ZONES: string[] = (() => {
    const of = (Intl as { supportedValuesOf?: (k: string) => string[] }).supportedValuesOf
    const all = of ? of('timeZone') : ['UTC', localZone]
    return [...new Set([localZone, ...all])].sort()
  })()

  /** The apps as the app bar has them, then what is not in the bar. */
  const listed: Section[] = [
    ...BAR_ORDER,
    ...APP_ORDER.filter((s) => !(BAR_ORDER as readonly Section[]).includes(s)),
  ]

  // A zone stored by another machine may be one this list does not name, and
  // the menu must still say what is chosen.
  const zoneOptions = $derived.by(() => {
    const stored = settings?.timezone
    const zones = stored && !ZONES.includes(stored) ? [stored, ...ZONES] : ZONES
    return [
      // Left empty, the zone is that of the computer keeping the vault, which
      // from a window on another one is not this one's and is not known here.
      {
        value: '',
        label: app.vaultHere
          ? `This ${mobileShell ? 'phone' : 'computer'}’s (${localZone})`
          : 'Your computer’s',
      },
      ...zones.map((zone) => ({ value: zone, label: zone })),
    ]
  })

  /** The media folder's size, counted once this page is shown -- see
   *  `app.mediaBytes` -- and then kept while it is. */
  let mediaSize: Promise<number | null> | null = null
  function media(): Promise<number | null> {
    return (mediaSize ??= app.mediaBytes())
  }
</script>

<UpdatesSection part="offer" />

<SettingsSection
  title="Apps"
  note="An app that is off is hidden everywhere. Nothing in it is deleted."
  info="An app you turn off leaves the sidebar, search, Home and notifications. Turn it on again any time."
>
  {#each listed.filter((s) => APPS[s].supported(app)) as s (s)}
    <SwitchRow
      label={APPS[s].label}
      symbol={APPS[s].symbol}
      tint="var(--app-{s})"
      hint={s === 'journal' ? `${APPS[s].about} Always on.` : APPS[s].about}
      checked={!onboarding.isAppOff(s)}
      disabled={s === 'journal' || onboarding.busy}
      onchange={(on: boolean) => onboarding.setAppOff(s, !on).catch(() => {})}
    />
  {/each}
</SettingsSection>

{#if computer}
  <SettingsSection title="This computer">
    {#if tray.supported}
      <!-- What closing the window does follows from the icon being up --
           `showing`, the shell's own answer, which is what its close handler
           asks too: with it, closing hides the window and Quit is in the menu.
           Without it, closing quits unless there is work to do and a hotkey to
           come back by, which is more than a line here should try to say. -->
      <SwitchRow
        label="Show Jatayu in the {trayWord}"
        hint={tray.unavailable
          ? `This computer has no ${trayWord}, so closing the window quits Jatayu.`
          : tray.showing
            ? `Closing the window keeps Jatayu running. Quit it from the ${trayWord} menu.`
            : 'Add a journal entry, a task or a time block without opening the window.'}
        info={tray.showing && !tray.unavailable
          ? 'Its menu adds a journal entry, a task or a time block.'
          : null}
        checked={tray.enabled}
        disabled={tray.unavailable}
        onchange={(on: boolean) => tray.setEnabled(on)}
      />
      {#if tray.enabled && !tray.unavailable && app.canShow('calendar')}
        <SwitchRow
          child
          label="Show the next meeting in the {trayWord}"
          hint="The current or next meeting today. Hidden while locked."
          checked={tray.meetingEnabled}
          onchange={(on: boolean) => tray.setMeetingEnabled(on)}
        />
      {/if}
    {/if}
    {#if login}
      <SwitchRow
        label="Start Jatayu when you sign in"
        hint="{tray.enabled && !tray.unavailable
          ? `It starts in the ${trayWord}.`
          : 'It starts minimised.'} Routines and briefs run once your vault is open."
        info="To have it open without your password, see Settings → Security."
        checked={login.on}
        onchange={setLogin}
      />
      {#if login.problem}<p class="set-pad set-problem" role="alert">{login.problem}</p>{/if}
    {/if}
    <AppIconRows />
  </SettingsSection>
{/if}

{#if settings}
  <SettingsSection title="Time zone">
    <ChoiceRow
      label="Your time zone"
      hint="Times like “7 in the morning” follow this zone."
      info="If your vault is on another computer, this keeps times right for where you are."
      value={settings.timezone ?? ''}
      options={zoneOptions}
      onchange={(zone: string) => agent.change({ timezone: zone || null })}
    />
    <ChoiceRow
      label="Clock in notifications"
      value={settings.hour24 ? '24' : '12'}
      options={[
        { value: '12', label: '12-hour' },
        { value: '24', label: '24-hour' },
      ]}
      onchange={(clock: string) => agent.change({ hour24: clock === '24' })}
    />
  </SettingsSection>
{/if}

<!-- Offered on a vault made before the first run too: going through it writes a
     finished record, so it does not come back by itself. -->
<SettingsSection title="Setup">
  <ActionRow
    label="Set up again"
    hint="The questions you were asked at the start. Nothing you’ve set is lost."
    button="Set up again"
    onclick={() => onboarding.rerun()}
  />
</SettingsSection>

<SettingsSection title="About">
  <UpdatesSection part="rows" />
  <FactRow label="Name" value={status?.name} />
  <FactRow
    label="Vault kept in"
    value={status?.backend === 'postgres' ? 'A database server' : 'A file'}
  />
  <FactRow label="Encryption" value={status?.encrypted ? 'On' : 'Off'} warn={!status?.encrypted} />
  {#if status?.stats}
    <FactRow label="Entries" value={plural(status.stats.entries, 'entry', 'entries')} />
    <FactRow label="Photos and videos">
      {#await media()}
        …
      {:then bytes}
        {bytes === null ? 'Unknown' : humanBytes(bytes)}
      {/await}
    </FactRow>
  {/if}
  <FactRow label="Location">
    <span class="path">{status?.path}</span>
  </FactRow>
</SettingsSection>

<style>
  .path {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
  }
</style>

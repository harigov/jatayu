<script lang="ts">
  // Where health data comes from: each way in, how it is doing, and which
  // device to believe when two of them saw the same thing.
  //
  // A source is one connection -- this app on a phone reading Apple Health or
  // Health Connect there, a service fetched on a timer, an Apple Health export
  // file, readings typed here.
  // Its card says when it was last heard from, how much it has brought,
  // which devices that was (a Watch, a phone, a scale). A source can be
  // renamed, paused (what it sends is refused until
  // it is resumed) or deleted -- which asks, and never takes back what it
  // already brought.
  //
  // Priority is the order devices are believed in. Two devices that both
  // counted the same steps in the same quarter hour would add up to double,
  // so only the first one in this list that reported in it is counted.
  // The list is the devices every source has named, with the saved order
  // first; moving one saves the whole order.
  //
  // On the phone app the phone itself is a way in too: its own health store,
  // read by this app and sent to a source the phone shell connects in the
  // vault, on the computer or on the phone itself (docs/plans/phone.md). Connecting asks the phone for access,
  // makes the source and syncs; that source's card is marked as this phone's
  // and has the phone's own last sync, "Sync now" and "Stop sending". Paused
  // on the computer, the phone reads and sends nothing, and the card says so
  // rather than calling it a failure; resuming it there syncs at once.
  // Stopped by the phone itself -- its source deleted on the computer -- the
  // reason stays under the offer to connect again.
  // A source a connector fetches (FreeStyle Libre, through LibreLinkUp, is
  // the first) is one too: signed in to once, then fetched by the service on
  // the connector's own timer. Its card, its icon and its words all come from
  // what the connector says of itself. The card has "Sync now", and when the
  // service says the sign-in no longer works, the error and a way to sign in
  // again for that same source.
  // A retired Health Auto Export source stays as a card so it can be deleted.
  // An iPhone also writes the workouts done in Jatayu to Apple Health, those
  // done on the computer too, whether or not it sends anything the other way.

  import { health } from '../../lib/health/health.svelte'
  import { connectorDescribe, connectorIcon, isPhoneApp } from '../../lib/health/health'
  import { focusOnMount } from '../../lib/ui/focus'
  import { relativeTime } from '../../lib/format'
  import { menu } from '../../lib/ui/menu.svelte'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import { phone as handheld } from '../../lib/phone/phone.svelte'
  import { phoneSync } from '../../lib/phone/phonesync.svelte'
  import { workoutHealth } from '../../lib/phone/workout-health.svelte'
  import { errorMessage } from '../../lib/errors'
  import type { HealthSource, HealthSourceId, PhoneStatus } from '../../lib/types'
  import HealthConnectorSignIn from './HealthConnectorSignIn.svelte'
  import { reorder as byHand } from '../../lib/ui/reorder'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import SettingRow from '../settings/SettingRow.svelte'
  import SettingsSection from '../settings/SettingsSection.svelte'
  import SwitchRow from '../settings/SwitchRow.svelte'

  /** Where Health Connect comes from, for a phone that cannot read it: said
   *  after whatever the phone said about it ("needs an update"). */
  const HEALTH_CONNECT_WHERE =
    'It comes with Android 14 and later, and from the Play Store on Android 9 to 13.'

  const settings = $derived(health.settings)

  // ── fetched sources ──────────────────────────────────────────────────

  /** The sign-in that is open: a new connection to a connector, or a source
   *  signing in again. */
  let signingIn = $state<{ connector: string; source: HealthSourceId | null } | null>(null)
  /** The fetched source being fetched now. */
  let fetching = $state<HealthSourceId | null>(null)
  /** Why the last "Sync now" failed, said on that card. */
  let fetchProblem = $state<{ id: HealthSourceId; text: string } | null>(null)

  /** A connector's description under its name, without saying the name twice:
   *  "FreeStyle Libre, through LibreLinkUp" reads "Through LibreLinkUp". */
  function under(name: string, describe: string): string {
    if (!describe.startsWith(`${name}, `)) return describe
    const rest = describe.slice(name.length + 2)
    return rest.charAt(0).toUpperCase() + rest.slice(1)
  }

  async function syncFetched(s: HealthSource) {
    fetching = s.id
    fetchProblem = null
    try {
      const report = await health.syncSource(s.id)
      if (!report)
        fetchProblem = { id: s.id, text: 'Couldn’t get new data. Try again in a minute.' }
    } finally {
      fetching = null
    }
  }

  // ── this phone ───────────────────────────────────────────────────────
  //
  // Turning it on, syncing and stopping are the phone shell's (`phoneSync`),
  // which answers with the phone's whole status; the source is the vault's,
  // made or fed by the shell on the computer, so after each the sources are
  // read again.

  /** Why the last of this phone's buttons failed, in the shell's words. Kept
   *  here, not read from `phoneSync.error`, which Screen time's calls set too. */
  let phoneProblem = $state('')
  /** Which of this phone's buttons is waiting for the shell. */
  let phoneWorking = $state<'connect' | 'allow' | 'medications' | 'reset' | 'sync' | 'stop' | null>(
    null,
  )

  if (phoneSync.here) void phoneSync.load().then(() => (phoneProblem = phoneSync.error))

  /** This phone, as its shell last said; null anywhere but the phone app. */
  const phone = $derived(phoneSync.here ? phoneSync.status : null)
  /** What this phone's own health store is called. */
  const store = $derived(phone?.platform === 'ios' ? 'Apple Health' : 'Health Connect')
  /** The source this phone sends to, once it has connected one. */
  const mine = $derived(phone?.health.sourceId ?? null)
  /** Offered while this phone could send and does not. */
  const offerPhone = $derived(!!phone && phone.health.available && !phone.health.enabled)
  // Read again on opening: the permission may have changed in the Health app.
  void workoutHealth.load()
  /** Saving workouts to Apple Health; null where there is none to save to. */
  const workouts = $derived(
    phone?.platform === 'ios' && workoutHealth.status?.access !== 'unavailable'
      ? workoutHealth.status
      : null,
  )
  /** The iPhone's own question is up. */
  let asking = $state(false)
  async function saveWorkouts(on: boolean): Promise<void> {
    asking = on
    try {
      await workoutHealth.setOn(on)
      phoneProblem = ''
    } catch (e) {
      phoneProblem = errorMessage(e)
    } finally {
      asking = false
    }
  }

  /** A reason as a sentence to show: first letter capitalised, a full stop on
   *  the end. The phone's messages arrive in lower case without one. */
  function sentence(message: string): string {
    const text = message.trim()
    if (!text) return text
    const capital = text[0]!.toUpperCase() + text.slice(1)
    return /[.!?]$/.test(capital) ? capital : `${capital}.`
  }

  /** What the phone said about its health store, as a sentence; empty when
   *  it said nothing. Only Health's own (`health.note`): what the phone says
   *  about its guard belongs to Screen time. */
  const storeNote = $derived(phone?.health.note ? sentence(phone.health.note) : '')
  /** Why this phone's store cannot be read, when it cannot -- with the
   *  phone's own sentence if it gave one ("Health Connect needs an update"),
   *  and on Android where to get Health Connect after it. */
  const unavailable = $derived.by(() => {
    if (!phone || phone.health.available) return ''
    if (phone.platform === 'ios') {
      return ['Apple Health can’t be read on this device.', storeNote].filter(Boolean).join(' ')
    }
    const parts = ['Health Connect can’t be read on this phone.', storeNote, HEALTH_CONNECT_WHERE]
    return parts.filter(Boolean).join(' ')
  })
  /** An iPhone with something to say about Apple Health while it can be
   *  read: new kinds of data to choose from since it was asked, or why
   *  asking failed. Apple's sheet is offered again, even with something
   *  already allowed. */
  const askAgain = $derived(phone?.platform === 'ios' && phone.health.available && !!storeNote)
  /** This phone sends, but to no source in the list: one somebody deleted on
   *  another device, or none at all. Not said before the list is first read,
   *  nor while a button is still at work, when it is about to be read again. */
  const lost = $derived(
    !!phone &&
      phone.health.enabled &&
      health.loaded &&
      phoneWorking === null &&
      !health.sources.some((s) => s.id === mine),
  )

  async function onPhone(
    what: NonNullable<typeof phoneWorking>,
    call: () => Promise<void>,
  ): Promise<void> {
    phoneWorking = what
    try {
      await call()
      phoneProblem = phoneSync.error
      await health.reloadSources()
    } finally {
      phoneWorking = null
    }
  }

  /** Ask the phone's store for access, connect this phone's source on the
   *  computer, and send what it has: the shell does all three. */
  const connectPhone = () => onPhone('connect', () => phoneSync.enable('health', true))
  /** The system's sheet of what this app may read, again. */
  const allowPhone = () => onPhone('allow', () => phoneSync.permission('health'))
  /** iPhone 26+: choose which medications to share (per-object). */
  const allowMedications = () =>
    onPhone('medications', () => phoneSync.permission('healthMedications'))
  /** Clear the dose anchor and send medications again. */
  const resetMedications = () => onPhone('reset', () => phoneSync.resetHealth('medications'))
  const syncPhone = () => onPhone('sync', () => phoneSync.sync())
  /** The source and what it brought stay; the phone stops reading and sending. */
  const stopPhone = () => onPhone('stop', () => phoneSync.enable('health', false))

  /** Delete a source, asking first. This phone's own, while it sends, also
   *  stops the phone sending to a source that would no longer be there. */
  function deleteSource(s: HealthSource) {
    const sending = phone !== null && s.id === mine && phone.health.enabled
    health.deleteSource(s, sending ? stopPhone : undefined)
  }

  // ── renaming and pausing ─────────────────────────────────────────────

  let renaming = $state<HealthSourceId | null>(null)
  let draftName = $state('')

  function startRename(s: HealthSource) {
    renaming = s.id
    draftName = s.name
  }

  function finishRename(s: HealthSource) {
    // Escape and Enter have already cleared this; a blur after them is not
    // a second answer.
    if (renaming !== s.id) return
    renaming = null
    const next = draftName.trim()
    if (next === '' || next === s.name) return
    void health.saveSource({ ...$state.snapshot(s), name: next })
  }

  function renameKeys(e: KeyboardEvent & { currentTarget: HTMLInputElement }, s: HealthSource) {
    if (e.key === 'Enter') {
      e.preventDefault()
      finishRename(s)
    } else if (e.key === 'Escape') {
      e.preventDefault()
      e.stopPropagation()
      renaming = null
    }
  }

  /** Pause or resume a source. This phone's own, resumed while it sends,
   *  syncs at once: it read nothing while paused, and its next sync could be
   *  ten minutes off. */
  async function togglePaused(s: HealthSource) {
    const resuming = s.paused
    const ownSending = phone !== null && s.id === mine && phone.health.enabled
    const saved = await health.saveSource({ ...$state.snapshot(s), paused: !s.paused })
    if (saved && resuming && ownSending) await syncPhone()
  }

  /** What a source's ⋯ holds, delete last. */
  const sourceMenu = (s: HealthSource): MenuItem[] =>
    tidyMenu([
      {
        label: s.paused ? 'Resume' : 'Pause',
        icon: s.paused ? 'play' : 'pause',
        run: () => void togglePaused(s),
      },
      SEP,
      { label: 'Delete…', icon: 'trash', danger: true, run: () => deleteSource(s) },
    ])

  // ── which device counts first ────────────────────────────────────────

  const devices = $derived([...new Set(health.sources.flatMap((s) => s.status.devices))])
  const ranked = $derived([...new Set([...(settings?.priority ?? []), ...devices])])

  let dragFrom = $state<number | null>(null)
  let dragOver = $state<number | null>(null)
  /** What the last move said, for a screen reader. */
  let said = $state('')

  function reorder(from: number, to: number) {
    const current = settings
    if (!current || from === to) return
    const next = [...ranked]
    const [moved] = next.splice(from, 1)
    if (moved === undefined) return
    next.splice(Math.max(0, Math.min(to, next.length)), 0, moved)
    said = `${moved} is now number ${next.indexOf(moved) + 1} of ${next.length}.`
    void health.saveSettings({ ...$state.snapshot(current), priority: next })
  }

  /** A finger's: `before` is the one it goes in front of, or null for the end. */
  function moveBefore(name: string, before: string | null) {
    const others = ranked.filter((n) => n !== name)
    reorder(ranked.indexOf(name), before === null ? others.length : others.indexOf(before))
  }

  function onDragStart(e: DragEvent, i: number) {
    dragFrom = i
    if (e.dataTransfer) {
      e.dataTransfer.effectAllowed = 'move'
      e.dataTransfer.setData('text/plain', ranked[i] ?? '')
    }
  }

  function onDragOver(e: DragEvent, i: number) {
    if (dragFrom === null) return
    e.preventDefault()
    if (e.dataTransfer) e.dataTransfer.dropEffect = 'move'
    dragOver = i
  }

  function onDrop(e: DragEvent, i: number) {
    e.preventDefault()
    const from = dragFrom
    dragFrom = null
    dragOver = null
    if (from !== null) reorder(from, i)
  }

  function onDragEnd() {
    dragFrom = null
    dragOver = null
  }
</script>

<!-- This phone's part of its own source: when it last sent, what it still
     needs, and the buttons that sync or stop it. Rows of the source's card, or
     of the first card when the source is not in the list. `paused`: the
     computer holds the source paused, and so refuses what the phone would
     send. -->
{#snippet thisPhone(h: PhoneStatus['health'], paused: boolean)}
  {#if !h.enabled}
    <p class="set-pad">This phone no longer sends to it.</p>
  {:else}
    <SettingRow
      label="Last sync"
      info={phone?.platform === 'ios'
        ? 'Sends when the app opens or you come back to it, every ten minutes while open, and in the background when iOS allows (usually hourly, phone unlocked).'
        : 'Sends when the app opens or you come back to it, and every ten minutes while open.'}
    >
      <span class="set-value">{h.lastAt ? relativeTime(h.lastAt) : 'Not yet'}</span>
    </SettingRow>
    {#if !h.permitted || phone?.platform === 'ios'}
      <SettingRow
        label="What it may read"
        hint={!h.permitted
          ? phone?.platform === 'ios'
            ? 'Apple Health has not been asked yet what this app may read.'
            : 'Health Connect has not let this app read anything yet.'
          : 'Something missing? Look in Settings → Privacy & Security → Health → Jatayu.'}
        info={h.permitted ? 'Apple Health never tells an app what it may read.' : null}
      >
        {#if !h.permitted || askAgain}
          <button
            class="btn btn-outline btn-sm"
            disabled={phoneSync.busy}
            onclick={() => void allowPhone()}
          >
            {phoneWorking === 'allow' ? 'Asking…' : 'Choose what it may read…'}
          </button>
        {/if}
      </SettingRow>
    {/if}
    {#if storeNote && h.available}
      <p class="set-pad">{storeNote}</p>
    {/if}
    {#if h.medicationsAvailable}
      <SettingRow
        label="Medications"
        hint={h.medicationsPermitted ? null : 'Not shared yet. Choose which ones Jatayu may read.'}
      >
        <button
          class="btn btn-outline btn-sm"
          disabled={phoneSync.busy}
          onclick={() => void allowMedications()}
        >
          {phoneWorking === 'medications'
            ? 'Asking…'
            : h.medicationsPermitted
              ? 'Change shared medications…'
              : 'Choose medications…'}
        </button>
      </SettingRow>
    {/if}
    {#if h.unmatchedDoses > 0}
      <SettingRow
        label="Doses not matched"
        hint="{h.unmatchedDoses} {h.unmatchedDoses === 1
          ? 'dose didn’t'
          : 'doses didn’t'} match a medication here. Add it, then send again."
      >
        <button
          class="btn btn-outline btn-sm"
          disabled={phoneSync.busy || paused}
          onclick={() => void resetMedications()}
        >
          {phoneWorking === 'reset' ? 'Sending…' : 'Send medications again'}
        </button>
      </SettingRow>
    {/if}
    {#if paused}
      <p class="set-pad">Paused. Choose Resume in the ⋯ menu to start again.</p>
    {:else if h.lastError}
      <p class="set-pad bad" role="status">The last sync failed: {h.lastError}</p>
    {/if}
    <div class="set-pad set-buttons end">
      <button
        class="btn btn-outline btn-sm"
        disabled={phoneSync.busy || paused}
        onclick={() => void syncPhone()}
      >
        <Icon name="refresh" size={13} />
        {phoneWorking === 'sync' ? 'Syncing…' : 'Sync now'}
      </button>
      <button
        class="btn btn-outline btn-sm"
        disabled={phoneSync.busy}
        onclick={() => void stopPhone()}
      >
        {phoneWorking === 'stop' ? 'Stopping…' : 'Stop sending'}
      </button>
    </div>
  {/if}
{/snippet}

<SettingsSection
  title="Sources"
  info="Where health data comes from. Pause a source to stop new data. Deleting it keeps what it brought."
  plain
>
  <div class="stack">
    {#if offerPhone || unavailable || lost || phoneProblem || health.fetchedConnectors.length > 0 || health.sources.length === 0}
      <div class="set-card">
        {#if offerPhone && phone}
          <SettingRow
            label={store}
            hint="Sends the last thirty days, then what is new each time the app is open."
            info="Steps, sleep, heart rate, workouts and more, as this phone and the apps on it record them."
          >
            <button
              class="btn btn-outline btn-sm"
              disabled={phoneSync.busy}
              onclick={() => void connectPhone()}
            >
              <Icon name="heart-pulse" size={13} />
              {phoneWorking === 'connect' ? 'Connecting…' : `Connect ${store}`}
            </button>
          </SettingRow>
        {/if}
        {#each health.fetchedConnectors as c (c.id)}
          <SettingRow label={c.name} hint={under(c.name, c.describe)}>
            <button
              class="btn btn-outline btn-sm"
              disabled={signingIn?.connector === c.id && signingIn.source === null}
              onclick={() => (signingIn = { connector: c.id, source: null })}
            >
              <Icon name="plus" size={13} />
              Connect {c.name}
            </button>
          </SettingRow>
        {/each}
        {#if signingIn && signingIn.source === null}
          {@const info = health.connectorInfo(signingIn.connector)}
          {#if info}
            <div class="set-pad">
              <HealthConnectorSignIn {info} onclose={() => (signingIn = null)} />
            </div>
          {/if}
        {/if}

        {#if unavailable}
          <p class="set-pad">{unavailable}</p>
        {:else if offerPhone && phone}
          {#if storeNote}
            <p class="set-pad">{storeNote}</p>
          {/if}
          <!-- Why the phone stopped sending by itself: its source deleted on the
               computer. Nothing else would say so -- with Health off there is no
               card of this phone's to say it on. -->
          {#if phone.health.lastError}
            <p class="set-pad bad" role="status">{sentence(phone.health.lastError)}</p>
          {/if}
        {:else if lost && phone}
          <p class="set-pad">
            This phone’s source is gone, maybe deleted on another device. Stop sending, then connect
            {store} again.
          </p>
          {@render thisPhone(phone.health, false)}
        {/if}

        {#if phoneProblem}
          <p class="set-pad bad" role="status">{phoneProblem}</p>
        {/if}

        {#if health.sources.length === 0}
          <p class="set-pad set-empty">
            {#if offerPhone}
              Nothing is connected yet. Connect {store} to send this phone’s readings, add a service,
              or import a file below.
            {:else}
              Nothing is connected yet. Import an Apple Health export below, or connect Jatayu on
              your phone.
            {/if}
          </p>
        {/if}
      </div>
    {/if}

    {#if workouts}
      <div class="set-card">
        <SwitchRow
          label="Save workouts to Apple Health"
          hint="Workouts you do in Jatayu are saved there."
          info="iOS 26 records a workout as you go; earlier versions save it at the end. Heart rate comes from AirPods or a strap that measure it, not from the phone."
          checked={workouts.on}
          onchange={saveWorkouts}
        />
        <!-- Offered to one who refused as well: iOS can call it refused when it
             never asked, and asks nothing of one it did ask. -->
        {#if workouts.on && workouts.access !== 'allowed'}
          <SettingRow
            child
            label="Jatayu can’t save them yet"
            hint={workouts.access === 'denied'
              ? 'If your iPhone doesn’t ask, open the Health app, your profile, Apps, then Jatayu. Turn on Workouts under what it can write.'
              : 'Your iPhone asks once. Turn on Workouts there.'}
          >
            <button
              class="btn btn-outline btn-sm"
              disabled={asking}
              onclick={() => void saveWorkouts(true)}>Allow saving…</button
            >
          </SettingRow>
        {/if}
      </div>
    {/if}

    <ul class="cards">
      {#each health.sources as s (s.id)}
        {@const here = phone !== null && s.id === mine}
        <li class="set-card" class:paused={s.paused}>
          <div class="set-pad card-head">
            <span class="mark" aria-hidden="true"
              ><Icon name={connectorIcon(health.connectors, s.connector)} size={16} /></span
            >
            <div class="titles">
              {#if renaming === s.id}
                <input
                  class="field rename"
                  bind:value={draftName}
                  aria-label="Name of this source"
                  autocomplete="off"
                  spellcheck="false"
                  use:focusOnMount
                  onblur={() => finishRename(s)}
                  onkeydown={(e) => renameKeys(e, s)}
                />
              {:else}
                <span class="name">
                  {s.name}
                  <IconButton
                    icon="pencil"
                    size="small"
                    label="Rename {s.name}"
                    onclick={() => startRename(s)}
                  />
                  {#if here}
                    <span class="tag">This phone</span>
                  {/if}
                  {#if s.paused}
                    <span class="tag">Paused</span>
                  {/if}
                </span>
              {/if}
              <span class="set-hint">
                {under(s.name, connectorDescribe(health.connectors, s.connector))}
              </span>
            </div>
            <IconButton
              icon="more"
              label="More, for {s.name}"
              size="small"
              menu
              onclick={(e: MouseEvent) => menu.show(e, sourceMenu(s))}
            />
          </div>

          <div class="set-pad">
            <dl class="facts">
              <div>
                <dt>Last heard from</dt>
                <dd>
                  {s.status.lastReceivedAt ? relativeTime(s.status.lastReceivedAt) : 'not yet'}
                </dd>
              </div>
              <div>
                <dt>Readings so far</dt>
                <dd>{s.status.samplesTotal.toLocaleString()}</dd>
              </div>
              {#if s.status.newestSampleAt}
                <div>
                  <dt>Newest reading</dt>
                  <dd>{relativeTime(s.status.newestSampleAt)}</dd>
                </div>
              {/if}
            </dl>

            {#if s.status.devices.length > 0}
              <div class="devices">
                <span>Devices</span>
                {#each [...new Set(s.status.devices)] as d (d)}
                  <span class="tag">{d}</span>
                {/each}
              </div>
            {/if}

            {#if s.status.lastError}
              <p class="set-problem" role="status">Last problem: {s.status.lastError}</p>
            {/if}
          </div>

          {#if here && phone}
            {@render thisPhone(phone.health, s.paused)}
          {:else if isPhoneApp(s.connector)}
            <p class="set-pad">
              Sent by Jatayu on {s.name} while it’s open there.
            </p>
          {/if}

          {#if s.fetched}
            {@const info = health.connectorInfo(s.connector)}
            {#if signingIn?.source === s.id && info}
              <div class="set-pad">
                <HealthConnectorSignIn {info} source={s} onclose={() => (signingIn = null)} />
              </div>
            {:else}
              <SettingRow
                label="Sync"
                hint="Updates every {info?.everyMinutes ?? 5} minutes while Jatayu is unlocked."
              >
                <div class="set-buttons">
                  <button
                    class="btn btn-outline btn-sm"
                    disabled={fetching !== null || s.paused || s.status.needsSignIn}
                    onclick={() => void syncFetched(s)}
                  >
                    <Icon name="refresh" size={13} />
                    {fetching === s.id ? 'Syncing…' : 'Sync now'}
                  </button>
                  <!-- Offered always, not only when the source needs it: a
                       failure that only a new sign-in mends (the person no
                       longer followed) can arrive as a plain error. -->
                  {#if info?.signIn}
                    <button
                      class="btn btn-sm btn-outline"
                      onclick={() => (signingIn = { connector: s.connector, source: s.id })}
                    >
                      Sign in again…
                    </button>
                  {/if}
                </div>
              </SettingRow>
              {#if fetchProblem?.id === s.id}
                <p class="set-pad bad" role="status">{fetchProblem.text}</p>
              {/if}
            {/if}
          {/if}
        </li>
      {/each}
    </ul>
  </div>
</SettingsSection>

<SettingsSection
  title="Preferred device"
  note="When two devices count the same steps, the higher one wins."
  info="Compared every 15 minutes, for steps and energy. Drag to reorder, or use the arrows."
>
  {#if ranked.length === 0}
    <p class="set-pad set-empty">Devices show up here once a source has sent something.</p>
  {:else}
    <ol class="set-list" aria-label="Preferred device" use:byHand={{ move: moveBefore }}>
      {#each ranked as name, i (name)}
        <li
          class="rank"
          data-order={name}
          class:carried={dragFrom === i}
          class:over={dragOver === i && dragFrom !== null && dragFrom !== i}
          ondragover={(e) => onDragOver(e, i)}
          ondragleave={() => {
            if (dragOver === i) dragOver = null
          }}
          ondrop={(e) => onDrop(e, i)}
        >
          <button
            class="grip"
            draggable="true"
            tabindex="-1"
            aria-hidden="true"
            aria-label="Drag {name}"
            ondragstart={(e) => onDragStart(e, i)}
            ondragend={onDragEnd}
          >
            <Icon name="grip" size={14} />
          </button>
          <span class="place">{i + 1}</span>
          <span class="set-item">{name}</span>
          <IconButton
            icon="chevron"
            size="small"
            class="up"
            label="Move {name} up"
            disabled={i === 0}
            onclick={() => reorder(i, i - 1)}
          />
          <IconButton
            icon="chevron"
            size="small"
            class="down"
            label="Move {name} down"
            disabled={i === ranked.length - 1}
            onclick={() => reorder(i, i + 1)}
          />
          <!-- A finger's, where the one before the number is a pointer's. -->
          {#if handheld.on}
            <span class="grip" data-grip aria-hidden="true"><Icon name="grip" size={18} /></span>
          {/if}
        </li>
      {/each}
    </ol>
    <p class="sr-only" role="status">{said}</p>
  {/if}
</SettingsSection>

<style>
  .stack,
  .cards {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  .cards {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .cards:empty {
    display: none;
  }
  p {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .bad {
    color: var(--danger);
  }

  .card-head {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-3);
  }
  .paused .name {
    color: var(--fg-subtle);
  }
  .mark {
    flex: none;
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border-radius: 50%;
    background: var(--bg-sunken);
    color: var(--fg-subtle);
  }
  .titles {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .name {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
    font-size: var(--text-md);
    font-weight: 600;
    color: var(--fg);
    overflow-wrap: anywhere;
  }
  .rename {
    font-weight: 600;
  }
  .facts {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2) var(--sp-6);
    margin: 0;
  }
  .facts div {
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  dt {
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  dd {
    margin: 0;
    font-size: var(--text-base);
    color: var(--fg);
    font-variant-numeric: tabular-nums;
  }
  .devices {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
    margin-top: var(--sp-3);
  }
  .tag {
    flex: none;
  }

  .rank.carried {
    opacity: 0.5;
  }
  .rank.over {
    box-shadow: inset 0 2px 0 var(--accent);
  }
  .grip {
    display: grid;
    place-items: center;
    width: 22px;
    height: 28px;
    color: var(--fg-subtle);
    cursor: grab;
  }
  .place {
    width: 1.4em;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }
  .rank :global(.up svg) {
    rotate: -90deg;
  }
  .rank :global(.down svg) {
    rotate: 90deg;
  }

  /* ── A phone ────────────────────────────────────────────────────────
     The order of devices is moved by its arrows, or by the grip at the end of
     a row; the handle before its number is for a pointer. */
  :global([data-phone]) .rename {
    min-height: 44px;
  }
  :global([data-phone]) button.grip {
    display: none;
  }
  :global([data-phone]) span.grip {
    width: 40px;
    height: 44px;
    cursor: auto;
  }
</style>

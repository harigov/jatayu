<script lang="ts">
  // Settings → Screen time, in three tabs: what is recorded, the limits, and
  // what is kept.
  //
  // "This computer" is the machine this window runs on: whether it records,
  // what it is called in reports, how it sees the window in front, and the
  // GNOME extension where that is how. Each machine answers for itself, so
  // two computers on one vault each show their own here. The browsers sending
  // it websites are connected under Connections; here they are only listed.
  //
  // On the phone app that half is "This phone" instead, answered by the
  // phone shell (`phoneSync`, docs/plans/phone.md): whether the phone sends
  // its app usage and under what name, what that still needs the system to
  // allow -- a button to the system's own dialog or page -- and when it last
  // synced. The focus guard, which keeps Screen time's limits on the phone,
  // is beside the limits. A phone has no desktop collector, so nothing of
  // "This computer" applies to it.
  //
  // The rest is the vault's and the same on every machine.

  import { phoneSync } from '../../../lib/phone/phonesync.svelte'
  import { screentime } from '../../../lib/screentime/screentime.svelte'
  import { app } from '../../../lib/state.svelte'
  import { plural, relativeTime } from '../../../lib/format'
  import { handheld } from '../../../lib/platform'
  import { startOfDay, todayIso } from '../../../lib/time'
  import { settingsParts } from '../../../lib/settings/settings-map'
  import { takesPart } from '../../../lib/settings/settings-part.svelte'
  import { shownTab } from '../../../lib/ui/subtabs'
  import type { PhonePermission, ScreenTimeSettings } from '../../../lib/types'
  import Icon from '../../ui/Icon.svelte'
  import Loading from '../../ui/Loading.svelte'
  import SiteLimitsEditor from '../parts/SiteLimitsEditor.svelte'
  import SubTabs from '../../ui/SubTabs.svelte'
  import ActionRow from '../ActionRow.svelte'
  import Advanced from '../Advanced.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import LinkRow from '../LinkRow.svelte'
  import NumberRow from '../NumberRow.svelte'
  import SettingRow from '../SettingRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'

  const tabs = settingsParts('screentime')
  let picked = $state('tracking')
  takesPart(
    tabs.map((p) => p.id),
    (id) => (picked = id),
  )
  const sub = $derived(shownTab(tabs, picked))

  // Where this device stands, asked whenever the page opens: a permission
  // may have been taken away in the system's settings since, and nothing
  // tells the app.
  if (phoneSync.here) void phoneSync.load()
  else void screentime.refreshStatus()
  // The vault's half comes with the app's first load; opened straight from
  // Settings, before the app ever was, it is loaded here.
  if (!screentime.loaded) void screentime.start()

  const status = $derived(screentime.status)
  const settings = $derived(screentime.settings)

  const BACKENDS: Record<string, string> = {
    gnome: 'a small GNOME extension',
    kde: 'a KDE Plasma script',
    wlroots: 'your window manager’s list of windows',
    x11: 'your window manager',
    windows: 'Windows itself',
    macos: 'macOS itself',
  }

  const KEEP: { days: number; label: string }[] = [
    { days: 0, label: 'Forever' },
    { days: 365, label: '1 year' },
    { days: 183, label: '6 months' },
    { days: 90, label: '90 days' },
    { days: 30, label: '30 days' },
  ]

  type Span = 'hour' | 'today' | 'all'
  const SPANS: { id: Span; label: string; words: string }[] = [
    { id: 'hour', label: 'The last hour', words: 'the last hour' },
    { id: 'today', label: 'Today', words: 'today' },
    { id: 'all', label: 'Everything', words: 'everything' },
  ]

  // ── this computer ─────────────────────────────────────────────────

  let installing = $state(false)
  async function install() {
    installing = true
    try {
      await screentime.installGnomeExtension()
    } finally {
      installing = false
    }
  }

  function renameDevice(input: HTMLInputElement) {
    const next = input.value.trim()
    if (!status) return
    if (next === '' || next === status.device) {
      input.value = status.device
      return
    }
    void screentime.setDevice(next)
  }

  // ── this phone ────────────────────────────────────────────────────

  const ps = $derived(phoneSync.status)
  const ios = $derived(ps?.platform === 'ios')

  /** Each thing the system may still have to allow: what the phone's own
   *  settings call it, what it is for, and what the button says -- "Open
   *  settings" where Android sends the person to a page of its settings,
   *  "Allow" where the system asks there and then. */
  const PERMISSIONS: Record<PhonePermission, { name: string; why: string; go: string }> = {
    usageAccess: {
      name: 'Usage access',
      why: 'Lets Jatayu see which app is in front.',
      go: 'Open settings',
    },
    overlay: {
      name: 'Display over other apps',
      why: 'Lets Jatayu cover an app when its time is up.',
      go: 'Open settings',
    },
    notifications: {
      name: 'Notifications',
      why: 'Shows a notification that keeps the focus guard running.',
      go: 'Allow',
    },
    battery: {
      name: 'Battery use',
      why: 'Optional. Stops battery saver from turning off the focus guard.',
      go: 'Open settings',
    },
    familyControls: {
      name: 'Screen Time access',
      why: `Lets Jatayu see app usage and enforce limits on this ${handheld()}.`,
      go: 'Allow',
    },
    health: {
      name: 'Health data',
      why: 'Lets Jatayu read your health data for the Health app.',
      go: 'Allow',
    },
    healthMedications: {
      name: 'Apple Health medications',
      why: 'Lets Jatayu read the medications you choose to share with it.',
      go: 'Allow',
    },
  }

  /** What app usage needs from the system on this kind of phone. */
  const usageNeed = $derived<PhonePermission>(ios ? 'familyControls' : 'usageAccess')
  /** Still missing, under the switch that needs it. Usage and the guard are
   *  on different tabs, so each lists all it needs, though the two share
   *  usage access (and on an iPhone, Screen Time access). Battery is never
   *  among them: the guard runs without it, so it is offered on its own,
   *  below (`batteryOffer`). */
  const usageNeeds = $derived<PhonePermission[]>(
    ps?.usage.enabled && !ps.usage.permitted ? [usageNeed] : [],
  )
  const guardNeeds = $derived<PhonePermission[]>(
    ps?.guard.enabled ? ps.guard.missing.filter((p) => p !== 'battery') : [],
  )
  /** Android's battery saving, switched off for the guard: a suggestion,
   *  not a need. The guard runs without it, but a phone quick to stop work
   *  in the background may stop the guard too. Offered only once the guard
   *  has what it does need, so it never reads as one of those. */
  const batteryOffer = $derived(
    !!ps && ps.guard.enabled && ps.guard.permitted && ps.guard.missing.includes('battery'),
  )
  /** Android 15 and later keep these two off for an app installed from a
   *  file until "restricted settings" are allowed for it. */
  function restricted(needs: PhonePermission[]): boolean {
    return !ios && needs.some((p) => p === 'usageAccess' || p === 'overlay')
  }
  /** When the phone last synced anything Screen time uses: its usage, or
   *  the limits handed to its guard. */
  const lastSent = $derived(
    [ps?.usage.lastAt, ps?.guard.lastAt]
      .filter((at): at is string => !!at)
      .sort()
      .at(-1),
  )
  const sends = $derived(!!ps && (ps.usage.enabled || ps.guard.enabled))

  /** What the guard is doing, in a sentence, and whether that is all well. */
  const guardState = $derived.by((): { words: string; good: boolean } | null => {
    if (!ps?.guard.enabled) return null
    const g = ps.guard
    // `permitted`, not an empty `missing`: the list holds battery too, which
    // the guard runs without.
    if (!g.permitted) {
      return { words: 'Not on yet. Allow what’s listed above.', good: false }
    }
    if (!g.running) return { words: 'Not running.', good: false }
    if (g.limits === 0) {
      return {
        words: ios
          ? 'On. Choose apps for a limit under Limits.'
          : 'On. Add apps to a limit under Limits.',
        good: false,
      }
    }
    return { words: `Enforcing ${plural(g.limits, 'limit')} on this phone.`, good: true }
  })

  /** Empty is allowed: the phone's own name, as the shell then files it. */
  function renamePhone(input: HTMLInputElement) {
    if (!ps) return
    const next = input.value.trim()
    if (next === ps.device) {
      input.value = ps.device
      return
    }
    void phoneSync.setDevice(next).then(() => {
      input.value = phoneSync.status?.device ?? next
    })
  }

  // ── for this vault ────────────────────────────────────────────────

  function save(patch: Partial<ScreenTimeSettings>) {
    if (!settings) return
    return screentime.saveSettings({ ...$state.snapshot(settings), ...patch })
  }

  function saveBrowsers(input: HTMLInputElement) {
    if (!settings) return
    const list = input.value
      .split(',')
      .map((s) => s.trim())
      .filter(Boolean)
    input.value = list.join(', ')
    if (list.join('\u0000') !== settings.browsers.join('\u0000')) void save({ browsers: list })
  }

  const keepOptions = $derived(
    settings && !KEEP.some((k) => k.days === settings.titleDays)
      ? [...KEEP, { days: settings.titleDays, label: `${settings.titleDays} days` }]
      : KEEP,
  )

  let span = $state<Span>('hour')
  function deleteSpan() {
    const now = new Date()
    const to = new Date(now.getTime() + 60_000).toISOString()
    const from =
      span === 'hour'
        ? new Date(now.getTime() - 3_600_000).toISOString()
        : span === 'today'
          ? startOfDay(todayIso()).toISOString()
          : new Date(0).toISOString()
    const words = SPANS.find((s) => s.id === span)?.words ?? span
    screentime.deleteRange(from, to, words)
  }

  function blurOnEnter(e: KeyboardEvent & { currentTarget: HTMLInputElement }) {
    if (e.key === 'Enter') e.currentTarget.blur()
  }
</script>

{#snippet need(kind: PhonePermission)}
  {@const p = PERMISSIONS[kind]}
  <SettingRow label={p.name} hint={p.why} child>
    <!-- Named for the permission as well, so a screen reader can tell the
         buttons apart; the words shown come first, as they must. -->
    <button
      type="button"
      class="btn btn-outline"
      aria-label="{p.go}: {p.name}"
      disabled={phoneSync.busy}
      onclick={() => void phoneSync.permission(kind)}>{p.go}</button
    >
  </SettingRow>
{/snippet}

{#snippet restrictedNote()}
  <p class="set-pad">
    Installed from a file? Android 15 and later keep usage access and display over other apps off
    until you open Settings → Apps → Jatayu → ⋮ → Allow restricted settings.
  </p>
{/snippet}

<!-- Both halves of the phone wait on the same answer from it. -->
{#snippet asking()}
  {#if phoneSync.error}
    <p class="set-pad set-problem" role="alert">{phoneSync.error}</p>
    <div class="set-pad">
      <button
        type="button"
        class="btn btn-outline"
        disabled={phoneSync.busy}
        onclick={() => void phoneSync.load()}>Try again</button
      >
    </div>
  {:else}
    <div class="set-pad"><Loading label="Asking this phone…" /></div>
  {/if}
{/snippet}

<SubTabs {tabs} bind:value={picked} label="Screen time" />

{#if sub === 'tracking'}
  {#if phoneSync.here}
    <SettingsSection title="This phone">
      {#if !ps}
        {@render asking()}
      {:else}
        {#if ps.note}<p class="set-pad">{ps.note}</p>{/if}

        <SwitchRow
          label="Record this phone’s app usage"
          hint={!ps.usage.available && ios
            ? 'Needs iOS 26.4 or later, and a version of Jatayu that can read app usage.'
            : !ps.usage.available
              ? 'This phone can’t share app usage.'
              : app.vaultOnThisPhone
                ? ios
                  ? 'Shown in Screen time.'
                  : 'Keeps which apps you use, and for how long, in your vault.'
                : ios
                  ? 'Sent to your computer and shown in Screen time.'
                  : 'Sends which apps you use, and for how long, to your computer.'}
          info={!ps.usage.available
            ? undefined
            : ios
              ? 'Screen Time’s record of the apps you used, hour by hour. iOS shares it only after you allow Jatayu to read it.'
              : 'Android keeps about ten days of app usage, so days when Jatayu was closed are sent the next time you open it.'}
          checked={ps.usage.enabled}
          disabled={!ps.usage.available || phoneSync.busy}
          onchange={(on: boolean) => phoneSync.enable('usage', on)}
        />
        {#each usageNeeds as kind (kind)}{@render need(kind)}{/each}
        {#if restricted(usageNeeds)}{@render restrictedNote()}{/if}

        <SettingRow
          label="Name"
          for="st-phone-name"
          hint="Shown in Screen time. Leave empty to use the phone’s name."
          stack
        >
          <input
            id="st-phone-name"
            class="field"
            value={ps.device}
            placeholder={handheld()}
            maxlength="100"
            spellcheck="false"
            autocomplete="off"
            autocapitalize="off"
            enterkeyhint="done"
            onblur={(e) => renamePhone(e.currentTarget)}
            onkeydown={blurOnEnter}
          />
        </SettingRow>

        <SettingRow
          label="Sync"
          hint={lastSent
            ? `Last synced ${relativeTime(lastSent)}.`
            : sends
              ? 'Not synced yet.'
              : 'Turn on app usage or the focus guard to sync.'}
          info={ios
            ? 'Jatayu syncs when you open it, and every ten minutes while it’s open.'
            : 'Jatayu syncs when you open it and every ten minutes while open, or in the background with the focus guard on. After a swipe away or restart, open it again to sync. Limits still apply.'}
        >
          <button
            type="button"
            class="btn btn-outline"
            disabled={phoneSync.busy || !sends}
            onclick={() => void phoneSync.sync()}
          >
            <Icon name="refresh" size={14} />
            {phoneSync.syncing ? 'Syncing…' : 'Sync now'}
          </button>
        </SettingRow>
        {#if ps.usage.lastError}
          <p class="set-pad set-problem">App usage: {ps.usage.lastError}</p>
        {/if}
        {#if ps.guard.lastError}
          <p class="set-pad set-problem">Focus guard: {ps.guard.lastError}</p>
        {/if}
        {#if phoneSync.error}
          <p class="set-pad set-problem" role="alert">{phoneSync.error}</p>
        {/if}
      {/if}
    </SettingsSection>
  {:else}
    <SettingsSection title="This computer">
      {#if !status}
        {#if screentime.statusError}
          <!-- The ask failed: this device has no recorder to ask (a phone, or a
               browser over web access), which is an answer, not a wait. -->
          <p class="set-pad">
            This device doesn’t record screen time. Set up recording on your computer.
          </p>
        {:else}
          <div class="set-pad"><Loading label="Asking this computer…" /></div>
        {/if}
      {:else}
        <SwitchRow
          label="Record this computer’s screen time"
          hint={settings?.keepTitles === false
            ? 'Keeps the apps you use and for how long, in your vault.'
            : 'Keeps the apps you use, their window titles and for how long, in your vault.'}
          info="Background windows, a locked screen and time away aren’t counted. Nothing is recorded while Screen time is switched off in Settings → General. Nothing is blocked unless you set a limit."
          checked={status.tracking}
          onchange={(on: boolean) => screentime.setTracking(on)}
        />
        {#if status.tracking && settings?.keepTitles !== false && status.titlesNeedPermission}
          <ActionRow
            label="Window titles"
            hint="Your Mac hides them until you allow Screen Recording. Then quit and reopen Jatayu."
            button="Allow"
            onclick={() => screentime.allowTitles()}
          />
        {/if}

        <SettingRow label="Name" for="st-name" hint="Shown next to your other devices." stack>
          <input
            id="st-name"
            class="field"
            value={status.device}
            placeholder="laptop"
            spellcheck="false"
            autocomplete="off"
            onblur={(e) => renameDevice(e.currentTarget)}
            onkeydown={blurOnEnter}
          />
        </SettingRow>

        <SettingRow
          label="How it records"
          hint="{status.backend === 'unsupported'
            ? 'Jatayu can’t record on this desktop yet.'
            : `Through ${BACKENDS[status.backend] ?? status.backend}.`}{status.note
            ? ` ${status.note}`
            : ''}"
        />

        {#if status.extension}
          {@const ext = status.extension}
          <SettingRow
            label="GNOME extension"
            hint={!ext.installed
              ? 'Not installed. GNOME needs it to see which app you’re using.'
              : ext.active
                ? undefined
                : ext.needsLogin
                  ? 'Installed. Log out and back in to finish.'
                  : !ext.enabled
                    ? 'Installed but turned off.'
                    : 'On, but nothing received for two minutes.'}
            info={ext.installed
              ? undefined
              : 'It tells Jatayu which app you’re using, and lets Jatayu put its windows back where they were.'}
          >
            {#if !ext.installed}
              <button
                type="button"
                class="btn btn-outline"
                disabled={installing}
                onclick={() => void install()}
              >
                {installing ? 'Installing…' : 'Install the GNOME extension'}
              </button>
            {:else if ext.active}
              <span class="set-value working"><Icon name="tick" size={14} /> Working</span>
            {:else if !ext.needsLogin && !ext.enabled}
              <button
                type="button"
                class="btn btn-outline"
                disabled={installing}
                onclick={() => void install()}
              >
                {installing ? 'Turning it on…' : 'Turn it on'}
              </button>
            {/if}
          </SettingRow>
        {/if}

        {#if status.lastSent}
          <p class="set-pad">
            Last recorded {relativeTime(status.lastSent)}.
          </p>
        {/if}
        {#if status.lastError}
          <p class="set-pad set-problem">Couldn’t save screen time: {status.lastError}</p>
        {/if}
      {/if}
    </SettingsSection>

    {#if status}
      {@const clients = status.clients.filter((c) => c.collector !== 'gnome')}
      <SettingsSection
        title="Browsers"
        info="With the extension, each website counts separately. Only the tab you’re viewing counts."
      >
        {#if clients.length > 0}
          <ul class="set-list" aria-label="Connected browsers">
            {#each clients as c (c.collector)}
              <li>
                <Icon name="globe" size={14} />
                <span class="set-item client">{c.collector}</span>
                <span class="set-value">last seen {relativeTime(c.lastSeen)}</span>
              </li>
            {/each}
          </ul>
        {:else}
          <p class="set-pad set-empty">None connected yet.</p>
        {/if}
        {#if !status.listening}
          <p class="set-pad">Browser extensions can’t connect right now. Restart Jatayu.</p>
        {/if}
        <LinkRow
          label="Browser extension"
          hint="Connect a browser and choose what it may do."
          tab="connections"
          part="browser"
        />
      </SettingsSection>
    {/if}
  {/if}

  <SettingsSection title="For all devices">
    {#if !settings}
      <div class="set-pad"><Loading /></div>
    {:else}
      <NumberRow
        label="Count as away after"
        hint="Minutes without typing or mouse. Video in the front tab still counts."
        value={settings.idleMinutes}
        min={1}
        max={60}
        unit="min"
        onchange={(n: number | null) => {
          if (n !== null && n !== settings.idleMinutes) return save({ idleMinutes: n })
        }}
      />
      <Advanced>
        <SettingRow
          label="Other browsers"
          for="st-browsers"
          hint="App IDs of other browsers, separated by commas."
          info="Common browsers are already known. Time in a browser is split by website when its extension is connected."
          stack
        >
          <input
            id="st-browsers"
            class="field"
            value={settings.browsers.join(', ')}
            placeholder="e.g. vivaldi, librewolf"
            spellcheck="false"
            autocomplete="off"
            onblur={(e) => saveBrowsers(e.currentTarget)}
            onkeydown={blurOnEnter}
          />
        </SettingRow>
        {#if status?.listening}
          <p class="set-pad">Browser extensions send to <code>{status.listening}</code>.</p>
        {/if}
      </Advanced>
    {/if}
  </SettingsSection>
{:else if sub === 'limits'}
  {#if phoneSync.here}
    <SettingsSection title="Focus guard">
      {#if !ps}
        {@render asking()}
      {:else}
        <SwitchRow
          label="Focus guard"
          hint={!ps.guard.available && ios
            ? 'Needs iOS 16 or later, and a version of Jatayu that can limit apps.'
            : !ps.guard.available
              ? 'This phone can’t enforce limits.'
              : ios
                ? 'Blocks the apps in a limit, even when Jatayu is closed. No session limits.'
                : 'Covers an app when its time is up, and says when it reopens.'}
          info={!ps.guard.available
            ? undefined
            : ios
              ? 'Choose apps for each limit below with Screen Time’s picker. Session limits don’t work on iPhone.'
              : 'It covers the apps in your limits below. Websites need the browser extension.'}
          checked={ps.guard.enabled}
          disabled={!ps.guard.available || phoneSync.busy}
          onchange={(on: boolean) => phoneSync.enable('guard', on)}
        />
        {#each guardNeeds as kind (kind)}{@render need(kind)}{/each}
        {#if restricted(guardNeeds)}{@render restrictedNote()}{/if}
        {#if guardState}
          <p class="set-pad state" class:good={guardState.good}>
            <Icon name={guardState.good ? 'tick' : 'info'} size={14} />
            {guardState.words}
          </p>
        {/if}
        {#if batteryOffer}{@render need('battery')}{/if}
        {#if ps.guard.lastError}
          <p class="set-pad set-problem">Focus guard: {ps.guard.lastError}</p>
        {/if}
        {#if phoneSync.error}
          <p class="set-pad set-problem" role="alert">{phoneSync.error}</p>
        {/if}
      {/if}
    </SettingsSection>
  {/if}

  {#if !settings}
    <Loading />
  {:else}
    <SiteLimitsEditor />
  {/if}
{:else if !settings}
  <Loading />
{:else}
  <SettingsSection title="Window titles">
    <SwitchRow
      label="Keep window titles"
      hint="Show page and document titles on the timeline. Off keeps only the app or site."
      checked={settings.keepTitles}
      onchange={(on: boolean) => save({ keepTitles: on })}
    />
    <ChoiceRow
      label="Keep titles for"
      hint="Older titles are deleted. Times are always kept."
      info="Times stay so reports and goals keep their history."
      value={settings.titleDays}
      options={keepOptions.map((k) => ({ value: k.days, label: k.label }))}
      onchange={(days: number) => save({ titleDays: days })}
    />
  </SettingsSection>

  <SettingsSection title="Delete screen time">
    <ChoiceRow
      label="What to delete"
      value={span}
      options={SPANS.map((s) => ({ value: s.id, label: s.label }))}
      onchange={(next: Span) => (span = next)}
    />
    <!-- `deleteRange` asks before it deletes anything. -->
    <SettingRow
      label="Delete screen time"
      hint="Deletes what was recorded in that period, on every device."
    >
      <button type="button" class="btn btn-outline btn-ghost-danger" onclick={deleteSpan}>
        Delete…
      </button>
    </SettingRow>
  </SettingsSection>
{/if}

<style>
  .working {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
  }
  .client {
    text-transform: capitalize;
  }
  code {
    font-size: var(--text-xs);
    overflow-wrap: anywhere;
    user-select: text;
  }
  .state {
    display: flex;
    align-items: baseline;
    gap: var(--sp-2);
  }
  .state :global(svg) {
    flex: none;
    translate: 0 2px;
  }
  .state.good {
    color: var(--fg);
    font-weight: 500;
  }
</style>

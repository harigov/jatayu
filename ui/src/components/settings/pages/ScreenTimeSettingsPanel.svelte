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
  import { plural, relativeTime } from '../../../lib/format'
  import { startOfDay, todayIso } from '../../../lib/time'
  import { settingsParts } from '../../../lib/settings/settings-map'
  import { takesPart } from '../../../lib/settings/settings-part.svelte'
  import { shownTab } from '../../../lib/ui/subtabs'
  import type { PhonePermission, ScreenTimeSettings } from '../../../lib/types'
  import Icon from '../../ui/Icon.svelte'
  import Loading from '../../ui/Loading.svelte'
  import SiteLimitsEditor from '../parts/SiteLimitsEditor.svelte'
  import SubTabs from '../../ui/SubTabs.svelte'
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
    gnome: 'GNOME Shell, through a small extension that runs inside the desktop',
    kde: 'KDE Plasma, through a KWin script',
    wlroots: 'the Wayland compositor’s list of windows (Sway, Hyprland, river and others)',
    x11: 'the X11 window manager’s active window',
    windows: 'Windows’ foreground window',
    macos: 'macOS’s frontmost app',
    unsupported: 'nothing yet: this desktop is not one Jatayu can watch',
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
      why: 'Lets the guard cover an app that is out of time.',
      go: 'Open settings',
    },
    notifications: {
      name: 'Notifications',
      why: 'For the guard’s ongoing notice, which keeps it running.',
      go: 'Allow',
    },
    battery: {
      name: 'Battery use',
      why: 'Optional: leaves the guard out of battery saving, so Android does not stop it.',
      go: 'Open settings',
    },
    familyControls: {
      name: 'Screen Time access',
      why: 'Lets Screen Time share your app usage with Jatayu and keep your limits on this iPhone.',
      go: 'Allow',
    },
    health: {
      name: 'Health data',
      why: 'Lets Jatayu read what it sends to the Health app.',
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
      return { words: 'Not on yet: it needs what is listed above.', good: false }
    }
    if (!g.running) return { words: 'Not running.', good: false }
    if (g.limits === 0) {
      return {
        words: ios
          ? 'On, but no limit has apps chosen on this iPhone yet. Choose them under Limits.'
          : 'On, but no limit names an app yet. Add apps under Limits.',
        good: false,
      }
    }
    return { words: `Keeping ${plural(g.limits, 'limit')} on this phone.`, good: true }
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
    Installed Jatayu from a file rather than a store? Android 15 and later keep usage access and
    display over other apps switched off for it until you allow restricted settings: open Settings →
    Apps → Jatayu, tap ⋮ at the top, and choose Allow restricted settings.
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
            ? 'Needs iOS 26.4 or later, and a build of Jatayu allowed to read app usage.'
            : !ps.usage.available
              ? 'This phone cannot share its app usage.'
              : ios
                ? 'Sent to Screen time on the computer that holds your vault.'
                : 'Which apps and for how long, sent to the computer that holds your vault.'}
          info={!ps.usage.available
            ? undefined
            : ios
              ? 'Screen Time’s record of the apps you used, hour by hour. iOS shares it only once you allow Jatayu to read it.'
              : 'Which app is in front and for how long. Android keeps about ten days of it, so a day with Jatayu closed is sent the next time it opens.'}
          checked={ps.usage.enabled}
          disabled={!ps.usage.available || phoneSync.busy}
          onchange={(on: boolean) => phoneSync.enable('usage', on)}
        />
        {#each usageNeeds as kind (kind)}{@render need(kind)}{/each}
        {#if restricted(usageNeeds)}{@render restrictedNote()}{/if}

        <SettingRow
          label="Called"
          for="st-phone-name"
          hint="This phone’s name in reports. Left empty, the phone’s own name."
          stack
        >
          <input
            id="st-phone-name"
            class="field"
            value={ps.device}
            placeholder={ios ? 'iPhone' : 'phone'}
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
              : 'Nothing is synced until app usage or the focus guard is on.'}
          info={ios
            ? 'Jatayu syncs when it opens, when it comes back to the front, and every ten minutes while it is open.'
            : 'Jatayu syncs when opened or brought to the front, and every ten minutes while open; with the focus guard on, also behind other apps. Swiped away or restarted, it syncs nothing until opened again, though limits are kept.'}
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
            This device doesn’t record screen time. Recording is set up on the computer that holds
            your vault.
          </p>
        {:else}
          <div class="set-pad"><Loading label="Asking this computer…" /></div>
        {/if}
      {:else}
        <SwitchRow
          label="Record this computer’s screen time"
          hint="The app or website in front, only while you use it. Nothing is blocked by it."
          info="Not a window behind another, not while the screen is locked, and not after a few minutes with no input. A website is blocked only if you set a limit for it."
          checked={status.tracking}
          onchange={(on: boolean) => screentime.setTracking(on)}
        />

        <SettingRow
          label="Called"
          for="st-name"
          hint="This computer’s name in reports, beside your other devices."
          stack
        >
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
          label="How it watches"
          hint="Through {BACKENDS[status.backend] ?? status.backend}.{status.note
            ? ` ${status.note}`
            : ''}"
        />

        {#if status.extension}
          {@const ext = status.extension}
          <SettingRow
            label="GNOME extension"
            hint={!ext.installed
              ? 'Not installed. GNOME shows the window in front only to an extension.'
              : ext.active
                ? undefined
                : ext.needsLogin
                  ? 'Installed. Log out and back in to start it.'
                  : !ext.enabled
                    ? 'Installed but switched off.'
                    : 'Installed and switched on, but not heard from in the last two minutes.'}
            info={ext.installed
              ? undefined
              : 'A small extension inside the desktop does the watching and sends it here. It also lets Jatayu put its windows back where they were each time it starts.'}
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
            This computer’s own time last reached the vault {relativeTime(status.lastSent)}.
          </p>
        {/if}
        {#if status.lastError}
          <p class="set-pad set-problem">Could not send: {status.lastError}</p>
        {/if}
      {/if}
    </SettingsSection>

    {#if status}
      {@const clients = status.clients.filter((c) => c.collector !== 'gnome')}
      <SettingsSection
        title="Browsers"
        info="A browser extension counts each website as its own app, but only the tab in front, in the browser window in front."
      >
        {#if clients.length > 0}
          <ul class="set-list" aria-label="Connected browsers">
            {#each clients as c (c.collector)}
              <li>
                <Icon name="globe" size={14} />
                <span class="set-item client">{c.collector}</span>
                <span class="set-value">heard from {relativeTime(c.lastSeen)}</span>
              </li>
            {/each}
          </ul>
        {:else}
          <p class="set-pad set-empty">None connected yet.</p>
        {/if}
        <p class="set-pad">
          {#if status.listening}
            Extensions send to <code>{status.listening}</code>.
          {:else}
            Not listening for extensions just now.
          {/if}
        </p>
        <LinkRow
          label="Browser extension"
          hint="Connect a browser and choose what it may do."
          tab="connections"
          part="browser"
        />
      </SettingsSection>
    {/if}
  {/if}

  <SettingsSection title="For this vault">
    {#if !settings}
      <div class="set-pad"><Loading /></div>
    {:else}
      <NumberRow
        label="Stop counting after"
        hint="Minutes with no input. A video playing in the front tab still counts."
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
          label="Also browsers"
          for="st-browsers"
          hint="App ids that are web browsers too, separated by commas."
          info="Beyond the ones already known. Their time is split by the sites the browser extension reports."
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
            ? 'Needs iOS 16 or later, and a build of Jatayu with its Screen Time extensions.'
            : !ps.guard.available
              ? 'This phone cannot keep your limits.'
              : ios
                ? 'Shields the apps chosen for a limit, even while Jatayu is closed. No sessions.'
                : 'Covers an app that is out of time, saying why and when it opens again.'}
          info={!ps.guard.available
            ? undefined
            : ios
              ? 'Choose the apps for each limit below, with Screen Time’s own picker. Sessions are not kept on an iPhone.'
              : 'It covers the apps your limits name, below. Websites are left to the browser extension.'}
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
      hint="A page’s or document’s title, on the timeline. Off keeps only the app or site."
      checked={settings.keepTitles}
      onchange={(on: boolean) => save({ keepTitles: on })}
    />
    <ChoiceRow
      label="Keep titles for"
      hint="Older titles are cleared. The time itself is always kept."
      info="So reports and goals keep their history."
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
      hint="Everything recorded in that stretch, on every device."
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
    font-weight: 550;
  }
</style>

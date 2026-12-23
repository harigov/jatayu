<script lang="ts">
  // Limits: the list, an on/off switch for each, and the form that makes or
  // changes one. Every change goes to the vault with the whole list, and
  // what is shown is what the vault hands back -- a limit it refuses is
  // shown with its reason and the list stays as it was.
  //
  // A limit names websites, which the browser extension keeps to, and apps,
  // which the phone app keeps to on Android. Apps are chosen from those
  // Screen time has seen -- a phone's first -- or typed as an id. On an
  // iPhone each limit also covers what is chosen for it there, with Apple's
  // own picker ("Choose on this iPhone…"): iOS hands back tokens only that
  // iPhone can read, so the choice stays on it and the list says only how
  // much was chosen. See docs/plans/phone.md.
  import { untrack } from 'svelte'
  import { phoneSync } from '../lib/phonesync.svelte'
  import { screentime } from '../lib/screentime.svelte'
  import {
    MAX_APPS,
    WEEKDAYS,
    appChoices,
    appName,
    blankDraft,
    cleanApp,
    draftOf,
    limitOf,
    limitSummary,
    limitTitle,
    matchApps,
    namesNothing,
    parseApps,
    type LimitDraft,
    type LimitKind,
  } from '../lib/site-limits'
  import type { ScreenItem, SiteLimit } from '../lib/types'
  import Icon from './Icon.svelte'
  import ChoiceRow from './settings/ChoiceRow.svelte'
  import SettingRow from './settings/SettingRow.svelte'
  import SettingsSection from './settings/SettingsSection.svelte'
  import SwitchRow from './settings/SwitchRow.svelte'
  import TextRow from './settings/TextRow.svelte'

  const limits = $derived<SiteLimit[]>(screentime.settings?.limits ?? [])

  const KINDS: { id: LimitKind; label: string; help: string }[] = [
    {
      id: 'minutes',
      label: 'Minutes a day',
      help: 'Its sites and apps close for the day once the time is used.',
    },
    {
      id: 'sessions',
      label: 'Sessions',
      help: 'Its sites and apps open only when you start a session on purpose, for a set time.',
    },
    {
      id: 'block',
      label: 'Block',
      help: 'Its sites and apps stay closed while the limit is in force.',
    },
  ]

  let draft = $state<LimitDraft | null>(null)
  let isNew = $state(false)
  let saving = $state(false)
  let problem = $state<string | null>(null)
  let listProblem = $state<string | null>(null)
  let confirming = $state<string | null>(null)
  /** The limit a change is on its way for: the list's buttons wait. */
  let working = $state<string | null>(null)

  // ── the apps a limit can name ─────────────────────────────────────

  /** The apps the phones reported lately, most used first. */
  let phoneItems = $state<ScreenItem[]>([])
  let choicesAsked = false
  /** What is typed in the Apps field's box. */
  let appQuery = $state('')
  let appProblem = $state<string | null>(null)

  const choices = $derived(appChoices(screentime.apps, phoneItems))
  const offered = $derived(draft ? matchApps(choices, appQuery, draft.apps) : [])
  /** The box's text as an app id, offered to add as it stands: when it is
   *  one, not chosen yet, not among the apps listed, and either looks like
   *  a package (`com.example.app`) or matches nothing Screen time has seen
   *  -- a single word is far likelier a search than an id. */
  const typedId = $derived.by(() => {
    const id = cleanApp(appQuery)
    if (!draft || id === null || draft.apps.includes(id)) return null
    if (offered.some((c) => c.id === id)) return null
    return id.includes('.') || offered.length === 0 ? id : null
  })
  const nameOf = (id: string): string => appName(id, choices)

  /** On an iPhone: each limit's own choice there, and the button to make it. */
  const iphone = $derived(phoneSync.status?.platform === 'ios')

  /** Read what the Apps field offers, once: the first time the form opens,
   *  or as soon as a limit in the list names an app, which the list shows
   *  by name. */
  function loadChoices() {
    if (choicesAsked) return
    choicesAsked = true
    void screentime.ensureLabels()
    void screentime.phoneApps().then((items) => (phoneItems = items))
  }

  $effect(() => {
    if (limits.some((l) => (l.apps?.length ?? 0) > 0)) untrack(loadChoices)
  })

  function addApps(ids: string[]) {
    if (!draft) return
    const next = [...draft.apps]
    for (const id of ids) if (!next.includes(id)) next.push(id)
    if (next.length > MAX_APPS) {
      appProblem = `A limit names at most ${MAX_APPS} apps.`
      return
    }
    draft.apps = next
    appQuery = ''
    appProblem = null
  }

  function removeApp(id: string) {
    if (!draft) return
    draft.apps = draft.apps.filter((a) => a !== id)
    appProblem = null
  }

  /**
   * Enter in the box: the app whose name or id is exactly what was typed;
   * else the id as typed, when the box offers it as one (`typedId`); else
   * the first one listed under the box; else what was typed, as ids --
   * several at once when pasted with commas or spaces between them.
   * Something that is not an app id is said so, and left in the box to
   * mend.
   *
   * The typed id comes before the first listed: `com.whatsapp` typed in
   * full, with only WhatsApp Business (`com.whatsapp.w4b`) seen so far,
   * means WhatsApp -- the business app listed above it would leave the
   * one meant uncovered. A partial id typed and Entered is added as it
   * stands, and its chip shows the id, so the slip is seen.
   */
  function addFromBox() {
    const typed = appQuery.trim()
    if (!typed) return
    const lower = typed.toLowerCase()
    const exact = offered.find((c) => c.name.toLowerCase() === lower || c.id === lower)
    const listed = exact ?? (typedId ? null : offered[0])
    if (listed) {
      addApps([listed.id])
      return
    }
    if (typedId) {
      addApps([typedId])
      return
    }
    const { apps, bad } = parseApps(typed)
    if (bad.length > 0) {
      appProblem = `“${bad[0]}” is not an app id such as com.instagram.android.`
      return
    }
    addApps(apps)
  }

  // ── the list and the form ─────────────────────────────────────────

  function open(next: LimitDraft, fresh: boolean) {
    draft = next
    isNew = fresh
    problem = null
    appQuery = ''
    appProblem = null
    loadChoices()
  }

  function add() {
    open(blankDraft(), true)
  }

  function edit(limit: SiteLimit) {
    open(draftOf(limit), false)
  }

  function cancel() {
    draft = null
    problem = null
  }

  /** A phone keeping to the limits has the new ones at once rather than at
   *  its next sync, ten minutes off. */
  function handOver() {
    if (phoneSync.status?.guard.enabled) void phoneSync.sync()
  }

  function toggleDay(n: number) {
    if (!draft) return
    draft.days = draft.days.includes(n) ? draft.days.filter((d) => d !== n) : [...draft.days, n]
  }

  async function submit(e: SubmitEvent) {
    e.preventDefault()
    if (!draft || saving) return
    const made = limitOf(draft)
    const next = isNew ? [...limits, made] : limits.map((l) => (l.id === made.id ? made : l))
    saving = true
    problem = null
    try {
      const refused = await screentime.saveLimits(next)
      if (refused) {
        problem = refused
      } else {
        draft = null
        handOver()
      }
    } finally {
      saving = false
    }
  }

  async function change(id: string, next: SiteLimit[]) {
    working = id
    listProblem = null
    try {
      listProblem = await screentime.saveLimits(next)
      if (!listProblem) handOver()
    } finally {
      working = null
    }
  }

  /** iPhone: Apple's picker for one saved limit. What was chosen comes back
   *  in words, in the phone's status. */
  async function choose(limit: SiteLimit) {
    working = limit.id
    listProblem = null
    try {
      await phoneSync.pickApps(limit.id, limit.name)
      if (phoneSync.error) listProblem = phoneSync.error
    } finally {
      working = null
    }
  }

  /** The box is put back to what the vault says once it has answered: a
   *  switch must not say a limit is on when the vault refused it. */
  async function toggle(limit: SiteLimit, box: HTMLInputElement) {
    const enabled = box.checked
    await change(
      limit.id,
      limits.map((l) => (l.id === limit.id ? { ...l, enabled } : l)),
    )
    box.checked = limits.find((l) => l.id === limit.id)?.enabled ?? false
  }

  function remove(limit: SiteLimit) {
    confirming = null
    void change(
      limit.id,
      limits.filter((l) => l.id !== limit.id),
    )
  }
</script>

<SettingsSection
  title="Limits"
  note="Nothing is blocked unless a limit is set here."
  info="The browser extension keeps to a limit’s websites, counting each browser on its own. Jatayu keeps to its apps on Android with the focus guard on; on an iPhone, to the apps you choose for it there."
>
  {#if limits.length === 0 && !draft}
    <p class="set-pad set-empty">No limits yet.</p>
  {/if}

  {#if limits.length > 0}
    <ul class="set-list">
      {#each limits as limit (limit.id)}
        <li class="item" class:off={!limit.enabled}>
          <span class="words">
            <b>{limitTitle(limit, nameOf)}</b>
            <small>{limitSummary(limit, nameOf)}</small>
          </span>
          <span class="acts">
            {#if confirming === limit.id}
              <button
                type="button"
                class="btn btn-sm btn-outline btn-ghost-danger"
                onclick={() => remove(limit)}
              >
                Delete it
              </button>
              <button type="button" class="btn btn-sm" onclick={() => (confirming = null)}>
                Keep
              </button>
            {:else}
              <button
                type="button"
                class="btn btn-sm btn-outline"
                disabled={working !== null}
                aria-label="Edit {limitTitle(limit, nameOf)}"
                onclick={() => edit(limit)}>Edit</button
              >
              <button
                type="button"
                class="btn btn-sm btn-outline btn-ghost-danger"
                disabled={working !== null}
                aria-label="Delete {limitTitle(limit, nameOf)}"
                onclick={() => (confirming = limit.id)}>Delete</button
              >
            {/if}
          </span>
          <input
            class="switch"
            type="checkbox"
            role="switch"
            checked={limit.enabled}
            aria-label="{limitTitle(limit, nameOf)} is {limit.enabled ? 'on' : 'off'}"
            disabled={working !== null}
            onchange={(e) => void toggle(limit, e.currentTarget)}
          />
          {#if iphone}
            {@const chosen = phoneSync.status?.guard.picked[limit.id]}
            <span class="iphone">
              <small>
                {chosen ? `On this iPhone: ${chosen}` : 'Nothing chosen on this iPhone yet'}
              </small>
              <button
                type="button"
                class="btn btn-sm btn-outline"
                disabled={working !== null || phoneSync.busy}
                aria-label="Choose on this iPhone what {limitTitle(limit, nameOf)} covers"
                onclick={() => void choose(limit)}>Choose on this iPhone…</button
              >
            </span>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}

  {#if listProblem}<p class="set-pad set-problem" role="alert">{listProblem}</p>{/if}

  {#if draft}
    <form class="set-rows" onsubmit={(e) => void submit(e)}>
      <TextRow
        label="Name (optional)"
        value={draft.name}
        placeholder="Social"
        maxlength={60}
        oninput={(v: string) => {
          if (draft) draft.name = v
        }}
      />

      <TextRow
        label="Websites"
        hint="For the browser extension. One a line, or separated by commas."
        info="A pasted address is fine. Each website covers its own subdomains."
        value={draft.sites}
        lines={3}
        placeholder="youtube.com, reddit.com"
        oninput={(v: string) => {
          if (draft) draft.sites = v
        }}
      />

      <SettingRow
        label="Apps"
        labelId="limit-apps"
        hintId="limit-apps-hint"
        hint={iphone
          ? 'For Android phones. On this iPhone, choose apps once the limit is saved.'
          : 'For an Android phone with Jatayu’s focus guard on.'}
        info="Choose from the apps Screen time has seen, or type an app’s id, such as com.instagram.android."
        stack
      >
        <div class="apps">
          {#if draft.apps.length > 0}
            <ul class="chips" aria-labelledby="limit-apps">
              {#each draft.apps as id (id)}
                <li class="chip" title={id}>
                  <span class="chip-name">{nameOf(id)}</span>
                  <button
                    type="button"
                    class="chip-x"
                    aria-label="Take {nameOf(id)} off this limit"
                    onclick={() => removeApp(id)}
                  >
                    <Icon name="close" size={12} />
                  </button>
                </li>
              {/each}
            </ul>
          {/if}
          <input
            class="field"
            type="search"
            bind:value={appQuery}
            placeholder="Find an app, or type its id"
            aria-label="Find an app to add"
            aria-describedby="limit-apps-hint"
            spellcheck="false"
            autocomplete="off"
            autocapitalize="off"
            enterkeyhint="done"
            oninput={() => (appProblem = null)}
            onkeydown={(e) => {
              // Enter adds an app here; it must not send the form.
              if (e.key === 'Enter') {
                e.preventDefault()
                addFromBox()
              }
            }}
          />
          {#if offered.length > 0 || typedId}
            <ul class="found" aria-label="Apps to add">
              {#each offered as c (c.id)}
                <li>
                  <button type="button" class="found-row" onclick={() => addApps([c.id])}>
                    <Icon name="plus" size={14} />
                    <span class="found-words">
                      <b>{c.name}</b>
                      {#if c.name !== c.id}<small>{c.id}</small>{/if}
                    </span>
                    {#if c.phone}<span class="tag">Phone</span>{/if}
                  </button>
                </li>
              {/each}
              {#if typedId}
                {@const id = typedId}
                <li>
                  <button type="button" class="found-row" onclick={() => addApps([id])}>
                    <Icon name="plus" size={14} />
                    <span class="found-words">
                      <b>{id}</b>
                      <small>Add it as it is typed</small>
                    </span>
                  </button>
                </li>
              {/if}
            </ul>
          {/if}
          {#if appProblem}<p class="set-problem" role="alert">{appProblem}</p>{/if}
        </div>
      </SettingRow>

      {#if namesNothing(draft)}
        <p class="set-pad nothing">
          <Icon name="info" size={14} />
          <span>
            No websites or apps yet. As it stands it covers only apps you choose on an iPhone: the
            browser extension and an Android phone pass it by.
          </span>
        </p>
      {/if}

      <ChoiceRow
        label="Kind"
        hint={KINDS.find((k) => k.id === draft?.kind)?.help}
        value={draft.kind}
        options={KINDS.map((k) => ({ value: k.id, label: k.label }))}
        onchange={(kind: LimitKind) => {
          if (draft) draft.kind = kind
        }}
      />

      <!-- Bound boxes rather than `NumberRow`s: the form takes what is typed
           as it stands, and the vault says what is wrong with it. -->
      {#if draft.kind === 'minutes'}
        <SettingRow label="Allow" for="limit-daily">
          <input
            id="limit-daily"
            class="field set-number"
            type="number"
            min="1"
            max="1440"
            bind:value={draft.dailyMinutes}
          />
          <span class="set-unit">minutes a day</span>
        </SettingRow>
      {:else if draft.kind === 'sessions'}
        <SettingRow label="Each session lasts" for="limit-session">
          <input
            id="limit-session"
            class="field set-number"
            type="number"
            min="1"
            max="1440"
            bind:value={draft.sessionMinutes}
          />
          <span class="set-unit">minutes</span>
        </SettingRow>
        <SettingRow label="At most" for="limit-count">
          <input
            id="limit-count"
            class="field set-number"
            type="number"
            min="1"
            max="100"
            placeholder="any"
            bind:value={draft.sessionsPerDay}
          />
          <span class="set-unit">sessions a day</span>
        </SettingRow>
        <SettingRow label="With a break of" for="limit-break">
          <input
            id="limit-break"
            class="field set-number"
            type="number"
            min="0"
            max="1440"
            placeholder="none"
            bind:value={draft.cooldownMinutes}
          />
          <span class="set-unit">minutes between (optional)</span>
        </SettingRow>
        <SettingRow label="And no more than" for="limit-cap">
          <input
            id="limit-cap"
            class="field set-number"
            type="number"
            min="0"
            max="1440"
            placeholder="any"
            bind:value={draft.sessionDailyMinutes}
          />
          <span class="set-unit">minutes a day (optional)</span>
        </SettingRow>
      {/if}

      <SettingRow label="Days" labelId="limit-days" hint="None picked means every day.">
        <div class="days" role="group" aria-labelledby="limit-days">
          {#each WEEKDAYS as w (w.n)}
            <button
              type="button"
              class="btn btn-sm btn-outline day"
              class:on={draft.days.includes(w.n)}
              aria-pressed={draft.days.includes(w.n)}
              aria-label={w.long}
              onclick={() => toggleDay(w.n)}>{w.short}</button
            >
          {/each}
        </div>
      </SettingRow>

      <SwitchRow
        label="Only between certain hours"
        hint="Nothing is limited outside them. An end before the start runs past midnight."
        checked={draft.useWindow}
        onchange={(on: boolean) => {
          if (draft) draft.useWindow = on
        }}
      />
      {#if draft.useWindow}
        <SettingRow label="Hours" child>
          <input
            class="field time"
            type="time"
            bind:value={draft.windowStart}
            aria-label="From"
            required
          />
          <span class="set-unit">to</span>
          <input
            class="field time"
            type="time"
            bind:value={draft.windowEnd}
            aria-label="To"
            required
          />
        </SettingRow>
      {/if}

      {#if problem}<p class="set-pad set-problem" role="alert">{problem}</p>{/if}

      <div class="set-pad set-buttons end">
        <button type="button" class="btn btn-outline" disabled={saving} onclick={cancel}>
          Cancel
        </button>
        <button type="submit" class="btn btn-primary" disabled={saving}>
          {saving ? 'Saving…' : isNew ? 'Add limit' : 'Save limit'}
        </button>
      </div>
    </form>
  {:else}
    <div class="set-pad">
      <button type="button" class="btn btn-outline" onclick={add}>
        <Icon name="plus" size={14} /> Add a limit
      </button>
    </div>
  {/if}
</SettingsSection>

<style>
  .set-list > li.item {
    flex-wrap: wrap;
  }
  .item.off .words {
    opacity: 0.55;
  }
  .words {
    display: flex;
    flex: 1 1 10rem;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .words b {
    font-size: var(--text-base);
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  .words small {
    font-size: var(--text-sm);
    color: var(--fg-subtle);
    overflow-wrap: anywhere;
  }
  .acts {
    display: flex;
    flex: none;
    gap: var(--sp-2);
  }

  /* An iPhone's own choice for the limit: a line of its own under the rest
     of the row. */
  .iphone {
    display: flex;
    flex-basis: 100%;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
    min-width: 0;
  }
  .iphone small {
    font-size: var(--text-sm);
    color: var(--fg-subtle);
    overflow-wrap: anywhere;
  }

  .field.time {
    width: auto;
  }
  .days {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1);
  }
  .day.on {
    background: var(--bg-selected);
    border-color: var(--accent);
    color: var(--fg);
  }

  /* The Apps field: what is chosen as chips, the box under them, and what
     the box finds as rows a press adds. */
  .apps {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    min-width: 0;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    max-width: 100%;
    min-height: 26px;
    padding: 0 2px 0 var(--sp-2);
    border: 1px solid var(--border);
    border-radius: 99px;
    background: var(--bg);
    font-size: var(--text-sm);
    color: var(--fg);
  }
  .chip-name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .chip-x {
    flex: none;
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    color: var(--fg-subtle);
  }
  .chip-x:hover {
    background: var(--bg-sunken);
    color: var(--fg);
  }
  .found {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: var(--sp-1);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
    list-style: none;
  }
  .found-row {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    width: 100%;
    min-height: 32px;
    padding: var(--sp-1) var(--sp-2);
    border-radius: var(--radius-sm);
    color: var(--fg-subtle);
    text-align: left;
  }
  .found-row:hover {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .found-words {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  .found-words b {
    font-size: var(--text-sm);
    font-weight: 550;
    color: var(--fg);
    overflow-wrap: anywhere;
  }
  .found-words small {
    font-size: var(--text-xs);
    color: var(--fg-faint);
    overflow-wrap: anywhere;
  }
  .nothing {
    display: flex;
    align-items: baseline;
    gap: var(--sp-2);
  }
  .nothing :global(svg) {
    flex: none;
    translate: 0 2px;
  }

  /* A phone: the switch stays beside the name, and the buttons take the
     line under them. */
  :global([data-phone]) .acts {
    order: 1;
    flex-basis: 100%;
  }
  :global([data-phone]) .iphone {
    order: 2;
  }

  /* Finger-sized on a phone: a chip's remove button and the rows the box
     finds. */
  :global([data-phone]) .chip {
    min-height: 36px;
    padding-left: var(--sp-3);
  }
  :global([data-phone]) .chip-x {
    width: 32px;
    height: 32px;
  }
  :global([data-phone]) .found-row {
    min-height: 44px;
  }
</style>

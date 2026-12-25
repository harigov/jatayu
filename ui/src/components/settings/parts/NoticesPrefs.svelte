<script lang="ts" module>
  // Settings → Notifications: the person's own choices in the router's
  // settings. Being away, each source's choices, where mail goes when the
  // phone cannot be reached, and the hourly limit; `part` says which.
  //
  // Away is saved through its own commands: it is a state somebody is in,
  // not a preference.
  //
  // The sources, the email account and the limit are one record with one
  // save, and each change is saved as it is made. Saves wait for one another
  // and each puts its own change on what the one before left stored, so two
  // quick clicks cannot cross and undo each other. The queue is the module's,
  // not the page's: a change still on its way when the tab is left must not be
  // overtaken by the next one.
  //
  // A source left at its own priority and Auto is not written at all, so a
  // better default later reaches everybody who never chose.

  import Icon from '../../ui/Icon.svelte'
  import { untrack } from 'svelte'
  import { notices } from '../../../lib/notices/notices.svelte'
  import type {
    AccountId,
    NoticeChannel,
    NoticeSettings,
    NoticeUrgency,
    SourcePref,
  } from '../../../lib/types'

  interface Choice {
    urgency: NoticeUrgency | null
    channel: NoticeChannel | null
    muted: boolean
  }
  interface Draft {
    prefs: Record<string, Choice>
    limit: number
    /** The mail account notices are emailed from; empty is never. */
    emailFrom: AccountId
  }
  type Change = (draft: Draft) => Draft

  function draftOf(s: NoticeSettings): Draft {
    const prefs: Record<string, Choice> = {}
    for (const p of s.prefs) {
      const c = { urgency: p.urgency ?? null, channel: p.channel ?? null, muted: p.muted ?? false }
      if (c.urgency || c.channel || c.muted) prefs[p.source] = c
    }
    return { prefs, limit: s.limitPerHour, emailFrom: s.emailFrom ?? '' }
  }

  function prefsOf(draft: Draft): SourcePref[] {
    return Object.entries(draft.prefs).map(([source, c]) => ({
      source,
      ...(c.urgency ? { urgency: c.urgency } : {}),
      ...(c.channel ? { channel: c.channel } : {}),
      ...(c.muted ? { muted: true } : {}),
    }))
  }

  /** The changes not yet answered for, drawn over what is stored. */
  let waiting = $state<Change[]>([])
  let queue: Promise<unknown> = Promise.resolve()

  /** Save one change after those before it. Answers whether it was taken. */
  function inTurn(change: Change): Promise<boolean> {
    waiting = [...untrack(() => waiting), change]
    const run = queue
      .then(async () => {
        const stored = notices.settings
        if (!stored) return false
        const next = change(draftOf(stored))
        // A failure is said over the window by the store, as every failed
        // write is.
        return notices.savePrefs(prefsOf(next), next.limit, next.emailFrom || null)
      })
      .finally(() => (waiting = waiting.filter((c) => c !== change)))
    queue = run.catch(() => {})
    return run
  }
</script>

<script lang="ts">
  import { onMount } from 'svelte'
  import { api } from '../../../lib/api'
  import { awayText, channelLabel, sourceName, urgencyLabel } from '../../../lib/notices/notices'
  import { app } from '../../../lib/state.svelte'
  import type { Account, NoticeSource } from '../../../lib/types'
  import NoticesChannels from './NoticesChannels.svelte'
  import NoticesTime from './NoticesTime.svelte'
  import NoticesUrgency from './NoticesUrgency.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import LinkRow from '../LinkRow.svelte'
  import NumberRow from '../NumberRow.svelte'
  import SettingRow from '../SettingRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'

  let { part }: { part: 'away' | 'sources' | 'email' | 'limit' } = $props()

  /** The most the service keeps (`save_notice_prefs` clamps to it). */
  const MAX_LIMIT = 120

  const NO_CHOICE: Choice = { urgency: null, channel: null, muted: false }

  /** What is stored, with what is on its way on top. */
  const draft = $derived(
    notices.settings ? waiting.reduce((d, change) => change(d), draftOf(notices.settings)) : null,
  )

  /** What the last refused change was, said on the page. */
  let refused = $state<string | null>(null)

  async function save(what: string, change: Change) {
    refused = null
    if (!(await inTurn(change))) refused = `${what} was not saved.`
  }

  function choiceOf(key: string): Choice {
    return draft?.prefs[key] ?? NO_CHOICE
  }

  function choose(s: NoticeSource, patch: Partial<Choice>) {
    return save(`The change to ${sourceName(s.key, notices.sources)}`, (d) => {
      const next = { ...(d.prefs[s.key] ?? NO_CHOICE), ...patch }
      // Its own priority picked again is no choice at all: say nothing, so
      // the source's default holds.
      if (next.urgency === s.urgency) next.urgency = null
      const prefs = { ...d.prefs }
      if (next.urgency || next.channel || next.muted) prefs[s.key] = next
      else delete prefs[s.key]
      return { ...d, prefs }
    })
  }

  /** The mail accounts a notice could be emailed from. */
  let mailAccounts = $state<Account[]>([])
  onMount(() => {
    if (part !== 'email') return
    void api
      .accounts()
      .then((all) => (mailAccounts = all.filter((a) => a.services.mail)))
      .catch(() => (mailAccounts = []))
  })

  const emailOptions = $derived.by(() => {
    const from = draft?.emailFrom ?? ''
    const options = [
      { value: '', label: 'Don’t email' },
      ...mailAccounts.map((a) => ({ value: a.id, label: a.address })),
    ]
    // One chosen that is not listed any more is still what is set.
    if (from && !mailAccounts.some((a) => a.id === from)) options.push({ value: from, label: from })
    return options
  })

  /** "Needs you · Your phone", "Muted": what a closed row says it is set to. */
  function summary(s: NoticeSource): string {
    const c = choiceOf(s.key)
    if (c.muted) return 'Muted'
    return `${urgencyLabel(c.urgency ?? s.urgency)} · ${c.channel ? channelLabel(c.channel) : 'Auto'}`
  }

  // ── Away ───────────────────────────────────────────────────────────────

  const away = $derived(notices.settings?.away ?? null)
  /** When they will be back, for the next time Away is switched on. */
  let backAt = $state<string | null>(null)
  let switching = $state(false)

  async function setAway(on: boolean) {
    if (switching) return
    switching = true
    try {
      if (on) await notices.setAway(backAt ?? undefined)
      else await notices.endAway()
    } finally {
      switching = false
    }
  }

  /**
   * A time picked under Away. While away it moves the return at once --
   * the service keeps when they left, so "while you were out" still counts
   * from then -- and a cleared field means until they say they are back.
   * Not away, it is kept for when the switch goes on.
   */
  async function backAtChanged(at: string | null) {
    if (!notices.away) {
      backAt = at
      return
    }
    if (switching) return
    switching = true
    try {
      await notices.setAway(at ?? undefined, away?.said ?? '')
    } finally {
      switching = false
    }
  }
</script>

{#snippet problem()}
  {#if refused}<p class="set-pad set-problem" role="alert">{refused}</p>{/if}
{/snippet}

{#if !draft}
  <!-- The page says it is loading. -->
{:else if part === 'away'}
  <SettingsSection title="Away">
    <SwitchRow
      label="I’m away"
      hint={notices.away && away
        ? `${awayText(away)}.`
        : 'What’s waiting on you goes to your phone or a voice chat.'}
      info="While you’re away, urgent things go to your phone or an open voice chat. The rest waits."
      checked={notices.away}
      disabled={switching}
      onchange={setAway}
    />
    <SettingRow
      label="Back at"
      hint={notices.away
        ? 'Change it to move your return.'
        : 'Optional. Leave empty until you say you’re back.'}
      disabled={switching}
    >
      <NoticesTime
        value={notices.away ? (away?.until ?? null) : backAt}
        label="Back at, optional"
        disabled={switching}
        onchange={(at: string | null) => void backAtChanged(at)}
      />
    </SettingRow>
  </SettingsSection>
{:else if part === 'sources'}
  <SettingsSection
    title="By source"
    note="How much each kind of thing matters, and where it reaches you."
    info="Auto picks by where you are: aloud in a voice chat, on your computer, or on your phone."
  >
    {#each notices.sources as s (s.key)}
      {@const name = sourceName(s.key, notices.sources)}
      {@const c = choiceOf(s.key)}
      <details class="source">
        <summary class="set-row">
          <span class="set-words">
            <span class="set-name">{name}</span>
            <span class="set-hint">{s.about}</span>
          </span>
          <span class="set-value">{s.ownAction ? 'Where you are' : summary(s)}</span>
          <span class="set-go turn"><Icon name="chevron" size={14} /></span>
        </summary>
        <div class="set-rows choices">
          {#if s.ownAction}
            <p class="set-pad">
              Messages about your own actions show where you did them and go nowhere else.
            </p>
          {:else}
            <NoticesUrgency
              value={c.urgency ?? s.urgency}
              label="How much {name} matters"
              onchange={(u: NoticeUrgency) => choose(s, { urgency: u })}
            />
            <NoticesChannels
              name="Where it reaches you"
              value={c.channel}
              label="Where {name} reaches you"
              onchange={(ch: NoticeChannel | null) => choose(s, { channel: ch })}
            />
            <SwitchRow
              label="Mute"
              hint="No new notifications from this source."
              info="Jatayu stops sending these itself. Notifications the app already shows still appear."
              checked={c.muted}
              onchange={(muted: boolean) => choose(s, { muted })}
            />
          {/if}
        </div>
      </details>
    {/each}
    {@render problem()}
  </SettingsSection>
  {#if app.canShow('mail')}
    <SettingsSection title="Mail">
      <LinkRow label="New mail, per account" tab="accounts" />
      <LinkRow label="Categories that always or never notify" tab="sorting" part="categories" />
    </SettingsSection>
  {/if}
{:else if part === 'email'}
  <SettingsSection title="When your phone can’t be reached">
    <ChoiceRow
      label="Email me from"
      hint="The email goes from that account to its own address."
      info="If no phone can be reached, notifications wait in Jatayu and are emailed from the account chosen here."
      value={draft.emailFrom}
      options={emailOptions}
      onchange={(emailFrom: string) => save('The email account', (d) => ({ ...d, emailFrom }))}
    />
    {@render problem()}
  </SettingsSection>
{:else}
  <SettingsSection title="Interruptions">
    <NumberRow
      label="Interruptions an hour"
      hint="Over the limit, less urgent ones wait and arrive together. 0 means no limit."
      info="Counts only what Jatayu sends on its own."
      value={draft.limit}
      min={0}
      max={MAX_LIMIT}
      onchange={(n: number | null) =>
        n === null ? undefined : save('The limit', (d) => ({ ...d, limit: n }))}
    />
    {@render problem()}
  </SettingsSection>
{/if}

<style>
  /* A row per source, closed to what it is set to; open, its choices. */
  .source > summary {
    cursor: pointer;
    list-style: none;
  }
  .source > summary::-webkit-details-marker {
    display: none;
  }
  .turn {
    transition: transform var(--fast) var(--ease);
  }
  .source[open] > summary > .turn {
    transform: rotate(90deg);
  }
  /* The chevron stays at the end of the line, beside what the source is set
     to. */
  .source > summary {
    flex-wrap: nowrap;
  }
  .source > summary:hover {
    background: var(--bg-hover);
  }
  .choices {
    border-top: 1px solid var(--border);
    padding-left: var(--sp-5);
  }
  /* A phone: what a source is set to is under its words on every row, not on
     some, and the choices keep the card's whole width. */
  :global([data-phone]) .source > summary {
    flex-wrap: wrap;
  }
  :global([data-phone]) .source > summary .set-words {
    flex-basis: calc(100% - 40px);
  }
  /* Beside the name, with what it is set to under them both. */
  :global([data-phone]) .source > summary .set-value {
    order: 1;
  }
  :global([data-phone]) .choices {
    padding-left: 0;
  }
  /* The four urgencies on one line of a narrow screen. */
  :global([data-phone]) .choices :global(.seg-opt) {
    padding-inline: var(--sp-2);
  }
</style>

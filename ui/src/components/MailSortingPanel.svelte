<script lang="ts">
  // Settings → Mail sorting: the categories a decision model sorts mail into.
  //
  // Each category is a name, what belongs in it in the person's own words,
  // and the inbox tab it files under. The name and the description are what
  // the model is shown -- they are the options it picks between -- so the
  // description is where somebody says what should and should not count.
  // The tab is what the rest of the app understands: Priority, Important,
  // Other, Newsletters, Notifications. See `jatayu_core::mail::sorting`.
  //
  // Recent mail is sorted unasked; older mail only from the button on its own
  // tab, because sorting somebody's whole archive on a settings change is a
  // bill and a reshuffle nobody agreed to. That tab has no Save: its button
  // does the work and the saved categories are what it uses. It used to sit
  // under the page's Save, which put the Save in the middle of the scroll.
  //
  // Follow-ups are here too, rather than a pane of their own: the same model,
  // under the same per-account switch, reading the same mail, decides which
  // threads wait at the top of the Inbox -- `jatayu_core::mail::follow_up`.
  // With no decision model it is the Small model that decides, and the card
  // says which, per account how far it has got, and what holds one back: the
  // pass runs in the background and used to say nothing when it could not.

  import { onDestroy } from 'svelte'
  import { accounts } from '../lib/accounts.svelte'
  import { longDate, plural } from '../lib/format'
  import {
    CATEGORY_TABS,
    FOLLOW_UP_DEFAULTS,
    FOLLOW_UP_MAX_WINDOW_DAYS,
    FOLLOW_UP_MIN_WINDOW_DAYS,
    agoLabel,
    blankCategorySettings,
    categoryPreviewSentence,
    deleteCategoryProblem,
    followUpAccountLine,
    followUpHint,
    followUpModelLine,
    followUpSettingsProblems,
    showsAsTab,
    tidyRunLine,
  } from '../lib/mail'
  import * as mailApi from '../lib/mail-api'
  import { mail } from '../lib/mail.svelte'
  import { panels } from '../lib/panels.svelte'
  import { cleanPublicDomain } from '../lib/screener'
  import { screener } from '../lib/screener.svelte'
  import { sorting } from '../lib/sorting.svelte'
  import type {
    CategorySettings,
    FollowUpAccountStatus,
    FollowUpSettings,
    InviteSettings,
    MailCategory,
    MailSorting,
    PreviewCounts,
    SetScreenerArgs,
    SortCategory,
    TidyRunView,
  } from '../lib/types'
  import ConfirmDialog from './ConfirmDialog.svelte'
  import Icon from './Icon.svelte'
  import Loading from './Loading.svelte'
  import SubTabs from './SubTabs.svelte'

  /** `MailSorting` as this pane edits it: with its follow-up settings and
   *  invite setting always there to bind to, the defaults standing in for a
   *  record saved before they existed. */
  type Editing = MailSorting & { followUp: FollowUpSettings; invites: InviteSettings }

  function editableCategory(category: SortCategory): SortCategory {
    return {
      ...category,
      settings: { ...blankCategorySettings(), ...category.settings },
    }
  }

  function editable(s: MailSorting): Editing {
    const copy = structuredClone(s)
    return {
      ...copy,
      categories: copy.categories.map(editableCategory),
      followUp: { ...FOLLOW_UP_DEFAULTS, ...copy.followUp },
      invites: { archiveAnswered: copy.invites?.archiveAnswered ?? true },
    }
  }

  let draft = $state<Editing | null>(null)
  let notice = $state<string | null>(null)
  let saving = $state(false)
  let olderDays = $state<number | null>(365)
  let olderAgain = $state(false)
  /** The last loaded answer, serialised, and what the server said most
   *  recently -- what tells an unsaved draft from one changed in Settings. */
  let baseline = $state<string | null>(null)
  let lastSeen: string | null = null
  let changedElsewhere = $state(false)
  /** Which categories have their "Settings" open. */
  let expanded = $state<Set<string>>(new Set())
  /** The live preview for each open category. */
  let previews = $state<Record<string, PreviewCounts>>({})
  let previewTimer: ReturnType<typeof setTimeout> | null = null
  let previewGeneration = 0
  /** The Trash setting waiting on a yes before the save goes. */
  let pendingTrash = $state<{
    category: SortCategory
    days: number
    name: string
    preview: PreviewCounts
  } | null>(null)
  /** Categories and Follow-ups are the draft, saved by the one Save at the
   *  foot of either; Older mail is a button that does the work at once, and
   *  the Screener's settings are saved as each one is changed. */
  let sub = $state<'categories' | 'followups' | 'screener' | 'older'>('categories')
  let olderNotice = $state<string | null>(null)
  let newPublicDomain = $state('')
  let newOrganisationDomain = $state('')
  let screenerNotice = $state<string | null>(null)

  let noticeTimer: ReturnType<typeof setTimeout> | null = null
  function confirm(message: string) {
    notice = message
    if (noticeTimer) clearTimeout(noticeTimer)
    noticeTimer = setTimeout(() => {
      noticeTimer = null
      notice = null
    }, 4000)
  }

  // A running sort of older mail moves on its own, and so do the follow-up
  // counts as the background pass works; look again now and then while the
  // tab is open, so neither is a number from minutes ago -- the older sort
  // every 15 seconds, the follow-ups every other time. Only what `refresh`
  // puts in `sorting.view` changes: the draft below was copied from it once,
  // and is what the person is editing.
  let ticks = 0
  const poll = setInterval(() => {
    ticks += 1
    if (sorting.view?.older.length || ticks % 2 === 0) void sorting.refresh()
    if (ticks % 2 === 0) void sorting.refreshTidyRuns()
  }, 15_000)
  onDestroy(() => {
    clearInterval(poll)
    if (noticeTimer) clearTimeout(noticeTimer)
    if (previewTimer) clearTimeout(previewTimer)
  })

  /** Seed the draft from a saved sorting, and remember it as the baseline. */
  function seed(s: MailSorting | null | undefined) {
    if (!s) return
    const next = editable($state.snapshot(s))
    const key = JSON.stringify(next)
    baseline = key
    lastSeen = key
    draft = next
    changedElsewhere = false
  }

  const savedKey = $derived.by(() => {
    const s = sorting.sorting
    return s ? JSON.stringify(editable($state.snapshot(s))) : null
  })

  $effect(() => {
    const now = savedKey
    if (!now || saving) return
    if (lastSeen === null) {
      seed(sorting.sorting)
      return
    }
    if (now === lastSeen) return
    lastSeen = now
    if (draft && baseline !== null && JSON.stringify(draft) === baseline) {
      seed(sorting.sorting)
    } else {
      changedElsewhere = true
    }
  })

  // Fresh every time the tab opens, as the models pane is: a draft seeded
  // from a cached copy would save over what another window changed.
  void sorting.refresh()
  void sorting.refreshTidyRuns()
  void screener.start()
  void screener.refresh()
  void accounts.load()

  // The live preview under each open category's settings, 400 ms after the
  // last edit so typing a number is one ask, not one per key.
  $effect(() => {
    if (!draft) return
    const wanted = draft.categories
      .filter((c) => expanded.has(c.id))
      .map((c) => structuredClone($state.snapshot(c)))
    const signature = JSON.stringify(wanted)
    if (previewTimer) clearTimeout(previewTimer)
    const gen = ++previewGeneration
    if (wanted.length === 0) {
      previews = {}
      void signature
      return
    }
    void signature
    previewTimer = setTimeout(() => {
      previewTimer = null
      void Promise.all(
        wanted.map(async (category) => {
          try {
            return [category.id, await mailApi.previewCategory(category)] as const
          } catch {
            return null
          }
        }),
      ).then((results) => {
        if (gen !== previewGeneration) return
        const next: Record<string, PreviewCounts> = {}
        for (const result of results) if (result) next[result[0]] = result[1]
        previews = next
      })
    }, 400)
    return () => {
      if (previewTimer) clearTimeout(previewTimer)
    }
  })

  /** What is wrong with the follow-up numbers, said under each, and what
   *  holds Save back until it is put right. */
  const problems = $derived(
    draft ? followUpSettingsProblems(draft.followUp) : { windowDays: null, nudgeAfterDays: null },
  )
  const followUpsWrong = $derived(problems.windowDays !== null || problems.nudgeAfterDays !== null)

  /** How follow-ups are doing, as the backend last said. Whether they are on
   *  is the saved setting's, not the draft's: what is shown is what runs, and
   *  an unsaved switch changes nothing until it is saved. */
  const followUps = $derived(sorting.followUps)
  const followUpsOn = $derived(sorting.sorting?.followUp?.on !== false)
  /** Why no account is looked at at all, if that is so -- a model problem,
   *  mended under Models. */
  const followUpBlocked = $derived(followUpHint(followUps, followUpsOn))
  const modelLine = $derived(
    followUps ? followUpModelLine(followUps.model, sorting.view?.decisionModel ?? null) : null,
  )

  const WINDOWS: { days: number; label: string }[] = [
    { days: 1, label: 'The last day' },
    { days: 7, label: 'The last week' },
    { days: 30, label: 'The last 30 days' },
    { days: 90, label: 'The last 90 days' },
  ]

  const OLDER: { days: number | null; label: string }[] = [
    { days: 90, label: 'The last 90 days' },
    { days: 365, label: 'The last year' },
    { days: 365 * 3, label: 'The last three years' },
    { days: null, label: 'All of it' },
  ]

  function add() {
    if (!draft) return
    draft.categories.push({
      id: crypto.randomUUID(),
      name: '',
      description: '',
      treatAs: 'other',
      settings: blankCategorySettings(),
    })
  }

  function remove(category: SortCategory) {
    if (!draft || deleteCategoryProblem(draft.categories, category)) return
    draft.categories = draft.categories.filter((c) => c.id !== category.id)
    const next = new Set(expanded)
    next.delete(category.id)
    expanded = next
  }

  function toggleSettings(id: string) {
    const next = new Set(expanded)
    if (next.has(id)) next.delete(id)
    else next.add(id)
    expanded = next
  }

  function settingsOf(category: SortCategory): CategorySettings {
    if (!category.settings) category.settings = blankCategorySettings()
    return category.settings
  }

  function setDays(
    category: SortCategory,
    key: 'archiveAfterDays' | 'trashAfterDays' | 'keepNewest',
    value: number | null,
  ) {
    settingsOf(category)[key] = value
  }

  function toggleDays(
    category: SortCategory,
    key: 'archiveAfterDays' | 'trashAfterDays' | 'keepNewest',
    on: boolean,
  ) {
    setDays(
      category,
      key,
      on ? (key === 'keepNewest' ? 5 : key === 'trashAfterDays' ? 90 : 30) : null,
    )
  }

  function typeDays(
    category: SortCategory,
    key: 'archiveAfterDays' | 'trashAfterDays' | 'keepNewest',
    raw: string,
  ) {
    const n = Number(raw)
    setDays(category, key, raw.trim() === '' || !Number.isFinite(n) ? null : Math.round(n))
  }

  function showsTab(category: SortCategory): boolean {
    return draft ? showsAsTab(draft.categories, category) : false
  }

  function deleteProblem(category: SortCategory): string | null {
    return draft ? deleteCategoryProblem(draft.categories, category) : null
  }

  function trashWouldShorten(d: Editing, saved: MailSorting | null): SortCategory | null {
    const before = new Map((saved?.categories ?? []).map((c) => [c.id, c]))
    for (const category of d.categories) {
      const next = category.settings?.trashAfterDays ?? null
      if (next === null) continue
      const prev = before.get(category.id)?.settings?.trashAfterDays ?? null
      if (prev === null || next < prev) return category
    }
    return null
  }

  function move(index: number, by: -1 | 1) {
    if (!draft) return
    const to = index + by
    if (to < 0 || to >= draft.categories.length) return
    const list = draft.categories
    ;[list[index], list[to]] = [list[to]!, list[index]!]
  }

  async function save() {
    if (!draft || followUpsWrong) return
    const risky = trashWouldShorten(draft, sorting.sorting)
    if (risky) {
      let preview: PreviewCounts = { archive: 0, trash: 0, keepNewest: 0, spread: false }
      try {
        preview = await mailApi.previewCategory($state.snapshot(risky))
      } catch {
        // The question can still ask; the preview line simply has no counts.
      }
      pendingTrash = {
        category: risky,
        days: risky.settings?.trashAfterDays ?? 1,
        name: risky.name || 'this category',
        preview,
      }
      return
    }
    await performSave()
  }

  async function performSave() {
    pendingTrash = null
    if (!draft || followUpsWrong) return
    notice = null
    saving = true
    try {
      await sorting.save($state.snapshot(draft))
      seed(sorting.sorting)
      confirm('Saved.')
      void sorting.refreshTidyRuns()
    } catch (e) {
      notice = e instanceof Error ? e.message : String(e)
    } finally {
      saving = false
    }
  }

  async function undoRun(run: TidyRunView) {
    notice = null
    try {
      await sorting.undoTidy(run.id)
      void mail.refresh()
    } catch (e) {
      notice = e instanceof Error ? e.message : String(e)
    }
  }

  function reloadFromSaved() {
    seed(sorting.sorting)
  }

  async function sortOlder() {
    olderNotice = null
    try {
      await sorting.sortOlder(olderDays, olderAgain)
    } catch (e) {
      olderNotice = e instanceof Error ? e.message : String(e)
    }
  }

  async function stopOlder(account: string) {
    olderNotice = null
    try {
      await sorting.stopOlder(account)
    } catch (e) {
      olderNotice = e instanceof Error ? e.message : String(e)
    }
  }

  function updateScreener(patch: SetScreenerArgs) {
    screenerNotice = null
    void screener.setSettings(patch)
  }

  function addPublicDomain() {
    const view = screener.view
    if (!view) return
    const domain = cleanPublicDomain(newPublicDomain)
    if (!domain) {
      screenerNotice = 'That does not look like a mail domain.'
      return
    }
    newPublicDomain = ''
    updateScreener({
      publicDomainsAdded: view.publicDomains.added.includes(domain)
        ? view.publicDomains.added
        : [...view.publicDomains.added, domain],
      publicDomainsRemoved: view.publicDomains.removed.filter((d) => d !== domain),
    })
  }

  function addOrganisationDomain() {
    const view = screener.view
    if (!view) return
    const domain = cleanPublicDomain(newOrganisationDomain)
    if (!domain) {
      screenerNotice = 'That does not look like a mail domain.'
      return
    }
    newOrganisationDomain = ''
    updateScreener({
      publicDomainsRemoved: view.publicDomains.removed.includes(domain)
        ? view.publicDomains.removed
        : [...view.publicDomains.removed, domain],
      publicDomainsAdded: view.publicDomains.added.filter((d) => d !== domain),
    })
  }

  function removeAddedDomain(domain: string) {
    const view = screener.view
    if (!view) return
    updateScreener({
      publicDomainsAdded: view.publicDomains.added.filter((d) => d !== domain),
    })
  }

  function removeOrganisationDomain(domain: string) {
    const view = screener.view
    if (!view) return
    updateScreener({
      publicDomainsRemoved: view.publicDomains.removed.filter((d) => d !== domain),
    })
  }

  function accountName(id: string): string {
    const a = accounts.list.find((x) => x.id === id)
    return a ? a.displayName || a.address : 'An account'
  }

  /** Why one account is held back, with the account named -- unless the
   *  sentence already says which, as it does when it names the address. */
  function heldBack(status: FollowUpAccountStatus): string {
    const why = status.blocked ?? ''
    const a = accounts.list.find((x) => x.id === status.accountId)
    const named = [a?.address, a?.displayName].some(
      (name) => !!name && why.toLowerCase().includes(name.toLowerCase()),
    )
    return named ? why : `${accountName(status.accountId)}: ${why}`
  }
</script>

{#if !draft && sorting.error}
  <p class="hint">Mail sorting could not be read: {sorting.error}</p>
{:else if !draft}
  <Loading />
{:else}
  <SubTabs
    tabs={[
      { id: 'categories', label: 'Categories' },
      { id: 'followups', label: 'Follow-ups' },
      { id: 'screener', label: 'Screener' },
      { id: 'older', label: 'Older mail' },
    ]}
    bind:value={sub}
    label="Mail sorting"
  />

  {#if changedElsewhere}
    <div class="stored changed" role="status">
      <span><Icon name="info" size={14} />Changed elsewhere</span>
      <span>·</span>
      <button class="link" onclick={reloadFromSaved}>Reload</button>
    </div>
  {/if}

  <div class="panes">
    {#if sub === 'categories'}
      <p class="hint lead">
        Your own categories for mail. Each new message is read and filed under the category it fits,
        going by the descriptions you write here, and it lands in that category's inbox tab. You
        only see the category's name beside the message in the list.
      </p>
    {/if}

    {#if !sorting.view?.decisionModel}
      <div class="stored">
        <span>
          <Icon name="info" size={14} />
          Only Calendar, Sign-in codes and the categories each kind of mail falls back to fill on their
          own. Turn on a decision model in Settings → Models to sort into the rest.
        </span>
        <button class="link" onclick={() => panels.openSettings('models')}>Open Models</button>
      </div>
    {:else if sub !== 'followups'}
      <p class="hint">Sorting on {sorting.view.decisionModel}.</p>
    {/if}

    {#if sub === 'categories'}
      <section class="card" aria-labelledby="sorting-categories">
        <span class="eyebrow" id="sorting-categories">Categories</span>
        <p class="hint">
          Each message is filed by the names and descriptions here, so say what belongs and what
          does not. Keep a catch-all such as Other for mail that fits none of them. A message you
          file yourself always stays where you put it.
        </p>

        <ol class="categories">
          {#each draft.categories as category, i (category.id)}
            {@const settings = settingsOf(category)}
            {@const problem = deleteProblem(category)}
            <li class="category">
              <div class="row">
                <label class="setting grow">
                  <span>Name</span>
                  <input bind:value={category.name} placeholder="Receipts" spellcheck="false" />
                </label>
                <div class="actions">
                  <button
                    class="icon-btn"
                    aria-label="Move {category.name || 'this category'} up"
                    disabled={i === 0}
                    onclick={() => move(i, -1)}
                  >
                    <Icon name="chevron" size={14} />
                  </button>
                  <button
                    class="icon-btn down"
                    aria-label="Move {category.name || 'this category'} down"
                    disabled={i === draft.categories.length - 1}
                    onclick={() => move(i, 1)}
                  >
                    <Icon name="chevron" size={14} />
                  </button>
                  <button
                    class="icon-btn"
                    aria-label="Remove {category.name || 'this category'}"
                    disabled={problem !== null}
                    title={problem ?? undefined}
                    onclick={() => remove(category)}
                  >
                    <Icon name="trash" size={14} />
                  </button>
                </div>
              </div>
              <label class="setting">
                <span>What belongs here</span>
                <textarea
                  bind:value={category.description}
                  rows="2"
                  placeholder="Orders, receipts and invoices. Not: marketing from the same shops."
                ></textarea>
              </label>
              {#if problem}<p class="hint problem">{problem}</p>{/if}
              <div class="category-foot">
                <button
                  class="btn btn-sm settings-toggle"
                  aria-expanded={expanded.has(category.id)}
                  onclick={() => toggleSettings(category.id)}
                >
                  <Icon name="settings" size={13} />
                  Settings
                </button>
              </div>
              {#if expanded.has(category.id)}
                <div class="category-settings">
                  <label class="check-row">
                    <input
                      type="checkbox"
                      checked={showsTab(category)}
                      onchange={(e) => (settingsOf(category).tab = e.currentTarget.checked)}
                    />
                    <span>
                      <b>Show as a tab</b>
                      <small>Over the mail list, with its count.</small>
                    </span>
                  </label>
                  <label class="setting">
                    <span>Works like</span>
                    <select
                      value={category.treatAs}
                      onchange={(e) => (category.treatAs = e.currentTarget.value as MailCategory)}
                    >
                      {#each CATEGORY_TABS as tab (tab.key)}
                        <option value={tab.key}>{tab.label}</option>
                      {/each}
                    </select>
                  </label>
                  {#if category.treatAs === 'priority'}
                    <p class="hint">
                      Mail sorted here shows under Priority, ahead of everything else.
                    </p>
                  {/if}
                  <label class="check-row">
                    <input
                      type="checkbox"
                      checked={settings.skipInbox ?? false}
                      onchange={(e) => (settingsOf(category).skipInbox = e.currentTarget.checked)}
                    />
                    <span>
                      <b>Skip the Inbox</b>
                      <small>Mail filed here is archived as soon as it is filed.</small>
                    </span>
                  </label>
                  <label class="setting">
                    <span>Notifications</span>
                    <select
                      value={settings.notify ?? 'account'}
                      onchange={(e) =>
                        (settingsOf(category).notify = e.currentTarget
                          .value as CategorySettings['notify'])}
                    >
                      <option value="account">As the account is set</option>
                      <option value="always">Always</option>
                      <option value="never">Never</option>
                    </select>
                  </label>
                  <label class="check-row">
                    <input
                      type="checkbox"
                      checked={settings.screenNewSenders ?? category.treatAs !== 'notification'}
                      onchange={(e) =>
                        (settingsOf(category).screenNewSenders = e.currentTarget.checked)}
                    />
                    <span>
                      <b>Hold mail from new senders in the Screener</b>
                      <small>
                        On by default, except for categories that work like Notifications.
                      </small>
                    </span>
                  </label>
                  <div class="rule-row">
                    <label class="rule-check">
                      <input
                        type="checkbox"
                        checked={settings.archiveAfterDays != null}
                        onchange={(e) =>
                          toggleDays(category, 'archiveAfterDays', e.currentTarget.checked)}
                      />
                      <span>Archive after</span>
                    </label>
                    <span class="days">
                      <input
                        type="number"
                        min="1"
                        max="3650"
                        step="1"
                        aria-label="Archive after days"
                        disabled={settings.archiveAfterDays == null}
                        value={settings.archiveAfterDays ?? ''}
                        oninput={(e) =>
                          typeDays(category, 'archiveAfterDays', e.currentTarget.value)}
                      />
                      days
                    </span>
                  </div>
                  <div class="rule-row">
                    <label class="rule-check">
                      <input
                        type="checkbox"
                        checked={settings.trashAfterDays != null}
                        onchange={(e) =>
                          toggleDays(category, 'trashAfterDays', e.currentTarget.checked)}
                      />
                      <span>Move to Trash after</span>
                    </label>
                    <span class="days">
                      <input
                        type="number"
                        min="1"
                        max="3650"
                        step="1"
                        aria-label="Move to Trash after days"
                        disabled={settings.trashAfterDays == null}
                        value={settings.trashAfterDays ?? ''}
                        oninput={(e) => typeDays(category, 'trashAfterDays', e.currentTarget.value)}
                      />
                      days
                    </span>
                  </div>
                  <div class="rule-row">
                    <label class="rule-check">
                      <input
                        type="checkbox"
                        checked={settings.keepNewest != null}
                        onchange={(e) =>
                          toggleDays(category, 'keepNewest', e.currentTarget.checked)}
                      />
                      <span>In the Inbox, keep only the newest</span>
                    </label>
                    <span class="days">
                      <input
                        type="number"
                        min="1"
                        max="50"
                        step="1"
                        aria-label="Keep newest from each sender"
                        disabled={settings.keepNewest == null}
                        value={settings.keepNewest ?? ''}
                        oninput={(e) => typeDays(category, 'keepNewest', e.currentTarget.value)}
                      />
                      from each sender
                    </span>
                  </div>
                  {#if previews[category.id]}
                    <p class="hint preview" role="status">
                      {categoryPreviewSentence(previews[category.id]!)}
                    </p>
                  {/if}
                </div>
              {/if}
            </li>
          {/each}
        </ol>
        <div class="row-end">
          <button class="btn" onclick={add}><Icon name="plus" size={14} /> Add a category</button>
        </div>
      </section>

      {#if sorting.tidyRuns.length > 0}
        <section class="card" aria-labelledby="sorting-tidied">
          <span class="eyebrow" id="sorting-tidied">Recently tidied</span>
          <ul class="tidied">
            {#each sorting.tidyRuns.slice(0, 10) as run (run.id)}
              <li>
                <span>{tidyRunLine(run)} · {agoLabel(run.at)}</span>
                {#if run.undone}
                  <span class="hint">Undone</span>
                {:else}
                  <button class="link" onclick={() => void undoRun(run)}>Undo</button>
                {/if}
              </li>
            {/each}
          </ul>
        </section>
      {/if}

      <section class="card" aria-labelledby="sorting-window">
        <span class="eyebrow" id="sorting-window">Which mail</span>
        <label class="setting">
          <span>Sort without asking</span>
          <select
            value={draft.windowDays}
            onchange={(e) => draft && (draft.windowDays = Number(e.currentTarget.value))}
          >
            {#each WINDOWS as w (w.days)}
              <option value={w.days}>{w.label}</option>
            {/each}
          </select>
        </label>
        <p class="hint">
          New mail is sorted as it arrives, and anything in your inbox from this far back that has
          not been sorted yet. Older mail is left alone unless you ask, under Older mail. Each
          account sorts only while sorting is switched on for it under
          <button class="link inline" onclick={() => panels.openSettings('ai')}>AI features</button
          >.
        </p>
      </section>
    {:else if sub === 'followups'}
      <section class="card" aria-labelledby="sorting-follow-ups">
        <span class="eyebrow" id="sorting-follow-ups">Follow-ups</span>
        <label class="check-row">
          <input type="checkbox" bind:checked={draft.followUp.on} />
          <span>
            <b>Show mail that needs your reply, and mail to nudge, at the top of the Inbox</b>
            <small>
              Somebody waiting on an answer from you, and mail you sent that nobody has answered.
            </small>
          </span>
        </label>
        <div class="row numbers">
          <label class="setting">
            <span>Look back</span>
            <span class="days">
              <input
                type="number"
                min={FOLLOW_UP_MIN_WINDOW_DAYS}
                max={FOLLOW_UP_MAX_WINDOW_DAYS}
                step="1"
                aria-invalid={problems.windowDays !== null}
                aria-describedby={problems.windowDays ? 'follow-up-window-problem' : undefined}
                bind:value={draft.followUp.windowDays}
              />
              days
            </span>
            {#if problems.windowDays}
              <span class="problem" id="follow-up-window-problem">{problems.windowDays}</span>
            {/if}
          </label>
          <label class="setting">
            <span>Offer a nudge after</span>
            <span class="days">
              <input
                type="number"
                min="1"
                max={Math.max(1, draft.followUp.windowDays - 1)}
                step="1"
                aria-invalid={problems.nudgeAfterDays !== null}
                aria-describedby={problems.nudgeAfterDays ? 'follow-up-nudge-problem' : undefined}
                bind:value={draft.followUp.nudgeAfterDays}
              />
              days
            </span>
            {#if problems.nudgeAfterDays}
              <span class="problem" id="follow-up-nudge-problem">{problems.nudgeAfterDays}</span>
            {/if}
          </label>
        </div>
        <label class="check-row" class:disabled={!draft.followUp.on}>
          <input
            type="checkbox"
            checked={draft.followUp.deadlines ?? true}
            disabled={!draft.followUp.on}
            onchange={(e) => draft && (draft.followUp.deadlines = e.currentTarget.checked)}
          />
          <span>
            <b>Make time-sensitive tasks from mail with a deadline</b>
            <small>
              Bills, renewals, forms: anything asking for something by a date that cannot move. Uses
              the same model and window as follow-ups.
            </small>
          </span>
        </label>
        <label class="check-row">
          <input type="checkbox" bind:checked={draft.invites.archiveAnswered} />
          <span>
            <b>Archive an invite once you've answered it</b>
            <small>An invitation you accept, maybe or decline here leaves the Inbox.</small>
          </span>
        </label>
        <p class="hint">
          It runs for each account whose sorting is switched on under
          <button class="link inline" onclick={() => panels.openSettings('ai')}>AI features</button
          >, using your sorting model, or your smaller model when none is set up. It reads the same
          parts of a message sorting does, and for a nudge your own last message as well. Cold
          outreach, newsletters and automated mail are left out: a stranger's pitch ends in a
          question too, but it is not waiting on you.
        </p>

        {#if followUps && followUpsOn}
          {#if followUpBlocked}
            <div class="stored">
              <span><Icon name="info" size={14} />{followUpBlocked}</span>
              <button class="link" onclick={() => panels.openSettings('models')}>Open Models</button
              >
            </div>
          {:else}
            <div class="follow-status">
              {#if modelLine}<p class="hint">{modelLine}</p>{/if}
              {#each followUps.accounts as account (account.accountId)}
                {#if account.blocked}
                  <div class="stored">
                    <span><Icon name="info" size={14} />{heldBack(account)}</span>
                    <button class="link" onclick={() => panels.openSettings('accounts')}>
                      Open Accounts
                    </button>
                  </div>
                {:else}
                  <p class="hint">
                    <span class="who">{accountName(account.accountId)}</span>:
                    {followUpAccountLine(account)}
                  </p>
                  {#if account.error}<p class="hint error">{account.error}</p>{/if}
                {/if}
              {/each}
            </div>
          {/if}
        {/if}
      </section>
    {:else if sub === 'screener'}
      <section class="card" aria-labelledby="sorting-screener">
        <span class="eyebrow" id="sorting-screener">Screener</span>
        {#if !screener.view}
          {#if screener.error}
            <p class="hint error">The Screener settings could not be read: {screener.error}</p>
          {:else}
            <Loading />
          {/if}
        {:else}
          <p class="hint">
            Hold mail from senders you have not heard from before, and decide one by one whether to
            allow or block them.
          </p>
          <label class="check-row">
            <input
              type="checkbox"
              checked={screener.view.on}
              onchange={(e) => updateScreener({ on: e.currentTarget.checked })}
            />
            <span>
              <b>Hold mail from new senders in the Screener</b>
              <small>Their mail waits until you allow or block them.</small>
            </span>
          </label>
          <label class="check-row">
            <input
              type="checkbox"
              checked={screener.view.letUrgentThrough}
              onchange={(e) => updateScreener({ letUrgentThrough: e.currentTarget.checked })}
            />
            <span>
              <b>Let urgent mail from new senders through</b>
              <small>
                Still ask about the sender, after letting a message that looks urgent reach the
                Inbox.
              </small>
            </span>
          </label>
          <div class="domains">
            <span class="domain-label">Public mail domains</span>
            <p class="hint">
              Addresses at these domains never count as an organisation. The built-in list can be
              corrected below.
            </p>
            <details class="builtin-domains">
              <summary>Built-in list ({screener.view.publicDomains.builtIn.length})</summary>
              <p class="hint">{screener.view.publicDomains.builtIn.join(', ')}</p>
            </details>
            {#if screener.view.publicDomains.added.length > 0}
              <div class="domain-list">
                <span class="domain-label">Added as public</span>
                <div class="domain-chips">
                  {#each screener.view.publicDomains.added as domain (domain)}
                    <span class="domain-chip">
                      {domain}
                      <button
                        class="chip-x"
                        aria-label="Stop treating {domain} as a public mail domain"
                        title="Remove"
                        onclick={() => removeAddedDomain(domain)}
                      >
                        <Icon name="close" size={11} />
                      </button>
                    </span>
                  {/each}
                </div>
              </div>
            {/if}
            {#if screener.view.publicDomains.removed.length > 0}
              <div class="domain-list">
                <span class="domain-label">Treated as organisations</span>
                <div class="domain-chips">
                  {#each screener.view.publicDomains.removed as domain (domain)}
                    <span class="domain-chip">
                      {domain}
                      <button
                        class="chip-x"
                        aria-label="Treat {domain} as a public mail domain again"
                        title="Remove"
                        onclick={() => removeOrganisationDomain(domain)}
                      >
                        <Icon name="close" size={11} />
                      </button>
                    </span>
                  {/each}
                </div>
              </div>
            {/if}
            <div class="row domain-add">
              <label class="setting grow">
                <span>Add a public mail domain</span>
                <input bind:value={newPublicDomain} placeholder="example.com" spellcheck="false" />
              </label>
              <button
                class="btn btn-sm btn-outline"
                disabled={!cleanPublicDomain(newPublicDomain)}
                onclick={addPublicDomain}>Add</button
              >
            </div>
            <div class="row domain-add">
              <label class="setting grow">
                <span>Treat a built-in domain as an organisation</span>
                <input
                  bind:value={newOrganisationDomain}
                  placeholder="gmail.com"
                  spellcheck="false"
                />
              </label>
              <button
                class="btn btn-sm btn-outline"
                disabled={!cleanPublicDomain(newOrganisationDomain)}
                onclick={addOrganisationDomain}>Add</button
              >
            </div>
            {#if screenerNotice}<p class="hint error">{screenerNotice}</p>{/if}
          </div>
        {/if}
      </section>
    {:else}
      <section class="card" aria-labelledby="sorting-older">
        <span class="eyebrow" id="sorting-older">Older mail</span>
        <p class="hint">
          Sort inbox mail from further back, a few hundred messages a minute, in the background. It
          uses the saved categories, so save first.
        </p>
        <div class="row">
          <label class="setting grow">
            <span>How far back</span>
            <select
              value={olderDays == null ? '' : String(olderDays)}
              onchange={(e) =>
                (olderDays = e.currentTarget.value === '' ? null : Number(e.currentTarget.value))}
            >
              {#each OLDER as o (o.label)}
                <option value={o.days == null ? '' : String(o.days)}>{o.label}</option>
              {/each}
            </select>
          </label>
        </div>
        <label class="check-row">
          <input type="checkbox" bind:checked={olderAgain} />
          <span>
            <b>Sort again what was already sorted</b>
            <small
              >For after you change the categories. Mail you filed yourself is still left alone.</small
            >
          </span>
        </label>
        <div class="row-end">
          <button
            class="btn"
            onclick={() => void sortOlder()}
            disabled={!sorting.view?.decisionModel}
          >
            Sort older mail
          </button>
        </div>
        {#if olderNotice}<p class="hint error">{olderNotice}</p>{/if}
        {#each sorting.view?.older ?? [] as older (older.accountId)}
          <div class="stored">
            <span>
              <Icon name="refresh" size={14} />
              {accountName(older.accountId)}: {plural(older.asked, 'message')} sorted so far, back to
              {older.since ? longDate(older.since) : 'the beginning'}.
            </span>
            <button class="link" onclick={() => void stopOlder(older.accountId)}>Stop</button>
          </div>
        {/each}
      </section>
    {/if}
  </div>

  <!-- Under the two tabs that are the draft, and not under Older mail or the
       Screener's own instant settings. The draft is this component's, so it is
       one Save for both: switching tabs keeps what was typed on the other.
       With the follow-up numbers wrong the button says where, since the reason
       may be on the other tab. -->
  {#if sub !== 'older' && sub !== 'screener'}
    <div class="save save-row">
      {#if notice}<span class="notice" role="status">{notice}</span>{/if}
      <button
        class="btn btn-primary"
        onclick={() => void save()}
        disabled={saving || followUpsWrong}
        title={followUpsWrong ? 'Put the numbers under Follow-ups right first' : undefined}
      >
        {saving ? 'Saving…' : 'Save'}
      </button>
    </div>
  {/if}
{/if}

{#if pendingTrash}
  <ConfirmDialog
    title={`Move to Trash after ${plural(pendingTrash.days, 'day')}?`}
    detail={`In ${pendingTrash.name}: ${categoryPreviewSentence(pendingTrash.preview)} Trash holds them until you empty it.`}
    confirmLabel="Save"
    danger={false}
    onconfirm={() => void performSave()}
    oncancel={() => (pendingTrash = null)}
  />
{/if}

<style>
  .panes {
    display: flex;
    flex-direction: column;
    gap: var(--sp-6);
    min-width: 0;
  }
  section {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  .card {
    padding: var(--sp-4);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
  }
  .hint {
    margin: 0;
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    color: var(--fg-subtle);
    overflow-wrap: anywhere;
  }
  .hint.lead {
    color: var(--fg-muted);
  }
  .hint.error {
    color: var(--danger, var(--fg));
  }

  /* Follow-ups' status under the card's own prose: what runs, then one line
     for each account that does, in the quiet hint voice -- the ones held back
     are the notice boxes the pane already has. */
  .follow-status {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    min-width: 0;
  }
  .who {
    font-weight: 550;
    color: var(--fg-muted);
  }

  .categories {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .category {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding: var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg-sunken);
    min-width: 0;
  }
  .row {
    display: flex;
    align-items: flex-end;
    gap: var(--sp-3);
    min-width: 0;
  }
  .row-end {
    display: flex;
    justify-content: flex-end;
  }
  .grow {
    flex: 1;
  }
  .actions {
    display: flex;
    gap: var(--sp-1);
    padding-bottom: 4px;
  }
  .icon-btn {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: var(--radius);
    color: var(--fg-muted);
  }
  .icon-btn:hover:not(:disabled) {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .icon-btn:disabled {
    opacity: 0.35;
  }
  /* The chevron points up; the second one is turned over. */
  .icon-btn :global(svg) {
    transform: rotate(-90deg);
  }
  .icon-btn.down :global(svg) {
    transform: rotate(90deg);
  }
  .actions .icon-btn:last-child :global(svg) {
    transform: none;
  }

  .category-foot {
    display: flex;
    justify-content: flex-start;
  }
  .category-settings {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding-top: var(--sp-2);
    border-top: 1px solid var(--border);
    min-width: 0;
  }
  .rule-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2) var(--sp-3);
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  .rule-check {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-width: 0;
  }
  .rule-row .days {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  .rule-row .days input {
    width: 5.5em;
    font-variant-numeric: tabular-nums;
  }
  .rule-row .days input:disabled {
    opacity: 0.5;
  }
  .preview {
    margin: 0;
    color: var(--fg-muted);
  }
  .hint.problem {
    color: var(--danger, var(--fg-subtle));
  }
  .tidied {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .tidied li {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--sp-3);
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  .changed {
    align-items: center;
  }

  .setting {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    min-width: 0;
  }
  .setting > span {
    font-size: var(--text-sm);
    font-weight: 550;
    color: var(--fg-muted);
  }
  input,
  select,
  textarea {
    width: 100%;
    min-width: 0;
    padding: var(--sp-2) var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
    color: var(--fg);
    font: inherit;
    font-size: var(--text-base);
    user-select: text;
  }
  textarea {
    resize: vertical;
    line-height: var(--leading-normal);
  }
  input:focus,
  select:focus,
  textarea:focus {
    outline: none;
    border-color: var(--accent);
    box-shadow: 0 0 0 3px color-mix(in oklab, var(--accent) 16%, transparent);
  }
  input[type='checkbox'] {
    width: auto;
    padding: 0;
  }

  /* The follow-up numbers: two short fields side by side, each with its unit
     after it and what is wrong with it under it -- so the row lines up by its
     tops, not by whichever field has a line under it. */
  .row.numbers {
    align-items: flex-start;
    flex-wrap: wrap;
    gap: var(--sp-3) var(--sp-5);
  }
  .setting > .days {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-sm);
    font-weight: 400;
    color: var(--fg-muted);
  }
  .days input {
    width: 5.5em;
    font-variant-numeric: tabular-nums;
  }
  .days input[aria-invalid='true'] {
    border-color: var(--danger, var(--border));
  }
  .setting > .problem {
    font-size: var(--text-xs);
    font-weight: 400;
    color: var(--danger, var(--fg));
  }

  .stored {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-3);
    padding: var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg-sunken);
    font-size: var(--text-sm);
    min-width: 0;
  }
  .stored span {
    display: flex;
    flex: 1;
    align-items: baseline;
    gap: var(--sp-2);
    min-width: 0;
    line-height: var(--leading-normal);
    color: var(--fg-muted);
  }
  .link {
    flex: none;
    color: var(--accent);
    font-size: var(--text-sm);
    font-weight: 550;
  }
  .link:hover {
    text-decoration: underline;
  }

  /* A link in the middle of a sentence stays on its line. */
  .link.inline {
    font-size: inherit;
  }

  .domains {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    min-width: 0;
  }
  .domain-label {
    font-size: var(--text-sm);
    font-weight: 550;
    color: var(--fg-muted);
  }
  .builtin-domains {
    min-width: 0;
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  .builtin-domains summary {
    cursor: pointer;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    font-weight: 550;
  }
  .builtin-domains p {
    margin-top: var(--sp-2);
  }
  .domain-list {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    min-width: 0;
  }
  .domain-chips {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1);
    min-width: 0;
  }
  .domain-chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 4px 2px 9px;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--bg-sunken);
    color: var(--fg-muted);
    font-size: var(--text-xs);
    overflow-wrap: anywhere;
  }
  .chip-x {
    display: grid;
    place-items: center;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    color: var(--fg-subtle);
  }
  .chip-x:hover {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .domain-add .btn {
    flex: none;
  }

  /* A phone: a category's name on a line of its own, then where it files and
     its buttons, each button a finger wide -- three fields in a row left the
     name eighteen pixels. */
  :global([data-phone]) .category > .row {
    flex-wrap: wrap;
  }
  :global([data-phone]) .category > .row > .grow {
    flex: 1 1 100%;
  }
  :global([data-phone]) .category > .row > .setting:not(.grow) {
    flex: 1 1 10rem;
  }
  :global([data-phone]) .actions {
    padding-bottom: 0;
  }
  :global([data-phone]) .icon-btn {
    width: 44px;
    height: 44px;
  }
</style>

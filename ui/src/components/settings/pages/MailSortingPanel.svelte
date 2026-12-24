<script lang="ts">
  // Settings → Mail: the categories a decision model sorts mail into, what is
  // followed up, held and tidied, and whose pictures load.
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
  // With no decision model it is the Small model that decides, and the page
  // says which, per account how far it has got, and what holds one back: the
  // pass runs in the background and used to say nothing when it could not.

  import { onDestroy } from 'svelte'
  import { accounts } from '../../../lib/accounts/accounts.svelte'
  import { friendlyDate, longDate, plural } from '../../../lib/format'
  import { settingsParts } from '../../../lib/settings/settings-map'
  import { takesPart } from '../../../lib/settings/settings-part.svelte'
  import { app } from '../../../lib/state.svelte'
  import { shownTab } from '../../../lib/ui/subtabs'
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
  } from '../../../lib/mail/mail'
  import * as mailApi from '../../../lib/mail/mail-api'
  import { mail } from '../../../lib/mail/mail.svelte'
  import { cleanPublicDomain } from '../../../lib/mail/screener'
  import { screener } from '../../../lib/mail/screener.svelte'
  import { isoDate } from '../../../lib/time'
  import { sorting } from '../../../lib/mail/sorting.svelte'
  import type {
    CategorySettings,
    FollowUpSettings,
    InviteSettings,
    MailCategory,
    MailSorting,
    PreviewCounts,
    SetScreenerArgs,
    SortCategory,
    TidyRunView,
  } from '../../../lib/types'
  import ConfirmDialog from '../../ui/ConfirmDialog.svelte'
  import Icon from '../../ui/Icon.svelte'
  import IconButton from '../../ui/IconButton.svelte'
  import InfoTip from '../InfoTip.svelte'
  import Loading from '../../ui/Loading.svelte'
  import MailPictures from '../../mail/MailPictures.svelte'
  import SubTabs from '../../ui/SubTabs.svelte'
  import ActionRow from '../ActionRow.svelte'
  import Advanced from '../Advanced.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import LinkRow from '../LinkRow.svelte'
  import SaveBar from '../SaveBar.svelte'
  import SettingRow from '../SettingRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'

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
  let problem = $state<string | null>(null)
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
   *  the Screener's and Pictures' settings are saved as each one is changed. */
  const parts = settingsParts('sorting')
  const tabs = $derived(parts.filter((p) => p.id !== 'pictures' || app.canShow('mail')))
  let picked = $state('categories')
  takesPart(
    parts.map((p) => p.id),
    (id) => (picked = id),
  )
  const sub = $derived(shownTab(tabs, picked))
  let olderNotice = $state<string | null>(null)
  let newPublicDomain = $state('')
  let newOrganisationDomain = $state('')
  let screenerNotice = $state<string | null>(null)
  /** Blocked senders listed before "Show all". */
  const BLOCKED_SHOWN = 20
  let allBlocked = $state(false)

  let noticeTimer: ReturnType<typeof setTimeout> | null = null
  function confirm(message: string) {
    notice = message
    problem = null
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

  type RuleKey = 'archiveAfterDays' | 'trashAfterDays' | 'keepNewest'

  function setDays(category: SortCategory, key: RuleKey, value: number | null) {
    settingsOf(category)[key] = value
  }

  function toggleDays(category: SortCategory, key: RuleKey, on: boolean) {
    setDays(
      category,
      key,
      on ? (key === 'keepNewest' ? 5 : key === 'trashAfterDays' ? 90 : 30) : null,
    )
  }

  /** An emptied box is somebody retyping it: the rule is switched off by its
   *  switch, which would take the box away from under them. */
  function typeDays(category: SortCategory, key: RuleKey, raw: string) {
    const n = Number(raw)
    if (raw.trim() !== '' && Number.isFinite(n)) setDays(category, key, Math.round(n))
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
    problem = null
    saving = true
    try {
      await sorting.save($state.snapshot(draft))
      seed(sorting.sorting)
      confirm('Saved.')
      void sorting.refreshTidyRuns()
    } catch (e) {
      problem = e instanceof Error ? e.message : String(e)
    } finally {
      saving = false
    }
  }

  async function undoRun(run: TidyRunView) {
    notice = null
    problem = null
    try {
      await sorting.undoTidy(run.id)
      void mail.refresh()
    } catch (e) {
      problem = e instanceof Error ? e.message : String(e)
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

  const dirty = $derived(!!draft && baseline !== null && JSON.stringify(draft) !== baseline)

  const NOTIFY: { value: NonNullable<CategorySettings['notify']>; label: string }[] = [
    { value: 'account', label: 'As the account is set' },
    { value: 'always', label: 'Always' },
    { value: 'never', label: 'Never' },
  ]
  const sortingOn = $derived(
    sorting.view?.decisionModel ? `Sorting on ${sorting.view.decisionModel}.` : undefined,
  )
</script>

<SubTabs {tabs} bind:value={() => sub, (v: string) => (picked = v)} label="Mail sorting" />

{#if sub === 'pictures'}
  <MailPictures />
{:else if !draft && sorting.error}
  <p class="set-problem" role="alert">Mail sorting could not be read: {sorting.error}</p>
{:else if !draft}
  <Loading />
{:else}
  {#if changedElsewhere}
    <div class="set-card set-notice" role="status">
      <ActionRow label="Changed elsewhere" button="Reload" onclick={reloadFromSaved} />
    </div>
  {/if}
  {#if !sorting.view?.decisionModel}
    <div class="set-card set-notice">
      <LinkRow
        label="No decision model"
        hint="Only Calendar, Sign-in codes and fallback categories fill until one is on."
        tab="models"
        part="decision"
      />
    </div>
  {/if}

  {#if sub === 'categories'}
    <SettingsSection
      title="Categories"
      note={sortingOn}
      info="New mail is filed by the names and descriptions here, into that category's inbox tab. Say what belongs and what does not, and keep a catch-all such as Other. Mail you file yourself stays put."
    >
      <ol class="categories set-rows">
        {#each draft.categories as category, i (category.id)}
          {@const settings = settingsOf(category)}
          {@const problem = deleteProblem(category)}
          {@const name = category.name || 'this category'}
          <li>
            <div class="set-pad category">
              <input
                class="field"
                aria-label="Name"
                bind:value={category.name}
                placeholder="Receipts"
                spellcheck="false"
              />
              <textarea
                class="field"
                aria-label="What belongs here"
                bind:value={category.description}
                rows="3"
                placeholder="Orders, receipts and invoices. Not: marketing from the same shops."
              ></textarea>
              <div class="foot">
                <button
                  class="btn btn-sm btn-outline"
                  aria-expanded={expanded.has(category.id)}
                  onclick={() => toggleSettings(category.id)}
                >
                  <Icon name="settings" size={13} />
                  Settings
                </button>
                <div class="actions">
                  <IconButton
                    icon="chevron"
                    label="Move {name} up"
                    class="up"
                    disabled={i === 0}
                    onclick={() => move(i, -1)}
                  />
                  <IconButton
                    icon="chevron"
                    label="Move {name} down"
                    class="down"
                    disabled={i === draft.categories.length - 1}
                    onclick={() => move(i, 1)}
                  />
                  <!-- Why it cannot go, where a finger can ask too. -->
                  {#if problem}<InfoTip text={problem} label="Why {name} stays" />{/if}
                  <IconButton
                    icon="trash"
                    label="Remove {name}"
                    danger
                    disabled={problem !== null}
                    onclick={() => remove(category)}
                  />
                </div>
              </div>
            </div>
            {#if expanded.has(category.id)}
              <div class="set-rows category-settings">
                <SwitchRow
                  label="Show as a tab"
                  hint="Over the mail list, with its count."
                  checked={showsTab(category)}
                  onchange={(on: boolean) => (settingsOf(category).tab = on)}
                />
                <ChoiceRow
                  label="Works like"
                  hint={category.treatAs === 'priority'
                    ? 'Mail sorted here shows under Priority, ahead of everything else.'
                    : null}
                  value={category.treatAs}
                  options={CATEGORY_TABS.map((t) => ({ value: t.key, label: t.label }))}
                  onchange={(v: MailCategory) => (category.treatAs = v)}
                />
                <SwitchRow
                  label="Skip the Inbox"
                  hint="Mail filed here is archived as soon as it is filed."
                  checked={settings.skipInbox ?? false}
                  onchange={(on: boolean) => (settingsOf(category).skipInbox = on)}
                />
                <ChoiceRow
                  label="Notifications"
                  value={settings.notify ?? 'account'}
                  options={NOTIFY}
                  onchange={(v: NonNullable<CategorySettings['notify']>) =>
                    (settingsOf(category).notify = v)}
                />
                <SwitchRow
                  label="Hold new senders in the Screener"
                  hint="On by default, except for categories that work like Notifications."
                  checked={settings.screenNewSenders ?? category.treatAs !== 'notification'}
                  onchange={(on: boolean) => (settingsOf(category).screenNewSenders = on)}
                />
                {#snippet days(key: RuleKey, label: string, unit: string, max: number)}
                  <SettingRow child {label} for="{key}-{category.id}">
                    <input
                      id="{key}-{category.id}"
                      class="field set-number"
                      type="number"
                      inputmode="numeric"
                      min="1"
                      {max}
                      step="1"
                      value={settings[key] ?? ''}
                      oninput={(e) => typeDays(category, key, e.currentTarget.value)}
                      onblur={(e) => (e.currentTarget.value = String(settings[key] ?? ''))}
                    />
                    <span class="set-unit">{unit}</span>
                  </SettingRow>
                {/snippet}
                <SwitchRow
                  label="Archive old mail"
                  checked={settings.archiveAfterDays != null}
                  onchange={(on: boolean) => toggleDays(category, 'archiveAfterDays', on)}
                />
                {#if settings.archiveAfterDays != null}
                  {@render days('archiveAfterDays', 'Archive after', 'days', 3650)}
                {/if}
                <SwitchRow
                  label="Move old mail to Trash"
                  checked={settings.trashAfterDays != null}
                  onchange={(on: boolean) => toggleDays(category, 'trashAfterDays', on)}
                />
                {#if settings.trashAfterDays != null}
                  {@render days('trashAfterDays', 'Move to Trash after', 'days', 3650)}
                {/if}
                <SwitchRow
                  label="Keep only the newest from each sender"
                  hint="In the Inbox."
                  checked={settings.keepNewest != null}
                  onchange={(on: boolean) => toggleDays(category, 'keepNewest', on)}
                />
                {#if settings.keepNewest != null}
                  {@render days('keepNewest', 'Keep the newest', 'from each sender', 50)}
                {/if}
                {#if previews[category.id]}
                  <p class="set-pad" role="status">
                    {categoryPreviewSentence(previews[category.id]!)}
                  </p>
                {/if}
              </div>
            {/if}
          </li>
        {/each}
      </ol>
      <div class="set-pad">
        <button class="btn btn-outline" onclick={add}>
          <Icon name="plus" size={14} /> Add a category
        </button>
      </div>
    </SettingsSection>

    {#if sorting.tidyRuns.length > 0}
      <SettingsSection title="Recently tidied">
        <ul class="set-list" aria-label="Recently tidied">
          {#each sorting.tidyRuns.slice(0, 10) as run (run.id)}
            <li>
              <span class="set-item">{tidyRunLine(run)} · {agoLabel(run.at)}</span>
              {#if run.undone}
                <span class="set-unit">Undone</span>
              {:else}
                <button class="btn btn-sm btn-outline" onclick={() => void undoRun(run)}>
                  Undo
                </button>
              {/if}
            </li>
          {/each}
        </ul>
      </SettingsSection>
    {/if}

    <SettingsSection title="Which mail">
      <ChoiceRow
        label="Sort without asking"
        hint="New mail, and unsorted Inbox mail from this far back."
        info="Older mail is left alone unless you ask, under Older mail."
        value={draft.windowDays}
        options={WINDOWS.map((w) => ({ value: w.days, label: w.label }))}
        onchange={(days: number) => draft && (draft.windowDays = days)}
      />
      <LinkRow
        label="Which accounts are sorted"
        hint="Those with sorting switched on in AI features."
        tab="ai"
        part="mail"
      />
    </SettingsSection>
  {:else if sub === 'followups'}
    <SettingsSection title="Follow-ups">
      <SwitchRow
        label="Show mail that needs your reply, and mail to nudge, at the top of the Inbox"
        hint="Read by your sorting model, or your smaller model when none is set up."
        info="It reads what sorting reads, and for a nudge your own last message too. Cold outreach, newsletters and automated mail are left out: a stranger's pitch ends in a question, but is not waiting on you."
        checked={draft.followUp.on}
        onchange={(on: boolean) => draft && (draft.followUp.on = on)}
      />
      <SettingRow label="Look back" for="follow-up-window">
        <input
          id="follow-up-window"
          class="field set-number"
          type="number"
          inputmode="numeric"
          min={FOLLOW_UP_MIN_WINDOW_DAYS}
          max={FOLLOW_UP_MAX_WINDOW_DAYS}
          step="1"
          aria-invalid={problems.windowDays !== null}
          aria-describedby={problems.windowDays ? 'follow-up-window-problem' : undefined}
          bind:value={draft.followUp.windowDays}
        />
        <span class="set-unit">days</span>
      </SettingRow>
      {#if problems.windowDays}
        <p class="set-pad set-problem" id="follow-up-window-problem">{problems.windowDays}</p>
      {/if}
      <SettingRow label="Offer a nudge after" for="follow-up-nudge">
        <input
          id="follow-up-nudge"
          class="field set-number"
          type="number"
          inputmode="numeric"
          min="1"
          max={Math.max(1, draft.followUp.windowDays - 1)}
          step="1"
          aria-invalid={problems.nudgeAfterDays !== null}
          aria-describedby={problems.nudgeAfterDays ? 'follow-up-nudge-problem' : undefined}
          bind:value={draft.followUp.nudgeAfterDays}
        />
        <span class="set-unit">days</span>
      </SettingRow>
      {#if problems.nudgeAfterDays}
        <p class="set-pad set-problem" id="follow-up-nudge-problem">{problems.nudgeAfterDays}</p>
      {/if}
      <LinkRow
        label="Which accounts are followed up"
        hint="Those with sorting switched on in AI features."
        tab="ai"
        part="mail"
      />
    </SettingsSection>

    {#if followUps && followUpsOn}
      <SettingsSection title="Progress">
        {#if followUpBlocked}
          <LinkRow label="Follow-ups are not running" hint={followUpBlocked} tab="models" />
        {:else}
          {#if modelLine}<p class="set-pad">{modelLine}</p>{/if}
          {#each followUps.accounts as account (account.accountId)}
            {#if account.blocked}
              {@const off = !accounts.list.find((a) => a.id === account.accountId)?.mailAi
                ?.categorize}
              <!-- Its sentence names one of two places: the switch, or the
                   account's own permission. -->
              <LinkRow
                label={accountName(account.accountId)}
                hint={account.blocked}
                tab={off ? 'ai' : 'accounts'}
                part={off ? 'mail' : undefined}
              />
            {:else}
              <div class="set-pad">
                <b>{accountName(account.accountId)}</b>: {followUpAccountLine(account)}
                {#if account.error}<p class="set-problem" role="alert">{account.error}</p>{/if}
              </div>
            {/if}
          {/each}
        {/if}
      </SettingsSection>
    {/if}

    <SettingsSection title="Automatic">
      <SwitchRow
        label="Make time-sensitive tasks from mail with a deadline"
        hint={draft.followUp.on
          ? 'Bills, renewals, forms: anything due by a date that cannot move.'
          : 'Needs follow-ups on.'}
        info="Uses the same model and window as follow-ups."
        checked={draft.followUp.deadlines ?? true}
        disabled={!draft.followUp.on}
        onchange={(on: boolean) => draft && (draft.followUp.deadlines = on)}
      />
      <SwitchRow
        label="Archive an invite once you've answered it"
        hint="One you accept, maybe or decline here leaves the Inbox."
        checked={draft.invites.archiveAnswered}
        onchange={(on: boolean) => draft && (draft.invites.archiveAnswered = on)}
      />
    </SettingsSection>
  {:else if sub === 'screener'}
    <SettingsSection title="Screener" note={sortingOn}>
      {#if !screener.view}
        {#if screener.error}
          <p class="set-pad set-problem" role="alert">
            The Screener settings could not be read: {screener.error}
          </p>
        {:else}
          <div class="set-pad"><Loading /></div>
        {/if}
      {:else}
        {@const domains = screener.view.publicDomains}
        <SwitchRow
          label="Hold mail from new senders in the Screener"
          hint="Their mail waits until you allow or block them."
          checked={screener.view.on}
          onchange={(on: boolean) => updateScreener({ on })}
        />
        <SwitchRow
          label="Let urgent mail from new senders through"
          hint="An urgent-looking message reaches the Inbox. You are still asked about the sender."
          checked={screener.view.letUrgentThrough}
          onchange={(letUrgentThrough: boolean) => updateScreener({ letUrgentThrough })}
        />
        <Advanced label="Public mail domains">
          <p class="set-pad">
            Addresses at these domains never count as an organisation. The built-in list can be
            corrected here.
          </p>
          <Advanced label="Built-in list, {plural(domains.builtIn.length, 'domain')}">
            <p class="set-pad builtin">{domains.builtIn.join(', ')}</p>
          </Advanced>
          <div>
            <div class="set-group">Added as public</div>
            {#if domains.added.length > 0}
              <ul class="set-list" aria-label="Added as public">
                {#each domains.added as domain (domain)}
                  <li>
                    <span class="set-item">{domain}</span>
                    <button
                      class="btn btn-sm btn-ghost-danger"
                      aria-label="Stop treating {domain} as a public mail domain"
                      onclick={() => removeAddedDomain(domain)}>Remove</button
                    >
                  </li>
                {/each}
              </ul>
            {/if}
            <form
              class="set-pad set-inline"
              onsubmit={(e) => {
                e.preventDefault()
                addPublicDomain()
              }}
            >
              <input
                class="field"
                aria-label="Add a public mail domain"
                bind:value={newPublicDomain}
                placeholder="example.com"
                spellcheck="false"
                autocapitalize="off"
              />
              <button class="btn btn-outline" disabled={!cleanPublicDomain(newPublicDomain)}>
                Add
              </button>
            </form>
          </div>
          <div>
            <div class="set-group">Built-in domains treated as organisations</div>
            {#if domains.removed.length > 0}
              <ul class="set-list" aria-label="Treated as organisations">
                {#each domains.removed as domain (domain)}
                  <li>
                    <span class="set-item">{domain}</span>
                    <button
                      class="btn btn-sm btn-ghost-danger"
                      aria-label="Treat {domain} as a public mail domain again"
                      onclick={() => removeOrganisationDomain(domain)}>Remove</button
                    >
                  </li>
                {/each}
              </ul>
            {/if}
            <form
              class="set-pad set-inline"
              onsubmit={(e) => {
                e.preventDefault()
                addOrganisationDomain()
              }}
            >
              <input
                class="field"
                aria-label="Treat a built-in domain as an organisation"
                bind:value={newOrganisationDomain}
                placeholder="gmail.com"
                spellcheck="false"
                autocapitalize="off"
              />
              <button class="btn btn-outline" disabled={!cleanPublicDomain(newOrganisationDomain)}>
                Add
              </button>
            </form>
          </div>
          {#if screenerNotice}<p class="set-pad set-problem" role="alert">{screenerNotice}</p>{/if}
        </Advanced>
      {/if}
    </SettingsSection>
    {#if screener.view}
      {@const blocked = screener.view.blocked ?? []}
      <SettingsSection
        title="Blocked senders"
        note="Their mail goes to Trash or Spam as it arrives, with the Screener on or off."
      >
        {#if blocked.length > 0}
          <ul class="set-list" aria-label="Blocked senders">
            {#each allBlocked ? blocked : blocked.slice(0, BLOCKED_SHOWN) as b (`${b.kind}:${b.value}`)}
              <li>
                <span class="set-item">
                  {b.kind === 'domain' ? `Everyone at ${b.value}` : b.value}
                  <small class="set-hint when">
                    {b.spam ? 'Spam' : 'Trash'}, since {friendlyDate(isoDate(new Date(b.at)))}
                  </small>
                </span>
                <button
                  class="btn btn-sm btn-outline"
                  aria-label="Unblock {b.value}"
                  onclick={() => void screener.unblock(b)}>Unblock</button
                >
              </li>
            {/each}
          </ul>
          {#if blocked.length > BLOCKED_SHOWN && !allBlocked}
            <div class="set-pad">
              <button class="btn btn-sm btn-outline" onclick={() => (allBlocked = true)}>
                Show all {blocked.length.toLocaleString()}
              </button>
            </div>
          {/if}
        {:else}
          <p class="set-pad">
            Nobody is blocked. Block a sender from the menu on their mail, or in Quick cleanup.
          </p>
        {/if}
      </SettingsSection>
    {/if}
  {:else}
    <SettingsSection title="Older mail" note={sortingOn}>
      <ChoiceRow
        label="How far back"
        value={olderDays}
        options={OLDER.map((o) => ({ value: o.days, label: o.label }))}
        onchange={(days: number | null) => (olderDays = days)}
      />
      <SwitchRow
        label="Sort again what was already sorted"
        hint="For after you change the categories. Mail you filed yourself is left alone."
        checked={olderAgain}
        onchange={(on: boolean) => (olderAgain = on)}
      />
      <ActionRow
        label="Sort in the background"
        hint="A few hundred messages a minute, using the saved categories."
        button="Sort older mail"
        disabled={!sorting.view?.decisionModel}
        onclick={sortOlder}
      />
      {#if olderNotice}<p class="set-pad set-problem" role="alert">{olderNotice}</p>{/if}
      {#each sorting.view?.older ?? [] as older (older.accountId)}
        <ActionRow
          label={accountName(older.accountId)}
          hint="{plural(older.asked, 'message')} sorted so far, back to {older.since
            ? longDate(older.since)
            : 'the beginning'}."
          button="Stop"
          onclick={() => stopOlder(older.accountId)}
        />
      {/each}
    </SettingsSection>
  {/if}

  <!-- Under the two tabs that are the draft. It is one Save for both, so
       switching tabs keeps what was typed on the other. With the follow-up
       numbers wrong it says where, since the reason may be on the other tab. -->
  {#if sub === 'categories' || sub === 'followups'}
    <SaveBar
      dirty={dirty && !followUpsWrong}
      {saving}
      {notice}
      problem={followUpsWrong ? 'Put the numbers under Follow-ups right first' : problem}
      onsave={save}
    />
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
  .categories {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .category {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
  }
  textarea {
    resize: vertical;
  }
  .category-settings {
    border-top: 1px solid var(--border);
    background: var(--bg-sunken);
  }
  .actions {
    display: flex;
    gap: var(--sp-1);
  }
  /* The chevron points right; the pair is turned to up and down. */
  .actions :global(.icon-button.up > svg) {
    transform: rotate(-90deg);
  }
  .actions :global(.icon-button.down > svg) {
    transform: rotate(90deg);
  }
  .builtin {
    overflow-wrap: anywhere;
  }
  .when {
    display: block;
  }
  /* A problem belongs to the number above it, not on a line of its own. */
  p.set-problem[id] {
    margin: 0;
    padding-top: 0;
    border-top: 0;
  }

  /* A phone: each button a finger wide. */
  :global([data-phone]) .actions :global(.icon-button) {
    width: 44px;
    height: 44px;
  }
</style>

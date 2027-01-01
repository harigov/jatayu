<script lang="ts">
  // Activity: what is waiting on the person, and the record of what was done
  // and said. It stands where Settings does, opened by the same
  // `panels.settings`, but is no page of it: the bell at the top of the window
  // is the way in. See `docs/plans/activity.md`.
  //
  // Looking clears, but only looking. A notice drawn here is marked seen while
  // the window is in front and the person has just done something in it --
  // chosen the view, come back to the window, pressed a key or a button -- and
  // never because a poll redrew the list: a page left open behind an editor is
  // drawn for nobody. The router stops carrying a must-reach notice on to the
  // phone and a call once it is seen, so one that may be escalating is never
  // marked here by being drawn; an answer settles it, or the row's "Got it".
  // The store keeps itself current by polling while this is on screen.

  import { onMount, untrack } from 'svelte'
  import { APPS, APP_ORDER } from '../../lib/apps'
  import {
    VIEWS,
    isListView,
    placeOfPart,
    searchedBack,
    workingLine,
    type ActivityViewId,
    type Place,
  } from '../../lib/activity/activity'
  import { activity } from '../../lib/activity/activity.svelte'
  import { agent } from '../../lib/assistant/agent.svelte'
  import { assistant } from '../../lib/assistant/assistant.svelte'
  import { isLive, isLookingNow, isWatch, jobs } from '../../lib/assistant/jobs.svelte'
  import { proposals } from '../../lib/assistant/proposals.svelte'
  import { mayEscalate } from '../../lib/notices/notices'
  import { notices, POLL_MS } from '../../lib/notices/notices.svelte'
  import { phone } from '../../lib/phone/phone.svelte'
  import { settingsPartShown } from '../../lib/settings/settings-shown'
  import { app } from '../../lib/state.svelte'
  import { toTopBar, type ListBarSpec } from '../../lib/ui/list-bar'
  import { SEP, type MenuItem } from '../../lib/ui/menu'
  import { windowInFront } from '../../lib/ui/notify.svelte'
  import { panels } from '../../lib/ui/panels.svelte'
  import { pullToRefresh } from '../../lib/ui/pull-refresh'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import AssistantPanes from '../assistant/AssistantPanes.svelte'
  import ChangeLog from '../assistant/ChangeLog.svelte'
  import MailActionsList from '../mail/MailActionsList.svelte'
  import NoticesRow from '../settings/parts/NoticesRow.svelte'
  import SettingsSection from '../settings/SettingsSection.svelte'
  import EmptyState from '../ui/EmptyState.svelte'
  import ListBar from '../ui/ListBar.svelte'
  import Loading from '../ui/Loading.svelte'
  import ActivityDetail from './ActivityDetail.svelte'
  import ActivityList from './ActivityList.svelte'

  // The change log is read at once, so its view can say how many changes can
  // still be put back.
  void assistant.start()
  void assistant.refreshChanges()

  // ── Views ──────────────────────────────────────────────────────────────

  let picked = $state<ActivityViewId>('recent')
  const offered = $derived(VIEWS.filter((v) => settingsPartShown('activity', v.id)))
  const shown = $derived<ActivityViewId>(offered.some((v) => v.id === picked) ? picked : 'recent')

  function choose(view: ActivityViewId) {
    picked = view
    activity.close()
  }

  $effect(() => {
    const view = shown
    if (isListView(view)) untrack(() => activity.show(view))
  })

  /** The notice a tapped notification opened this page on. */
  let focus = $state<string | null>(null)
  /** It is no longer kept: said once the list has been read. */
  let gone = $state(false)

  async function go(place: Place) {
    // "See what it did" elsewhere asks for the change log by way of the store,
    // which still calls it a view of What it did (`assistant.showChanges`).
    const changes = place.view === 'work' && assistant.didView === 'changes'
    if (changes) assistant.didView = 'runs'
    picked = changes ? 'changes' : place.view
    gone = false
    focus = place.notice ?? null
    const id = place.row ?? place.notice
    if (!id) return activity.close()
    if (place.notice) {
      await notices.refresh()
      // Another link may have been followed meanwhile.
      if (focus !== place.notice) return
    }
    await activity.open(id)
    if (place.notice && activity.missing && !notices.byId(place.notice)) {
      activity.close()
      focus = null
      gone = true
    }
  }

  $effect.pre(() => {
    const place = placeOfPart(panels.settingsPart)
    if (!place) return
    panels.settingsPart = null
    untrack(() => void go(place))
  })

  // Read now, and kept current while this page is on screen.
  onMount(() => notices.use())
  onMount(() => activity.mount())
  onMount(() => () => activity.close())

  // ── Needs you, and working now ─────────────────────────────────────────

  /** What waits on the person, most pressing first. */
  const waiting = $derived(notices.needing)
  const suggesting = $derived(
    agent.supported && app.supportsProposals && proposals.pending.length > 0,
  )

  /** The last answer given under Needs you, and what came of it: the row
   *  itself has left the list by then. */
  let answered = $state<string | null>(null)

  function onanswered(label: string, outcome: string) {
    answered = outcome ? `Answered “${label}”. ${outcome}` : `Answered “${label}”.`
  }

  /** Background work and routines under way, one line each. A watch or a
   *  follow asleep between looks is not under way. */
  const working = $derived([
    ...(app.supportsJobs ? jobs.jobs : [])
      .filter(
        (j) =>
          isLive(j) &&
          (j.status !== 'waiting' || (isWatch(j) ? isLookingNow(j) : j.kind.type !== 'follow')),
      )
      .map((j) => ({ id: j.id, line: workingLine(j) })),
    ...(app.supportsRoutines ? assistant.runs : [])
      .filter((r) => r.outcome === 'running')
      .map((r) => ({ id: r.id, line: r.routineName })),
  ])

  // ── The record ─────────────────────────────────────────────────────────

  /** The list on screen is the one this view asks for. */
  const listed = $derived(isListView(shown) && activity.view === shown)
  const rows = $derived(listed ? activity.rows : [])
  const next = $derived(listed ? activity.next : null)
  const loaded = $derived(listed && activity.loaded)
  /** Fewer than were asked for, with more to look through: how far it got is
   *  said. */
  const short = $derived(rows.length < 20)

  const nothing = $derived(
    loaded &&
      !next &&
      rows.length === 0 &&
      (shown !== 'recent' || (waiting.length === 0 && !suggesting && working.length === 0)),
  )

  const EMPTY = {
    recent: 'What Jatayu does and tells you shows here.',
    notifications: 'Notifications from Jatayu, your routines and other AI tools show here.',
    security: 'When Jatayu is used, and changes to who can get in, show here.',
  } as const

  // ── Looking clears ─────────────────────────────────────────────────────

  /**
   * When the person last did something in this window: opened this page,
   * pressed a key or a button, brought the window to the front. A list that
   * lands more than a poll after it is a redraw nobody asked for. Plain, not
   * state: a key press alone is no reason to look again.
   */
  let usedAt = Date.now()
  /** Moves when the window comes to the front again, which is a reason to look. */
  let fronted = $state(0)

  onMount(() => {
    const used = () => (usedAt = Date.now())
    const front = () => {
      used()
      fronted += 1
    }
    const quiet = { capture: true, passive: true } as const
    window.addEventListener('keydown', used, quiet)
    window.addEventListener('pointerdown', used, quiet)
    window.addEventListener('focus', front)
    return () => {
      window.removeEventListener('keydown', used, quiet)
      window.removeEventListener('pointerdown', used, quiet)
      window.removeEventListener('focus', front)
    }
  })

  // Only what is drawn is marked, never "everything", so a notice that arrived
  // while this was being read stays new; and only while somebody is looking,
  // never a notice that may be escalating. A notice's row has the notice's id;
  // one about a run or a job is drawn on that work's row.
  $effect(() => {
    void fronted
    const ids = new Set<string>()
    const runs = new Set<string>()
    const work = new Set<string>()
    if (activity.openId) ids.add(activity.openId)
    if (shown === 'recent') for (const n of waiting) ids.add(n.id)
    for (const row of rows) {
      if (row.kind === 'notice') ids.add(row.id)
      if (row.run) runs.add(row.run)
      if (row.job) work.add(row.job)
    }
    const settings = notices.settings
    const unseen = notices.notices
      .filter(
        (n) =>
          !n.seen &&
          (ids.has(n.id) || (!!n.run && runs.has(n.run)) || (!!n.job && work.has(n.job))) &&
          !mayEscalate(n, settings),
      )
      .map((n) => n.id)
    const ran = assistant.runs.filter((r) => !r.seen && runs.has(r.id))
    const did = jobs.jobs.filter((j) => !j.seen && work.has(j.id)).map((j) => j.id)
    if (unseen.length === 0 && ran.length === 0 && did.length === 0) return
    untrack(() => {
      if (!windowInFront() || Date.now() - usedAt > POLL_MS) return
      if (unseen.length > 0) void notices.markSeen(unseen)
      // The runs' own call marks every one it has read.
      if (ran.length > 0) void assistant.markSeen()
      if (did.length > 0) void jobs.markSeen(did)
    })
  })

  // What each mail list found, or `null` while it is still being read: the
  // lists draw nothing when empty, so the view says so for both.
  let ownMail = $state<number | null>(null)
  let agentMail = $state<number | null>(null)
  const changesShown = $derived(app.supportsRoutines || app.supportsJobs)

  // ── The bar ────────────────────────────────────────────────────────────

  const undoable = $derived(assistant.changes.filter((c) => !c.undoneAt).length)
  const didCount = $derived(
    (app.supportsRoutines ? assistant.unseen : 0) + (app.supportsJobs ? jobs.unseen : 0),
  )

  const appMenu = (): MenuItem[] => [
    { label: 'Any app', checked: activity.appFilter === null, run: () => activity.setApp(null) },
    SEP,
    ...APP_ORDER.filter((s) => app.canShow(s)).map((s) => ({
      label: APPS[s].label,
      checked: activity.appFilter === s,
      run: () => activity.setApp(s),
    })),
  ]

  const filterMenu = (): MenuItem[] => [
    {
      label: 'Failed',
      checked: activity.failedOnly,
      run: () => activity.setFailedOnly(!activity.failedOnly),
    },
    { label: 'App', icon: 'grid', checked: activity.appFilter !== null, items: appMenu() },
  ]

  const inForce = $derived.by(() => {
    const out: NonNullable<ListBarSpec['active']> = []
    const section = APP_ORDER.find((s) => s === activity.appFilter)
    if (section)
      out.push({ id: 'app', label: APPS[section].label, clear: () => activity.setApp(null) })
    if (activity.failedOnly)
      out.push({ id: 'failed', label: 'Failed', clear: () => activity.setFailedOnly(false) })
    if (activity.words.trim())
      out.push({
        id: 'query',
        label: `“${activity.words.trim()}”`,
        clear: () => activity.setWords(''),
      })
    return out
  })

  /** Read again what this page shows, ahead of the next poll. */
  const refresh = () =>
    Promise.all([notices.refresh(), activity.read(), assistant.refreshChanges()])

  const spec = $derived<ListBarSpec>({
    title: 'Activity',
    viewsLabel: 'Activity views',
    views: offered.map((v) => ({
      id: v.id,
      label: v.label,
      on: shown === v.id,
      count:
        v.id === 'recent'
          ? activity.waiting || undefined
          : v.id === 'changes'
            ? undoable || undefined
            : v.id === 'work'
              ? didCount || undefined
              : undefined,
      fresh:
        (v.id === 'recent' && activity.waiting > 0) ||
        (v.id === 'work' && didCount > 0) ||
        undefined,
      run: () => choose(v.id),
    })),
    filter: isListView(shown) && activity.supported ? filterMenu : undefined,
    active: isListView(shown) ? inForce : undefined,
    clear: () => activity.clearFilters(),
    actions: [
      { id: 'close', label: 'Close Activity', icon: 'close', run: () => panels.closeSettings() },
    ],
    more: () => [
      ...(phone.on
        ? [{ label: 'Refresh', icon: 'refresh' as const, run: () => void refresh() }]
        : []),
      { label: 'Mark all as seen', icon: 'tick', run: () => void activity.markAllSeen() },
      {
        label: 'How long it is kept',
        icon: 'clock',
        run: () => panels.openSettings('vault', null, 'Activity'),
      },
    ],
  })

  // A phone says which view it is under the title, whose menu has the rest.
  inTopBar(() => ({
    ...toTopBar(spec),
    detail:
      [shown === 'recent' ? '' : VIEWS.find((v) => v.id === shown)?.label, toTopBar(spec).detail]
        .filter(Boolean)
        .join(' · ') || undefined,
  }))

  // A view starts at its top, whatever the one before it was scrolled to.
  let pane = $state<HTMLElement | null>(null)
  $effect(() => {
    void shown
    if (pane) pane.scrollTop = 0
  })

  const openRow = $derived(activity.openId ? activity.opened : null)
  const openNotice = $derived(activity.openId ? notices.byId(activity.openId) : undefined)
</script>

<div class="shell-stage activity-stage">
  <main class="pane column-page" aria-label="Activity">
    <ListBar {spec} />
    <div class="scroll" bind:this={pane} use:pullToRefresh={{ refresh }}>
      <div class="page-column narrow">
        {#if gone}<p class="said" role="status">That notification is no longer here.</p>{/if}

        {#if shown === 'recent'}
          {#if answered}<p class="said" role="status">{answered}</p>{/if}
          {#if waiting.length > 0}
            <SettingsSection
              title="Needs you"
              info="Questions Jatayu and other AI tools need you to answer. Answer anywhere; the first answer counts."
              plain
            >
              <ul class="asks">
                {#each waiting as n (n.id)}
                  <NoticesRow notice={n} focused={n.id === focus} {onanswered} />
                {/each}
              </ul>
            </SettingsSection>
          {/if}
          {#if suggesting}
            <SettingsSection title="Suggestions" plain>
              <AssistantPanes pane="proposals" />
            </SettingsSection>
          {/if}
          {#if working.length > 0}
            <SettingsSection title="Working now">
              {#each working as w (w.id)}
                <button type="button" class="set-row set-link" onclick={() => choose('work')}>
                  <span class="spinner" aria-hidden="true"></span>
                  <span class="line">{w.line}</span>
                </button>
              {/each}
            </SettingsSection>
          {/if}
        {:else if shown === 'changes'}
          {#if changesShown}<ChangeLog />{/if}
          {#if app.canShow('mail')}
            <div class="lists">
              <MailActionsList kind="assistant" onloaded={(n: number) => (ownMail = n)} />
              <MailActionsList kind="mcp" onloaded={(n: number) => (agentMail = n)} />
            </div>
            {#if ownMail === null || agentMail === null}
              <Loading />
            {:else if ownMail + agentMail === 0 && !changesShown}
              <EmptyState lead="Nothing done with your mail yet." centred={false}>
                {#snippet note()}
                  When Jatayu or another AI tool reads or changes your mail, it shows here with a
                  link to the conversation.
                {/snippet}
              </EmptyState>
            {/if}
          {/if}
        {:else if shown === 'work'}
          <!-- The change log has a view of its own here, so the runs pane's own
               pair of tabs is not drawn. -->
          <AssistantPanes pane="runs" runsOnly />
        {:else if shown === 'security'}
          <p class="said">
            This shows ordinary use. It can’t tell who was at the keyboard or what was only read
            inside an app, and somebody who knows how can copy or change files on an unlocked
            computer without a trace. Lock the screen when you step away.
          </p>
        {/if}

        {#if isListView(shown)}
          {#if !activity.supported}
            <p class="said" role="status">Update Jatayu on your computer to see this.</p>
          {:else}
            {#if activity.problem}
              <p class="said" role="alert">{activity.problem}</p>
            {/if}
            {#if !loaded}
              <Loading />
            {/if}
            <ActivityList
              {rows}
              folding={shown === 'recent'}
              openId={activity.openId}
              onopen={(id: string) => void activity.open(id)}
            />
            {#if nothing && !activity.problem}
              {#if activity.filtered}
                <EmptyState lead="Nothing matches." centred={false} />
              {:else}
                <EmptyState lead="Nothing yet." centred={false}>
                  {#snippet note()}{EMPTY[isListView(shown) ? shown : 'recent']}{/snippet}
                </EmptyState>
              {/if}
            {:else if next}
              <div class="more">
                {#if short}<span class="said">{searchedBack(next.at)}</span>{/if}
                <button
                  class="btn btn-sm btn-outline"
                  disabled={activity.older}
                  onclick={() => void activity.earlier()}
                >
                  {short ? 'Search earlier' : 'Show earlier'}
                </button>
              </div>
            {/if}
          {/if}
        {/if}
      </div>
    </div>
  </main>

  {#if activity.openId}
    {#key activity.openId}
      <ActivityDetail
        row={openRow}
        notice={openNotice}
        missing={activity.missing || !activity.supported}
        onclose={() => activity.close()}
        onchanged={() => void activity.read()}
      />
    {/key}
  {/if}
</div>

<style>
  /* The stage holds the list and, beside it, the row that is open; a phone's
     open row lies over the list. */
  .activity-stage {
    position: relative;
  }
  .pane {
    /* As tall as the stage by a stated height, not stretched: see
       `.shell-stage` in app.css. */
    height: 100%;
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  /* The pull's arrow is placed against it. */
  :global([data-phone]) .pane {
    position: relative;
  }
  .pane > .scroll {
    flex: 1;
    min-height: 0;
  }
  .said {
    margin: 0;
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    color: var(--fg-muted);
  }
  .asks {
    display: grid;
    gap: var(--sp-2);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .lists {
    display: contents;
  }
  .set-row {
    justify-content: flex-start;
    gap: var(--sp-3);
  }
  .line {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .more {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: center;
    gap: var(--sp-3);
  }
  :global([data-phone]) .more .btn {
    min-height: 44px;
  }
</style>

<script lang="ts">
  // Settings → Activity: what is waiting on an answer, and looking back at
  // what was done and said. Nothing here is chosen; how things reach the
  // person is Notifications'. See `docs/plans/notices.md`.
  //
  // Not a pane of the Assistant app (its panes are pinned to four), and not
  // the window's own banners -- those are `Notices.svelte`, which is about
  // the window, not the person.
  //
  // Looking clears, but only looking. A notice drawn under Needs you or
  // Recent is marked seen while the window is in front and the person has
  // just done something in it -- chosen the tab, come back to the window,
  // pressed a key or a button -- and never because a poll redrew the list:
  // a page left open behind an editor is drawn for nobody. The router stops
  // carrying a must-reach notice on to the phone and a call once it is seen,
  // so one that may be escalating is never marked here by being drawn; an
  // answer settles it, or the row's "Got it". The store keeps itself current
  // by polling while this or the rail is on screen.

  import { onMount, untrack } from 'svelte'
  import { agent } from '../../../lib/assistant/agent.svelte'
  import { assistant } from '../../../lib/assistant/assistant.svelte'
  import { jobs } from '../../../lib/assistant/jobs.svelte'
  import { mayEscalate, needsYou, noticeOfPart } from '../../../lib/notices/notices'
  import { notices, POLL_MS } from '../../../lib/notices/notices.svelte'
  import { windowInFront } from '../../../lib/ui/notify.svelte'
  import { panels } from '../../../lib/ui/panels.svelte'
  import { proposals } from '../../../lib/assistant/proposals.svelte'
  import { settingsParts } from '../../../lib/settings/settings-map'
  import { settingsPartShown } from '../../../lib/settings/settings-shown'
  import { takesPart } from '../../../lib/settings/settings-part.svelte'
  import { app } from '../../../lib/state.svelte'
  import { shownTab } from '../../../lib/ui/subtabs'
  import type { Notice } from '../../../lib/types'
  import AssistantPanes from '../../assistant/AssistantPanes.svelte'
  import ChangeLog from '../../assistant/ChangeLog.svelte'
  import EmptyState from '../../ui/EmptyState.svelte'
  import Loading from '../../ui/Loading.svelte'
  import MailActionsList from '../../mail/MailActionsList.svelte'
  import NoticesRow from '../parts/NoticesRow.svelte'
  import SubTabs from '../../ui/SubTabs.svelte'
  import SettingsSection from '../SettingsSection.svelte'

  // The change log is read at once, so its tab can say how many changes can
  // still be put back.
  void assistant.start()
  void assistant.refreshChanges()

  const waitingCount = $derived(
    notices.needsYouCount + (app.supportsProposals ? proposals.unseen : 0),
  )
  const didCount = $derived(
    (app.supportsRoutines ? assistant.unseen : 0) + (app.supportsJobs ? jobs.unseen : 0),
  )
  const undoable = $derived(assistant.changes.filter((c) => !c.undoneAt).length)

  const tabs = $derived(
    settingsParts('activity')
      .filter((p) => settingsPartShown('activity', p.id))
      .map((p) => ({
        ...p,
        count: p.id === 'needs' ? waitingCount : p.id === 'did' ? didCount : undefined,
      }))
      .map((p) => (p.id === 'changes' ? { ...p, count: undoable } : p)),
  )

  let picked = $state('needs')
  takesPart(
    settingsParts('activity').map((p) => p.id),
    (id) => (picked = id),
  )
  const sub = $derived(shownTab(tabs, picked))

  // "See what it did" elsewhere asks for the change log by way of the store,
  // which still calls it a view of What it did (`assistant.showChanges`).
  $effect(() => {
    if (sub !== 'did' || assistant.didView !== 'changes') return
    untrack(() => {
      picked = 'changes'
      assistant.didView = 'runs'
    })
  })

  /** The notice a tapped notification opened this page on. */
  let focus = $state<string | null>(null)
  /** It is no longer kept: said once the list has been read. */
  let gone = $state(false)

  /** Show `id`'s row, on the tab it belongs to. */
  async function show(id: string) {
    focus = id
    gone = false
    await notices.refresh()
    const n = notices.byId(id)
    if (n) picked = needsYou(n) ? 'needs' : 'recent'
    else {
      gone = true
      focus = null
    }
  }

  // A notification's tap opens the page on that notice's own row.
  $effect(() => {
    const id = noticeOfPart(panels.settingsPart)
    if (!id) return
    panels.settingsPart = null
    untrack(() => void show(id))
  })

  // Read now, and kept current while this page is on screen.
  onMount(() => notices.use())

  /** What waits on the person, most pressing first. */
  const waiting = $derived(notices.needing)
  /** Everything kept, newest first -- whether it needs them or not. */
  const recent = $derived(
    [...notices.notices].sort((a: Notice, b: Notice) => b.createdAt.localeCompare(a.createdAt)),
  )

  /** The last answer given under Needs you, and what came of it: the row
   *  itself has left the list by then. */
  let answered = $state<string | null>(null)

  function onanswered(label: string, outcome: string) {
    answered = outcome ? `Answered “${label}”. ${outcome}` : `Answered “${label}”.`
  }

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

  // Looking clears. Only what is drawn is marked, never "everything", so a
  // notice that arrived while this was being read stays new; and only while
  // somebody is looking, never a notice that may be escalating.
  $effect(() => {
    void fronted
    if (sub !== 'needs' && sub !== 'recent') return
    const shown = sub === 'needs' ? waiting : recent
    const settings = notices.settings
    const unseen = shown.filter((n) => !n.seen && !mayEscalate(n, settings)).map((n) => n.id)
    if (unseen.length === 0) return
    untrack(() => {
      if (!windowInFront() || Date.now() - usedAt > POLL_MS) return
      void notices.markSeen(unseen)
    })
  })

  // What each mail list found, or `null` while it is still being read: the
  // lists draw nothing when empty, so the tab says so for both.
  let ownMail = $state<number | null>(null)
  let agentMail = $state<number | null>(null)
</script>

{#if tabs.length > 1}
  <SubTabs {tabs} bind:value={() => sub, (v: string) => (picked = v)} label="Activity sections" />
{/if}

{#if sub === 'needs'}
  <SettingsSection
    title="Questions"
    info="What the assistant and the helpers it follows are waiting on you for. An answer given here counts the same as one aloud, on your phone or on the panel. The first one wins."
    plain
  >
    <div class="stack">
      {#if gone}<p class="said" role="status">That notice is no longer kept.</p>{/if}
      {#if answered}<p class="said" role="status">{answered}</p>{/if}
      {#if !notices.loaded}
        <Loading />
      {:else if waiting.length === 0}
        <div class="set-card">
          <p class="set-pad set-empty">
            Nothing needs you. A question waits here, as well as wherever it reached you.
          </p>
        </div>
      {:else}
        <ul class="rows">
          {#each waiting as n (n.id)}
            <NoticesRow notice={n} focused={n.id === focus} {onanswered} />
          {/each}
        </ul>
      {/if}
    </div>
  </SettingsSection>
  {#if agent.supported && app.supportsProposals}
    <SettingsSection title="Proposals" plain>
      <AssistantPanes pane="proposals" />
    </SettingsSection>
  {/if}
{:else if sub === 'did'}
  <!-- The change log has a tab of its own here, so the runs pane's own pair
       of tabs is not drawn. -->
  <div class="runs">
    <AssistantPanes pane="runs" runsOnly />
  </div>
{:else if sub === 'changes'}
  <ChangeLog />
{:else if sub === 'mail'}
  <div class="lists">
    <MailActionsList kind="assistant" onloaded={(n: number) => (ownMail = n)} />
    <MailActionsList kind="mcp" onloaded={(n: number) => (agentMail = n)} />
  </div>
  {#if ownMail === null || agentMail === null}
    <Loading />
  {:else if ownMail + agentMail === 0}
    <EmptyState lead="Nothing done with mail yet." centred={false}>
      {#snippet note()}
        Whatever the assistant or a connected agent does with your mail is listed here, newest
        first, each with a way into the thread.
      {/snippet}
    </EmptyState>
  {/if}
{:else}
  <SettingsSection
    title="Recent notices"
    note="From every source, with where each went and how it ended."
    plain
  >
    <div class="stack">
      {#if gone}<p class="said" role="status">That notice is no longer kept.</p>{/if}
      {#if !notices.loaded}
        <Loading />
      {:else if recent.length === 0}
        <EmptyState lead="Nothing yet." centred={false}>
          {#snippet note()}
            What the assistant, your routines and the helpers it follows tell you is listed here.
          {/snippet}
        </EmptyState>
      {:else}
        <ul class="rows">
          {#each recent as n (n.id)}
            <NoticesRow notice={n} recent focused={n.id === focus} />
          {/each}
        </ul>
      {/if}
    </div>
  </SettingsSection>
{/if}

<style>
  .stack {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  .said {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  .rows {
    display: grid;
    gap: var(--sp-2);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .lists {
    display: contents;
  }
</style>

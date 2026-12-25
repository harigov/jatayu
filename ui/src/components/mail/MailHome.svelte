<script lang="ts">
  // The mail home: what the reading pane shows when nothing is open. A board
  // of Mail's own cards -- counts that open their lists, a fortnight of
  // arrivals, the noisiest senders, one-click suggestions and a short "worth a
  // look" list (`MailPanel.svelte` draws them, and they can be rearranged,
  // added and taken off like the Overview's) -- and under it what the tidy
  // pass did today.

  import { onMount } from 'svelte'
  import { mailBoard } from '../../lib/boards/board.svelte'
  import type { Widget } from '../../lib/boards/dashboard'
  import { mailPanelHasContent, tidiedLine } from '../../lib/mail/mailhome'
  import { mailHome } from '../../lib/mail/mailhome.svelte'
  import { mail } from '../../lib/mail/mail.svelte'
  import { sorting } from '../../lib/mail/sorting.svelte'
  import { handle } from '../../lib/state.svelte'
  import BoardGrid from '../boards/BoardGrid.svelte'
  import BoardTools from '../boards/BoardTools.svelte'
  import { phone } from '../../lib/phone/phone.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import PaneHeader from '../ui/PaneHeader.svelte'
  import Loading from '../ui/Loading.svelte'

  /** Where the overview was asked for, the way to put it away. */
  const { onclose }: { onclose?: () => void } = $props()

  const data = $derived(mailHome.data)
  const tidied = $derived(data?.tidied ?? null)

  let adding = $state(false)
  let ready = $state(false)
  let busy = $state(false)

  onMount(() => {
    ready = true
  })

  // Load once on arrival, then reload quietly when the mail underneath
  // moves -- a thread read or archived, a count changing, the category list
  // saved -- a moment after it settles, without ever putting a spinner over a
  // page that already has something to show.
  let primed = false
  $effect(() => {
    if (!ready) return
    void mail.threads.length
    void mail.unreadCounts.size
    void mail.followUps.length
    void mail.invites.length
    void sorting.view
    if (!primed) {
      primed = true
      void mailHome.refresh({ quiet: true })
      return
    }
    mailHome.refreshSoon()
  })

  async function undoLastTidy(run: string) {
    if (busy) return
    busy = true
    try {
      await sorting.undoTidy(run)
      await mail.refresh()
      await mailHome.refresh({ quiet: true })
    } catch (e) {
      await handle(e)
    } finally {
      busy = false
    }
  }
</script>

<div class="mail-home column-page">
  {#if !phone.on}
    <PaneHeader title="Overview">
      <div class="tools">
        {#if data}<BoardTools board={mailBoard} bind:adding />{/if}
        {#if onclose}<IconButton icon="close" label="Close the overview" onclick={onclose} />{/if}
      </div>
    </PaneHeader>
  {/if}
  <div class="scroll">
    <div class="page-column">
      {#if !data}
        {#if mailHome.error}
          <div class="state">
            <p class="quiet">Couldn’t load your mail overview. {mailHome.error}</p>
            <button class="btn btn-outline" onclick={() => void mailHome.refresh()}
              >Try again</button
            >
          </div>
        {:else}
          <Loading label="Loading your mail…" centred />
        {/if}
      {:else}
        <!-- A phone's are rows of its top bar's ⋯. -->
        {#if phone.on}<BoardTools board={mailBoard} bind:adding />{/if}
        <BoardGrid
          board={mailBoard}
          bind:adding
          visible={(w: Widget) => mailPanelHasContent(w.type, data)}
        />

        {#if tidied && tidied.today > 0}
          {@const runId = tidied.lastRun}
          <div class="tidied" role="status">
            <span>{tidiedLine(tidied)}</span>
            {#if runId}
              <span aria-hidden="true">·</span>
              <button class="link" disabled={busy} onclick={() => void undoLastTidy(runId)}
                >Undo</button
              >
            {/if}
          </div>
        {/if}
      {/if}
    </div>
  </div>
</div>

<style>
  .mail-home {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--bg);
  }
  .tools {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
    margin-left: auto;
  }
  .tools :global(.board-tools) {
    margin: 0;
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  .state {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--sp-3);
    padding: var(--sp-6) 0;
  }
  .tidied {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .tidied .link {
    color: var(--accent);
    font-weight: 500;
  }
  .tidied .link:hover {
    text-decoration: underline;
  }
</style>

<script lang="ts">
  // What the assistant is waiting on you for, at the top of Home.
  //
  // Everything it prepared and did not do is a proposal -- a task, time on
  // the calendar, a note, a routine, a skill, a memory, mail to send -- and
  // each app draws its own where the record would go: a task at the foot of
  // its list, a block on the grid. That is the right place to answer one
  // while you are there, and the wrong place to find them all: nothing said
  // how many were waiting or where. So they are gathered here as well, with
  // the same two answers, beside the other thing that waits on a word from
  // you -- what it has noticed about you and wants to know is true.
  //
  // Drawn only when something is waiting, so a page with nothing to answer
  // looks the way it was arranged. Not a card in the grid: it would have to
  // be added, could be removed, and would sit wherever it was put; this is
  // the one part of the page that is about now.

  import { assistant } from '../../lib/assistant/assistant.svelte'
  import { groupMemories, PROPOSAL_KIND_LABELS } from '../../lib/assistant/dream'
  import { panels } from '../../lib/ui/panels.svelte'
  import { library } from '../../lib/library/library.svelte'
  import { proposals, recordAs } from '../../lib/assistant/proposals.svelte'
  import { app } from '../../lib/state.svelte'
  import { PROPOSAL_KINDS } from '../../lib/types'
  import type { Section } from '../../lib/apps'
  import type { Proposal, ProposalKind } from '../../lib/types'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import InfoTip from '../settings/InfoTip.svelte'
  import OutboxAlert from '../mail/OutboxAlert.svelte'
  import ProposalGhost from '../assistant/ProposalGhost.svelte'

  // Fresh every time the Overview opens: a proposal a dream made overnight
  // is what this is for, and a list loaded yesterday would not have it. Only
  // what is drawn here, and only where there is an assistant to have made it.
  if (proposals.enabled) {
    void proposals.refresh()
    void assistant.refreshMemories()
  }

  /** Every one of them drawn, not just the first few. */
  let all = $state(false)
  let hidden = $state(false)

  /** The app a proposal's record lands in; the assistant's own kinds have none to switch off. */
  const TARGET: Partial<Record<ProposalKind, Section>> = {
    task: 'todo',
    block: 'calendar',
    note: 'notes',
    mail: 'mail',
    log: 'library',
  }

  // A proposal for an app that is switched off is not asked about here: its
  // answer would land in an app nobody is looking at.
  const groups = $derived(
    PROPOSAL_KINDS.filter((kind) => {
      const target = TARGET[kind]
      return !target || app.canShow(target)
    })
      .map((kind) => ({ kind, rows: proposals.forKind(kind) }))
      .filter((g) => g.rows.length > 0),
  )
  const noticed = $derived(groupMemories(assistant.memories).noticed)
  const count = $derived(groups.reduce((n, g) => n + g.rows.length, 0) + noticed.length)
  /** Rows drawn before "Show all": enough to answer a few on the way past, and
   *  not so many that a night's worth of proposals is the whole of the page.
   *  Each group gives its first before any gives its second. */
  const most = 3
  const folded = $derived(!all && count > most + 1)
  const shares = $derived.by(() => {
    const sizes: number[] = [...groups.map((g) => g.rows.length), noticed.length]
    if (!folded) return sizes
    const share = sizes.map(() => 0)
    let left = most
    while (left > 0) {
      for (let i = 0; i < sizes.length && left > 0; i++) {
        if (share[i]! < sizes[i]!) {
          share[i]!++
          left--
        }
      }
    }
    return share
  })
  /** The groups with something to draw, and how much of each. */
  const drawn = $derived(
    groups
      .map((g, i) => ({ kind: g.kind, rows: g.rows.slice(0, shares[i]) }))
      .filter((g) => g.rows.length > 0),
  )
  const noticedDrawn = $derived(noticed.slice(0, shares[groups.length]))

  // What is drawn here has been looked at, the rule every other place a
  // proposal is drawn follows -- and what clears it from the app bar's count.
  $effect(() => {
    if (hidden) return
    const looked = drawn.flatMap((g) => g.rows)
    if (looked.some((p) => !p.seen)) void proposals.markSeen(looked)
  })

  /** Open a proposal's record where it lives, in its own app's editor. */
  function open(p: Proposal) {
    switch (p.kind) {
      case 'task':
        void app.goTo('todo')
        break
      case 'block':
        void app.goTo('calendar')
        break
      case 'note':
        void app.goTo('notes')
        break
      case 'mail':
        void app.goTo('mail')
        break
      case 'memory':
        panels.openSettings('memory')
        break
      case 'routine':
        panels.openSettings('routines')
        break
      case 'skill':
        panels.openSettings('skills')
        break
      case 'log':
        void openPerson(p)
        break
    }
  }

  /** A catch-up's person, on the Contacts shelf, once there is one to open. */
  async function openPerson(p: Proposal) {
    const value = recordAs(p, 'log')
    if (!(await app.goTo('library'))) return
    if (value && !value.newContact) await library.open(value.log.itemId)
  }
</script>

<!-- Mail that is not going out is not a proposal, and not for a fold to hide. -->
<OutboxAlert />

{#if proposals.enabled && count > 0}
  <section class="attention" aria-label="Needs you">
    <header>
      <h2>Needs you</h2>
      <InfoTip
        label="Needs you"
        text="What Jatayu suggests or wants to check with you. Suggestions wait until you accept them."
      />
      <span class="count">{count}</span>
      <span class="spacer"></span>
      <button class="link answered" onclick={() => panels.openSettings('proposals')}>
        <span class="desktop-only">Recently answered</span>
        <span class="phone-only">Answered</span>
      </button>
      <IconButton
        class={hidden ? 'fold' : 'fold down'}
        size="small"
        icon="chevron"
        label={hidden ? 'Show suggestions' : 'Hide suggestions'}
        aria-expanded={!hidden}
        onclick={() => (hidden = !hidden)}
      />
    </header>

    {#if !hidden}
      <div class="groups">
        {#each drawn as g (g.kind)}
          <div class="group">
            <h3>{PROPOSAL_KIND_LABELS[g.kind]}</h3>
            {#each g.rows as p (p.id)}
              <ProposalGhost
                proposal={p}
                confirm={p.kind === 'memory'}
                color="var(--accent)"
                onopen={() => open(p)}
              />
            {/each}
          </div>
        {/each}

        {#if noticedDrawn.length > 0}
          <div class="group">
            <h3>What Jatayu noticed about you</h3>
            {#each noticedDrawn as memory (memory.id)}
              <div class="noticed">
                <span class="spark"><Icon name="sparkle" size={14} /></span>
                <span class="text">{memory.text}</span>
                <span class="answers">
                  <button
                    class="answer yes"
                    aria-label="That’s true"
                    onclick={() => void assistant.answerNoticed(memory.id, 'confirmed')}
                  >
                    <Icon name="tick" size={15} />
                  </button>
                  <button
                    class="answer"
                    aria-label="Not true"
                    onclick={() => void assistant.answerNoticed(memory.id, 'rejected')}
                  >
                    <Icon name="close" size={15} />
                  </button>
                </span>
              </div>
            {/each}
          </div>
        {/if}
      </div>
      {#if folded || all}
        <button class="link more" onclick={() => (all = !all)}>
          {all ? 'Show fewer' : `Show all ${count}`}
        </button>
      {/if}
    {/if}
  </section>
{/if}

<style>
  /* A card among the page's cards, not an alarm above them: what is in it is
     worth a look, and nothing in it is wrong. */
  .attention {
    margin-bottom: var(--sp-4);
    padding: var(--sp-4) var(--sp-5) var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--bg-raised);
    box-shadow: var(--edge);
  }

  header {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-height: var(--ctl-sm);
  }

  h2 {
    margin: 0;
    font-size: var(--text-base);
    font-weight: 600;
  }

  .count {
    color: var(--fg-subtle);
    font-size: var(--text-base);
    font-variant-numeric: tabular-nums;
  }

  .spacer {
    flex: 1;
  }

  /* Open is the usual state here, so it does not wear the pressed-in back an
     open menu's button does. */
  header :global(.fold[aria-expanded='true']:not(:hover)) {
    background: none;
  }
  /* The icon set's one chevron points right; an open section points down. */
  header :global(.fold.down > svg) {
    rotate: 90deg;
  }

  /* Columns rather than a grid: the groups are of very different heights, and
     a grid's rows left a hole under every short one. */
  .groups {
    columns: 2 24rem;
    column-gap: var(--sp-8);
    margin-top: var(--sp-2);
  }

  .group {
    break-inside: avoid;
    min-width: 0;
    padding-bottom: var(--sp-3);
  }

  h3 {
    margin: 0;
    padding: var(--sp-1) 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    font-weight: 500;
  }

  .link {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .link:hover {
    color: var(--fg);
  }

  .more {
    min-height: var(--ctl-sm);
    color: var(--accent);
    font-weight: 500;
  }

  /* The same row a proposal is -- see `ProposalGhost` -- with its own two
     words for an answer. */
  .noticed {
    display: flex;
    align-items: baseline;
    gap: var(--sp-2);
    padding: 6px 0;
  }
  .spark {
    flex: none;
    align-self: flex-start;
    margin-top: 3px;
    color: var(--wing-ink);
  }
  .noticed .text {
    flex: 1;
    min-width: 0;
    font-size: var(--text-base);
    line-height: var(--leading-snug);
  }
  .answers {
    display: flex;
    flex: none;
    align-self: flex-start;
    gap: 2px;
  }
  .answer {
    display: grid;
    place-items: center;
    width: var(--ctl-sm);
    height: var(--ctl-sm);
    border-radius: 50%;
    color: var(--fg-subtle);
  }
  .answer.yes {
    background: var(--bg-active);
    color: var(--fg);
  }
  .answer:hover {
    background: color-mix(in oklab, var(--fg) 12%, transparent);
    color: var(--fg);
  }
  .answer.yes:hover {
    background: var(--accent);
    color: var(--fg-on-accent);
  }

  /* A phone: the heading on one line, and the controls finger-sized. */
  :global([data-phone]) .attention {
    padding: var(--sp-3) var(--sp-4);
  }
  :global([data-phone]) h2,
  :global([data-phone]) .answered {
    white-space: nowrap;
  }
  :global([data-phone]) .attention .answered,
  :global([data-phone]) .attention .more {
    display: inline-flex;
    align-items: center;
    min-height: 40px;
  }
  :global([data-phone]) .answers {
    gap: var(--sp-1);
  }
  :global([data-phone]) .answer {
    width: 36px;
    height: 36px;
  }
</style>

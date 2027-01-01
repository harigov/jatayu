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
  import { groupMemories } from '../../lib/assistant/dream'
  import { panels } from '../../lib/ui/panels.svelte'
  import { library } from '../../lib/library/library.svelte'
  import { proposals, recordAs } from '../../lib/assistant/proposals.svelte'
  import { app } from '../../lib/state.svelte'
  import { PROPOSAL_KINDS } from '../../lib/types'
  import type { Section } from '../../lib/apps'
  import type { Memory, Proposal, ProposalKind } from '../../lib/types'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import InfoTip from '../ui/InfoTip.svelte'
  import OutboxAlert from '../mail/OutboxAlert.svelte'
  import ProposalGhost from '../assistant/ProposalGhost.svelte'
  import { handedOver } from '../../lib/shell/handed-over'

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
   *  not so many that a night's worth of proposals is the whole of the page. */
  const most = 3
  const folded = $derived(!all && count > most + 1)

  type Row = { kind: ProposalKind; proposal: Proposal } | { kind: 'noticed'; memory: Memory }

  /** One list. Folded, each kind gives its first before any gives its second,
   *  so three rows are three different things; unfolded, a kind is together. */
  const rows = $derived.by(() => {
    const kinds: Row[][] = groups.map((g) => g.rows.map((proposal) => ({ kind: g.kind, proposal })))
    kinds.push(noticed.map((memory) => ({ kind: 'noticed', memory })))
    if (!folded) return kinds.flat()
    const picked: Row[] = []
    for (let i = 0; picked.length < most; i++) {
      for (const list of kinds) if (list[i] && picked.length < most) picked.push(list[i]!)
    }
    return picked
  })

  /** What a row is, in the word that begins the line under it. */
  const KIND: Record<ProposalKind, string> = {
    task: 'Task',
    block: 'Time',
    note: 'Note',
    mail: 'Mail',
    routine: 'Routine',
    skill: 'Skill',
    memory: 'To remember',
    log: 'Catch-up',
  }

  // What is drawn here has been looked at, the rule every other place a
  // proposal is drawn follows -- and what clears it from the app bar's count.
  $effect(() => {
    if (hidden) return
    const looked = rows.flatMap((r) => (r.kind === 'noticed' ? [] : [r.proposal]))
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
    if (value && !value.newContact && handedOver('library', `item:${value.log.itemId}`)) return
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
      <span class="count">{count}</span>
      <InfoTip
        label="Needs you"
        text="What Jatayu suggests or wants to check with you. Suggestions wait until you accept them."
      />
      <span class="spacer"></span>
      <button class="link answered" onclick={() => panels.openSettings('proposals')}>
        Handled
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
      <ul class="rows">
        {#each rows as r (r.kind === 'noticed' ? r.memory.id : r.proposal.id)}
          <li>
            {#if r.kind === 'noticed'}
              <div class="noticed">
                <span class="spark"><Icon name="sparkle" size={14} /></span>
                <span class="text">
                  {r.memory.text}
                  <span class="why">Noticed about you. Is it true?</span>
                </span>
                <span class="answers">
                  <button
                    class="answer yes"
                    aria-label="That’s true"
                    onclick={() => void assistant.answerNoticed(r.memory.id, 'confirmed')}
                  >
                    <Icon name="tick" size={15} />
                  </button>
                  <button
                    class="answer"
                    aria-label="Not true"
                    onclick={() => void assistant.answerNoticed(r.memory.id, 'rejected')}
                  >
                    <Icon name="close" size={15} />
                  </button>
                </span>
              </div>
            {:else if 'proposal' in r}
              {@const proposal = r.proposal}
              <ProposalGhost
                {proposal}
                kind={KIND[r.kind]}
                confirm={r.kind === 'memory'}
                color="var(--accent)"
                onopen={() => open(proposal)}
              />
            {/if}
          </li>
        {/each}
      </ul>
      {#if folded || all}
        <button class="link more" onclick={() => (all = !all)}>
          {all ? 'Show fewer' : 'Show all'}
        </button>
      {/if}
    {/if}
  </section>
{/if}

<style>
  /* A card among the page's cards, not an alarm above them: what is in it is
     worth a look, and nothing in it is wrong. */
  .attention {
    padding: var(--sp-4) var(--sp-5) var(--sp-3);
    border: 1px solid var(--card-line);
    border-top-color: var(--card-edge);
    border-radius: var(--radius-lg);
    background: var(--bg-raised);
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
    color: var(--fg-subtle);
  }
  /* The icon set's one chevron points right; an open section points down. */
  header :global(.fold.down > svg) {
    rotate: 90deg;
  }

  /* One under another, with a hairline between: read down, answer down. */
  .rows {
    margin: var(--sp-1) 0 0;
    padding: 0;
    list-style: none;
  }
  .rows > li {
    padding: var(--sp-1) 0;
  }
  .rows > li + li {
    border-top: 1px solid color-mix(in oklab, var(--border) 60%, transparent);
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
  .noticed .why {
    display: block;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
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

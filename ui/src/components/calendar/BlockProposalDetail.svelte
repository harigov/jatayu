<script lang="ts">
  // A pending block proposal, open in the rail in place of a real block.
  //
  // The same shape as `TaskProposalDetail`: a local draft, nothing
  // autosaved, and accepting is the one write. Times are edited as clocks on
  // the day the block already proposes -- moving it to a different *day* is
  // what dragging the ghost on the grid is for.

  import { calendar } from '../../lib/calendar/calendar.svelte'
  import { declineItems, edited, proposals, recordAs } from '../../lib/assistant/proposals.svelte'
  import { dayHeading, formatMinutes, toLocalTimeValue } from '../../lib/format'
  import { instantAt, minutesBetween } from '../../lib/time'
  import { phone } from '../../lib/phone/phone.svelte'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import type { ActionPaneSpec } from '../../lib/ui/action-pane'
  import DetailShell from '../ui/DetailShell.svelte'
  import Icon from '../ui/Icon.svelte'
  import Prop from '../ui/Prop.svelte'
  import TimeField from '../ui/TimeField.svelte'
  import type { DeclineReason, Proposal, TimeBlock } from '../../lib/types'

  let { proposal }: { proposal: Proposal } = $props()

  // A phone shows the proposal over the grid, with the way back in its top bar.
  inTopBar(() => ({ back: { label: 'Calendar', run: () => calendar.closeProposal() } }))

  const original = $derived(recordAs(proposal, 'block'))

  let draft = $state<TimeBlock | null>(null)
  let openId = $state<string | null>(null)
  $effect(() => {
    if (proposal.id !== openId) {
      openId = proposal.id
      draft = original ? { ...original } : null
    }
  })

  const changed = $derived.by(() => {
    if (!draft || !original) return false
    return JSON.stringify(draft) !== JSON.stringify(original)
  })

  const busy = $derived(proposals.isBusy(proposal.id))

  function patch(changes: Partial<TimeBlock>) {
    if (!draft) return
    draft = { ...draft, ...changes }
  }

  /** Move a clock field, holding the day the proposal already names. */
  function setClock(id: string | null, field: 'start' | 'end', value: string) {
    // `id` is the proposal the field was drawn for: a time still being typed
    // when another is opened is not that one's.
    if (!draft || id !== openId || id !== proposal.id) return
    const [h, m] = value.split(':').map(Number)
    if (h === undefined || m === undefined) return
    patch({ [field]: instantAt(draft.localDate, h * 60 + m) })
  }

  function clockValue(ts: string): string {
    return toLocalTimeValue(new Date(ts))
  }

  async function accept() {
    if (!draft) return
    // A snapshot, not the live `$state` proxy -- see `TaskProposalDetail`'s
    // own note on why.
    const closed = changed
      ? await proposals.accept(proposal, edited('block', $state.snapshot(draft)))
      : await proposals.accept(proposal)
    if (closed) calendar.closeProposal()
  }

  async function decline(reason: DeclineReason | null) {
    await proposals.decline(proposal, reason)
    calendar.closeProposal()
  }

  // Add it to the calendar, or turn it down for a reason. Nothing to ask yet,
  // so no voice.
  const spec = $derived<ActionPaneSpec>({
    // A phone's way back is in its top bar.
    back: phone.on ? undefined : { label: 'Close', run: () => calendar.closeProposal() },
    main: {
      id: 'accept',
      label: changed ? 'Save and add' : 'Add',
      icon: 'tick',
      disabled: busy,
      run: () => void accept(),
    },
    actions: [
      {
        id: 'dismiss',
        label: 'Dismiss',
        icon: 'close',
        disabled: busy,
        menu: () => declineItems(decline),
      },
    ],
  })
</script>

{#if draft}
  {@const colour = calendar.colorOfBlock(draft)}
  <DetailShell {spec} label="Actions for this suggestion">
    <div class="panel scroll" style="--c: {colour}">
      <header class="phead">
        <span class="badge"><Icon name="sparkle" size={12} /> Suggested time block</span>
      </header>

      {#if proposal.why}<p class="why">{proposal.why}</p>{/if}

      <input
        class="titlefield"
        class:named={draft.subject.type !== 'adhoc'}
        aria-label="Title"
        placeholder={calendar.titleOfBlock(draft)}
        value={draft.title}
        oninput={(e) => patch({ title: e.currentTarget.value })}
      />

      <div class="props">
        <Prop label="Date">
          <!-- The length is one word to the wrap: "1h 30m" is not split. -->
          <span class="date"
            >{dayHeading(new Date(draft.start))} · {formatMinutes(
              minutesBetween(draft.start, draft.end),
            ).replace(/ /g, '\u00a0')}</span
          >
        </Prop>
        <!-- Fields of their own for each proposal, so that what is half typed
             in one is never carried to the next. -->
        {#each [openId] as drawn (drawn)}
          <Prop label="From" for="from-{drawn}">
            <TimeField
              id="from-{drawn}"
              class="field-quiet"
              step={15}
              required
              value={clockValue(draft.start)}
              onchange={(v: string) => setClock(drawn, 'start', v)}
            />
          </Prop>
          <Prop label="To" for="to-{drawn}">
            <TimeField
              id="to-{drawn}"
              class="field-quiet"
              step={15}
              required
              value={clockValue(draft.end)}
              onchange={(v: string) => setClock(drawn, 'end', v)}
            />
          </Prop>
        {/each}
        {#if draft.subject.type === 'task'}
          {@const task = calendar.taskOf(draft.subject.id)}
          <Prop label="Task"><span>{task?.title ?? 'A task'}</span></Prop>
        {:else if draft.subject.type === 'project'}
          {@const project = calendar.projectOf(draft.subject.id)}
          <Prop label="Project">
            <span>{project?.icon ?? ''} {project?.name ?? 'A project'}</span>
          </Prop>
        {/if}
      </div>

      <textarea
        class="field notes"
        rows="3"
        placeholder="Notes"
        value={draft.notes}
        oninput={(e) => patch({ notes: e.currentTarget.value })}
      ></textarea>
    </div>
  </DetailShell>
{/if}

<style>
  .panel {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding: var(--sp-4) var(--sp-4) var(--fab-clear);
  }

  .phead {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
  }
  .badge {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: var(--text-sm);
    font-weight: 500;
    color: var(--fg-muted);
  }
  .badge :global(svg) {
    color: var(--wing-ink);
  }
  /* A block, so a second line starts where the first did. */
  .date {
    display: block;
  }
  .why {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }

  .titlefield {
    width: 100%;
    border: none;
    background: none;
    padding: 0;
    font-size: var(--text-lg);
    font-weight: 600;
    letter-spacing: var(--track-title);
    user-select: text;
  }
  .titlefield::placeholder {
    color: var(--fg-subtle);
    font-weight: 500;
  }
  .titlefield:focus {
    outline: none;
  }
  /* The task's or project's name, shown until another is typed: it is the
     title, not a prompt. */
  .titlefield.named::placeholder {
    color: var(--fg);
    font-weight: 600;
  }
  :global([data-phone]) input.titlefield {
    font-size: var(--text-lg);
  }
  :global([data-phone]) input.titlefield:placeholder-shown:not(.named) {
    border-bottom: 1px solid var(--border-strong);
  }

  .notes {
    line-height: var(--leading-normal);
  }

  /* ── On a phone ──────────────────────────────────────────────────────── */

  /* A page over the grid, as an event's is: its way back is in the top bar,
     so the header is only the badge. Fields a finger can hit. */
  :global([data-phone]) .titlefield {
    min-height: 44px;
  }
  :global([data-phone]) .notes {
    font-size: var(--text-md);
  }
</style>

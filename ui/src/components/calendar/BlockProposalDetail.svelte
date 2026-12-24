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
  function setClock(field: 'start' | 'end', value: string) {
    if (!draft) return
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
        label: 'Decline',
        icon: 'close',
        disabled: busy,
        menu: () => declineItems(decline),
      },
    ],
  })
</script>

{#if draft}
  {@const colour = calendar.colorOfBlock(draft)}
  <DetailShell {spec} label="Actions for this proposal">
    <div class="panel scroll proposal" style="--c: {colour}">
      <header class="phead">
        <span class="badge"><Icon name="sparkle" size={12} /> Proposed block</span>
      </header>

      {#if proposal.why}<p class="why">{proposal.why}</p>{/if}

      <input
        class="titlefield"
        placeholder={calendar.titleOfBlock(draft)}
        value={draft.title}
        oninput={(e) => patch({ title: e.currentTarget.value })}
      />

      <p class="when">
        {dayHeading(new Date(draft.start))}
        <span class="dot">·</span>
        {formatMinutes(minutesBetween(draft.start, draft.end))}
      </p>

      <div class="times">
        <label class="timefield">
          <span class="lbl">From</span>
          <input
            type="time"
            step="900"
            value={clockValue(draft.start)}
            onchange={(e) => setClock('start', e.currentTarget.value)}
          />
        </label>
        <label class="timefield">
          <span class="lbl">To</span>
          <input
            type="time"
            step="900"
            value={clockValue(draft.end)}
            onchange={(e) => setClock('end', e.currentTarget.value)}
          />
        </label>
      </div>

      {#if draft.subject.type === 'task'}
        {@const task = calendar.taskOf(draft.subject.id)}
        <div class="subject">
          <Icon name="check" size={14} weight={1.6} />
          <span class="stitle">{task?.title ?? 'A task'}</span>
        </div>
      {:else if draft.subject.type === 'project'}
        {@const project = calendar.projectOf(draft.subject.id)}
        <div class="subject">
          <span class="pmark">{project?.icon ?? '•'}</span>
          <span class="stitle">{project?.name ?? 'A project'}</span>
        </div>
      {/if}

      <textarea
        class="notes"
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
    padding: var(--sp-4);
  }
  .proposal {
    border-top: 3px dashed color-mix(in oklab, var(--c) 55%, var(--border));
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
    gap: 4px;
    font-size: var(--text-xs);
    font-weight: 600;
    color: var(--accent);
    text-transform: lowercase;
  }
  .why {
    margin: 0;
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--radius-sm);
    background: color-mix(in oklab, var(--accent) 8%, transparent);
    color: var(--fg-muted);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }

  .titlefield {
    width: 100%;
    border: none;
    background: none;
    font-size: var(--text-lg);
    font-weight: 600;
    letter-spacing: -0.012em;
    user-select: text;
  }
  .titlefield::placeholder {
    color: var(--fg-subtle);
    font-weight: 550;
  }
  .titlefield:focus {
    outline: none;
  }

  .when {
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  .when .dot {
    opacity: 0.5;
    margin: 0 3px;
  }

  .times {
    display: flex;
    gap: var(--sp-2);
  }
  .timefield {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .lbl {
    font-size: var(--text-xs);
    font-weight: 600;
    color: var(--fg-faint);
  }
  .timefield input {
    height: 30px;
    padding: 0 var(--sp-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--bg-raised);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
    user-select: text;
  }
  .timefield input:focus {
    outline: none;
    border-color: var(--accent);
  }

  .subject {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-2);
    border-radius: var(--radius-sm);
    background: var(--bg-sunken);
    font-size: var(--text-sm);
    color: var(--fg-muted);
    min-width: 0;
  }
  .pmark {
    font-size: var(--text-sm);
    line-height: 1;
  }
  .stitle {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .notes {
    width: 100%;
    padding: var(--sp-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--bg-raised);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    resize: vertical;
    user-select: text;
  }
  .notes:focus {
    outline: none;
    border-color: var(--accent);
  }

  /* ── On a phone ──────────────────────────────────────────────────────── */

  /* A page over the grid, as an event's is: its way back is in the top bar,
     so the header is only the badge. Fields a finger can hit. */
  :global([data-phone]) .panel {
    padding: var(--sp-4) var(--sp-4) var(--fab-clear);
  }
  :global([data-phone]) .badge {
    font-size: var(--text-sm);
  }
  :global([data-phone]) .titlefield {
    min-height: 44px;
  }
  :global([data-phone]) .timefield input {
    height: 44px;
    font-size: var(--text-md);
  }
  :global([data-phone]) .notes {
    font-size: var(--text-md);
  }
</style>

<script lang="ts">
  // A pending task proposal, open in the detail rail in place of a real one.
  //
  // Fields are editable, like `TaskDetail`'s, but nothing here autosaves --
  // there is no task in the vault yet for a keystroke to land on. The draft
  // lives only in this component; accepting hands it to `proposals.accept`,
  // which is the one write that happens, and only once.

  import { declineItems, edited, proposals, recordAs } from '../../lib/assistant/proposals.svelte'
  import { todo } from '../../lib/todo/todo.svelte'
  import { formatMinutes, friendlyDate } from '../../lib/format'
  import { reminderLabel } from '../../lib/todo/tasklist'
  import { closesOnBack, phone } from '../../lib/phone/phone.svelte'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import type { ActionPaneSpec } from '../../lib/ui/action-pane'
  import DetailShell from '../ui/DetailShell.svelte'
  import Icon from '../ui/Icon.svelte'
  import PurposeField from '../goals/PurposeField.svelte'
  import Prop from '../ui/Prop.svelte'
  import DateField from '../ui/DateField.svelte'
  import TimeField from '../ui/TimeField.svelte'
  import { PRIORITIES, TASK_STATUSES } from '../../lib/types'
  import type { DeclineReason, Priority, Purpose, Task, TaskStatus } from '../../lib/types'
  import { STATUS_LABELS, PRIORITY_LABELS } from '../../lib/todo/labels'

  let { proposal }: { proposal: import('../../lib/types').Proposal } = $props()

  const original = $derived(recordAs(proposal, 'task'))

  /** The draft this pane edits, reset whenever a different proposal opens. */
  let draft = $state<Task | null>(null)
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

  // A phone's back button closes it, as its own way back does.
  closesOnBack(
    () => draft !== null,
    () => todo.closeProposal(),
  )

  // A phone shows it over the list, with the way back in its top bar.
  inTopBar(() =>
    draft
      ? { title: 'Suggested task', back: { label: 'Tasks', run: () => todo.closeProposal() } }
      : null,
  )

  const busy = $derived(proposals.isBusy(proposal.id))

  function patch(changes: Partial<Task>) {
    if (!draft) return
    draft = { ...draft, ...changes }
  }

  async function accept() {
    if (!draft) return
    // A snapshot, not the live `$state` proxy: `accept` carries this over
    // the same transport every other write goes through, and a proxy is not
    // the plain object the other end can clone.
    const closed = changed
      ? await proposals.accept(proposal, edited('task', $state.snapshot(draft)))
      : await proposals.accept(proposal)
    if (closed) todo.closeProposal()
  }

  async function decline(reason: DeclineReason | null) {
    await proposals.decline(proposal, reason)
    todo.closeProposal()
  }

  // Accept, and turning it down for a reason: no voice, there is nothing to
  // ask yet.
  const spec = $derived<ActionPaneSpec>({
    // A phone's way back is in its top bar.
    back: phone.on ? undefined : { label: 'Close', run: () => todo.closeProposal() },
    main: {
      id: 'accept',
      label: changed ? 'Save and accept' : 'Accept',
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

  /** `<input type="number">` gives '' for a cleared field, which means "none". */
  function minutesFrom(value: string): number | null {
    const n = Number(value)
    return value.trim() === '' || !Number.isFinite(n) || n <= 0 ? null : Math.round(n)
  }
</script>

{#if draft}
  <aside class="detail proposal">
    <DetailShell {spec} label="Actions for this suggestion">
      <!-- A phone has this in its top bar. -->
      <header class="top desktop-only">
        <span class="badge"><Icon name="sparkle" size={12} /> Suggested task</span>
      </header>

      <div class="scroll body">
        {#if proposal.why}<p class="why">{proposal.why}</p>{/if}

        <textarea
          class="title"
          rows="1"
          placeholder="Task title"
          value={draft.title}
          oninput={(e) => patch({ title: e.currentTarget.value })}
        ></textarea>

        <div class="props">
          <Prop label="Status" for="pd-status">
            <select
              id="pd-status"
              class="field-quiet"
              value={draft.status}
              onchange={(e) => patch({ status: e.currentTarget.value as TaskStatus })}
            >
              {#each TASK_STATUSES as s (s)}<option value={s}>{STATUS_LABELS[s]}</option>{/each}
            </select>
          </Prop>

          <Prop label="Priority" for="pd-priority">
            <select
              id="pd-priority"
              class="field-quiet"
              value={draft.priority}
              onchange={(e) => patch({ priority: e.currentTarget.value as Priority })}
            >
              {#each PRIORITIES as p (p)}
                <option value={p}>{PRIORITY_LABELS[p]}</option>
              {/each}
            </select>
          </Prop>

          <Prop label="Project" for="pd-project">
            <select
              id="pd-project"
              class="field-quiet"
              value={draft.projectId ?? ''}
              onchange={(e) => patch({ projectId: e.currentTarget.value || null })}
            >
              <option value="">Inbox</option>
              {#each todo.liveProjects as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
            </select>
          </Prop>

          <Prop label="Due" for="pd-due">
            <div class="pair">
              <DateField
                id="pd-due"
                class="field-quiet"
                label="Due date"
                value={draft.dueDate ?? ''}
                onchange={(iso: string) =>
                  patch({ dueDate: iso || null, dueTime: iso ? draft?.dueTime : null })}
              />
              {#if draft.dueDate}
                <div class="time">
                  <TimeField
                    class="field-quiet"
                    label="Due time"
                    value={draft.dueTime?.slice(0, 5) ?? ''}
                    onchange={(hhmm) => patch({ dueTime: hhmm ? `${hhmm}:00` : null })}
                  />
                </div>
              {/if}
            </div>
          </Prop>

          <Prop label="Estimate" for="pd-estimate">
            <div class="pair">
              <input
                id="pd-estimate"
                class="field-quiet minutes"
                type="number"
                min="0"
                step="15"
                placeholder="Minutes"
                value={draft.estimateMinutes ?? ''}
                onchange={(e) => patch({ estimateMinutes: minutesFrom(e.currentTarget.value) })}
              />
              <span class="unit">
                {(draft.estimateMinutes ?? 0) < 60 ? 'min' : formatMinutes(draft.estimateMinutes!)}
              </span>
            </div>
          </Prop>

          <Prop label="Goal or area">
            <PurposeField
              value={draft.purpose}
              onchange={(purpose: Purpose | null) => patch({ purpose })}
              placeholder={todo.projectOf(draft.projectId)?.purpose
                ? 'Same as the project'
                : 'No goal or area'}
            />
          </Prop>

          <!-- What a proposal can carry that this pane has no field for. Shown
             as read, when set, so accepting is never a surprise: it is
             carried over exactly as proposed. -->
          {#if draft.startDate}
            <Prop label="Start"><span>{friendlyDate(draft.startDate)}</span></Prop>
          {/if}
          {#if draft.assignee === 'assistant'}
            <Prop label="Done by"><span>Jatayu</span></Prop>
          {/if}
          {#if draft.remindAt}
            <Prop label={draft.assignee === 'assistant' ? 'Do at' : 'Remind'}>
              <span>{reminderLabel(draft.remindAt)}</span>
            </Prop>
          {/if}
          {#if draft.tags.length > 0}
            <Prop label="Tags"><span>{draft.tags.join(', ')}</span></Prop>
          {/if}
          {#if draft.raiseWith?.length}
            <Prop label="Raise with">
              <span>{draft.raiseWith.map((p) => p.name).join(', ')}</span>
            </Prop>
          {/if}
        </div>

        <div class="head"><span class="eyebrow">Notes</span></div>
        <textarea
          class="notes field-quiet"
          rows="4"
          placeholder="Add notes"
          value={draft.notes}
          oninput={(e) => patch({ notes: e.currentTarget.value })}
        ></textarea>
      </div>
    </DetailShell>
  </aside>
{/if}

<style>
  .detail {
    width: var(--detail-w);
    flex: none;
    display: flex;
    flex-direction: column;
    background: var(--bg-panel);
    border-left: 1px solid var(--border);
  }

  .top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    height: var(--header-h);
    padding: 0 var(--sp-4);
    flex: none;
  }
  .badge {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: var(--text-sm);
    font-weight: 500;
    color: var(--fg-muted);
  }
  .badge :global(svg) {
    color: var(--wing-ink);
  }

  .body {
    flex: 1;
    padding: 0 var(--sp-4) var(--sp-4);
  }

  .why {
    margin: 0 0 var(--sp-3);
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }

  .title {
    width: 100%;
    border: none;
    background: none;
    resize: none;
    field-sizing: content;
    font-size: var(--text-lg);
    font-weight: 600;
    letter-spacing: var(--track-title);
    line-height: var(--leading-snug);
    color: var(--fg);
    user-select: text;
  }
  .title:focus:not(:focus-visible) {
    outline: none;
  }

  .props {
    margin-top: var(--sp-4);
  }
  .props select,
  .props :global(.datefield) {
    width: 100%;
    min-width: 0;
  }
  .pair {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
    min-width: 0;
  }
  .pair > :global(.datefield) {
    flex: 1 1 0;
  }
  .time {
    flex: 0 0 5rem;
  }
  .time :global(input.field-quiet) {
    width: 100%;
    min-width: 0;
  }
  .minutes {
    width: 6.5rem;
    flex: none;
  }
  .unit {
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    white-space: nowrap;
  }

  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: var(--sp-5) 0 var(--sp-2);
  }

  /* Its words start under the heading; the field reaches past them. */
  .notes {
    width: calc(100% + var(--sp-4));
    margin-inline: calc(-1 * var(--sp-2));
    font-family: var(--font-read);
    line-height: var(--leading-normal);
    resize: vertical;
  }

  /* A phone: the whole of the screen under its top bar, over the list the
     proposal was chosen from, with the fields a finger can use. The action
     pane floats at the foot, so the fields run on under it. */
  :global([data-phone]) .detail {
    position: fixed;
    inset: calc(var(--safe-top) + var(--topbar-h)) var(--safe-right) 0 var(--safe-left);
    z-index: 40;
    width: auto;
    border-left: 0;
    background: var(--stage);
  }
  :global([data-phone]) .unit {
    font-size: var(--text-sm);
  }
  /* A phone's values stand at the right of their rows. */
  :global([data-phone]) .pair {
    justify-content: flex-end;
  }
  :global([data-phone]) .pair > :global(.datefield) {
    flex: 0 1 auto;
    width: auto;
  }
  :global([data-phone]) .time {
    flex: none;
  }
  :global([data-phone]) .notes {
    width: 100%;
    margin-inline: 0;
  }
  :global([data-phone]) .body {
    padding-bottom: var(--fab-clear);
  }
</style>

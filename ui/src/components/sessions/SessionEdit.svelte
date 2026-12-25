<script lang="ts">
  // A saved session: its name, what sort it is, and its steps.

  import { lookOf } from '../../lib/sessions/sessions'
  import { sessions } from '../../lib/sessions/sessions.svelte'
  import type { SavedSession, SavedStep, SessionLook } from '../../lib/types'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import SessionHead from './SessionHead.svelte'

  let { saved, onclose }: { saved: SavedSession; onclose: () => void } = $props()

  // A copy to type into; the pane mounts one for each session edited.
  // svelte-ignore state_referenced_locally
  const draft = $state($state.snapshot(saved))
  if (draft.steps.length === 0) draft.steps.push({ what: '' })

  const LOOKS: SessionLook[] = ['windDown', 'focus', 'review', 'checklist', 'other']
  const usable = $derived(
    !!draft.name.trim() && draft.steps.some((s) => !s.rest && s.what.trim()),
  )
  let saving = $state(false)

  function minutes(step: SavedStep, value: string) {
    const seconds = Math.round(Number(value) * 60)
    step.seconds = seconds > 0 ? seconds : undefined
    if (!step.seconds) step.rest = undefined
  }

  async function save() {
    saving = true
    // An emptied box is once through.
    await sessions.save({ ...$state.snapshot(draft), rounds: draft.rounds || 1 })
    saving = false
  }
</script>

<SessionHead
  title={saved.steps.length ? 'Edit session' : 'New session'}
  onback={() => void sessions.showList()}
  {onclose}
/>

<div class="body scroll">
  <input class="field" bind:value={draft.name} placeholder="Name" aria-label="Name" />
  <div class="pair">
    <label>
      <span class="field-label">What sort</span>
      <select class="field" bind:value={draft.look}>
        {#each LOOKS as look (look)}
          <option value={look}>{lookOf(look).label}</option>
        {/each}
      </select>
    </label>
    <label>
      <span class="field-label">Rounds</span>
      <input class="field" type="number" min="1" max="20" bind:value={draft.rounds} />
    </label>
  </div>

  <h3 class="eyebrow">Steps</h3>
  <ol>
    {#each draft.steps as step, at (at)}
      <li>
        <div class="line">
          <input class="field" bind:value={step.what} placeholder="Step" aria-label="Step" />
          <IconButton
            icon="chevron"
            label="Move up"
            size="small"
            class="up"
            disabled={at === 0}
            onclick={() => draft.steps.splice(at - 1, 2, step, draft.steps[at - 1]!)}
          />
          <IconButton
            icon="close"
            label="Remove step"
            size="small"
            onclick={() => draft.steps.splice(at, 1)}
          />
        </div>
        <input
          class="field-quiet"
          value={step.how ?? ''}
          placeholder="How it is done"
          aria-label="How it is done"
          oninput={(e) => (step.how = e.currentTarget.value || undefined)}
        />
        <div class="facts">
          <label>
            <input
              class="field-quiet minutes"
              type="number"
              min="0"
              step="0.5"
              value={step.seconds ? step.seconds / 60 : ''}
              oninput={(e) => minutes(step, e.currentTarget.value)}
            />
            minutes
          </label>
          <label>
            <input
              type="checkbox"
              checked={!!step.rest}
              disabled={!step.seconds}
              onchange={(e) => {
                step.rest = e.currentTarget.checked || undefined
                if (step.rest) step.ask = undefined
              }}
            />
            A break
          </label>
          <label>
            <input
              type="checkbox"
              checked={step.ask?.to === 'journal'}
              disabled={step.rest}
              onchange={(e) =>
                (step.ask = e.currentTarget.checked ? { to: 'journal' } : undefined)}
            />
            Asks for the journal
          </label>
        </div>
      </li>
    {/each}
  </ol>
  <button class="add" onclick={() => draft.steps.push({ what: '' })}>
    <Icon name="plus" size={14} />Add a step
  </button>
</div>

<footer>
  <button class="btn" onclick={() => void sessions.showList()}>Cancel</button>
  <button class="btn btn-primary" disabled={!usable || saving} onclick={() => void save()}>
    Save
  </button>
</footer>

<style>
  .body {
    flex: 1;
    min-height: 0;
    padding: var(--sp-1) var(--sp-5) var(--sp-4);
  }
  .pair {
    display: flex;
    gap: var(--sp-3);
    margin-top: var(--sp-3);
  }
  .pair label {
    flex: 1;
    min-width: 0;
  }
  h3 {
    margin: var(--sp-4) 0 0;
  }
  ol {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    padding: var(--sp-3) 0;
    border-bottom: 1px solid var(--border);
  }
  .line {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
  }
  .line :global(.up svg) {
    rotate: -90deg;
  }
  .facts {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-1) var(--sp-4);
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .facts label {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
  }
  .minutes {
    width: 64px;
  }
  .add {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    padding-top: var(--sp-3);
    color: var(--accent);
    font-size: var(--text-sm);
    font-weight: 500;
  }
  footer {
    flex: none;
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-2);
    padding: var(--sp-3) var(--sp-5) calc(var(--safe-bottom) + var(--sp-4));
    border-top: 1px solid var(--border);
  }
  :global([data-phone]) footer .btn {
    flex: 1;
    height: 48px;
  }
</style>

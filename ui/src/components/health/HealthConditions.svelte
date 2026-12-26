<script lang="ts">
  // Conditions: the long-running things a person is looking after, each
  // with its own readings, targets, tests and medicines.
  //
  // With none open this is the list, and the way to add one: from a
  // template, which fills in a plan worth reviewing, or blank, for anything
  // a template does not cover. With one open it is that condition's
  // dashboard, with a way back.
  //
  // A condition is the person's record, not a diagnosis the app makes. The
  // name, status and dates are theirs; a template only ever offers a
  // starting plan.

  import { health } from '../../lib/health/health.svelte'
  import { dateFormat, plural } from '../../lib/format'
  import { closesOnBack, phone } from '../../lib/phone/phone.svelte'
  import { startOfDay, todayIso } from '../../lib/time'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import type { Condition, ConditionStatus } from '../../lib/types'
  import DateField from '../ui/DateField.svelte'
  import EmptyState from '../ui/EmptyState.svelte'
  import HealthConditionDashboard from './HealthConditionDashboard.svelte'
  import HealthTemplatePicker from './HealthTemplatePicker.svelte'

  const STATUSES: { value: ConditionStatus; label: string }[] = [
    { value: 'active', label: 'Active' },
    { value: 'remission', label: 'In remission' },
    { value: 'resolved', label: 'Resolved' },
  ]
  const statusName = (s: ConditionStatus) => STATUSES.find((x) => x.value === s)?.label ?? s

  const open = $derived(health.conditionId)

  // The open condition going away -- deleted from its own dashboard -- sends
  // the pane back to the list. Only once it has been seen, so a condition
  // that is still being read in does not bounce straight back.
  let seen: string | null = null
  $effect(() => {
    const id = health.conditionId
    if (!id) return
    if (health.conditions.some((c) => c.id === id)) seen = id
    else if (seen === id) health.openCondition(null)
  })

  const list = $derived(
    [...health.conditions].sort((a, b) =>
      a.status === b.status
        ? a.name.localeCompare(b.name)
        : a.status === 'active'
          ? -1
          : b.status === 'active'
            ? 1
            : a.status.localeCompare(b.status),
    ),
  )

  function since(c: Condition): string {
    return c.diagnosed
      ? `since ${dateFormat({ month: 'long', year: 'numeric' }).format(startOfDay(c.diagnosed))}`
      : ''
  }
  const templateName = (c: Condition) =>
    c.template ? (health.templates.find((t) => t.key === c.template)?.name ?? '') : ''
  const medCount = (c: Condition) =>
    health.medications.filter((m) => m.conditionIds.includes(c.id) && m.status !== 'stopped').length

  // ── Adding ──────────────────────────────────────────────────────────────

  let adding = $state<'template' | 'blank' | null>(null)
  // The template picker and the blank form are pages of their own on a
  // phone: back returns to the list.
  closesOnBack(
    () => phone.on && adding !== null,
    () => (adding = null),
  )
  // On a phone the list is the pane's own bar, and the blank form's is its
  // way back and the word that saves. A condition and the templates say
  // their own.
  inTopBar(() =>
    open || adding === 'template'
      ? null
      : adding === 'blank'
        ? {
            back: { label: 'Conditions', run: () => (adding = null), disabled: saving },
            problem: formError,
            actions: [
              {
                id: 'save',
                label: 'Add',
                primary: true,
                disabled: saving,
                run: () => void saveBlank(),
              },
            ],
          }
        : {
            title: 'Conditions',
            detail: list.length > 0 ? plural(list.length, 'condition') : undefined,
            actions: [
              {
                id: 'add',
                label: 'Add a condition',
                icon: 'plus',
                primary: true,
                run: () => (adding = 'template'),
              },
            ],
            more: () => [{ label: 'Start from scratch', icon: 'file', run: startBlank }],
          },
  )

  let name = $state('')
  let status = $state<ConditionStatus>('active')
  let diagnosed = $state('')
  let notes = $state('')
  let formError = $state('')
  let saving = $state(false)

  function startBlank() {
    name = ''
    status = 'active'
    diagnosed = ''
    notes = ''
    formError = ''
    adding = 'blank'
  }

  async function saveBlank() {
    if (!name.trim()) {
      formError = 'Give the condition a name.'
      return
    }
    const now = new Date().toISOString()
    saving = true
    try {
      const made = await health.saveCondition({
        id: crypto.randomUUID(),
        name: name.trim(),
        template: null,
        status,
        diagnosed: diagnosed || null,
        codes: [],
        plan: {
          watch: [],
          targets: [],
          labs: [],
          medRules: {},
          trackerIds: [],
          templateVersion: 0,
        },
        notes: notes.trim(),
        createdAt: now,
        updatedAt: now,
      })
      if (made) {
        adding = null
        health.openCondition(made.id)
      } else {
        formError = 'Couldn’t save the condition. Try again.'
      }
    } finally {
      saving = false
    }
  }
</script>

{#if open}
  <!-- Its own page, under its own action pane. -->
  <HealthConditionDashboard />
{:else}
  <div class="conditions scroll">
    <div class="page page-column" class:narrow={phone.on}>
      {#if adding === 'template'}
        <HealthTemplatePicker onclose={() => (adding = null)} ondone={() => (adding = null)} />
      {:else if adding === 'blank'}
        <form
          class="blank card page-card page-narrow"
          onsubmit={(e) => {
            e.preventDefault()
            void saveBlank()
          }}
        >
          <h2 class="eyebrow">A condition of your own</h2>
          <div class="grid">
            <div class="span2">
              <label class="field-label" for="cond-name">Name</label>
              <input
                id="cond-name"
                class="field"
                bind:value={name}
                placeholder="High blood pressure, asthma, migraine…"
                autocomplete="off"
              />
            </div>
            <div>
              <label class="field-label" for="cond-status">Status</label>
              <select id="cond-status" class="field" bind:value={status}>
                {#each STATUSES as s (s.value)}<option value={s.value}>{s.label}</option>{/each}
              </select>
            </div>
            <div>
              <label class="field-label" for="cond-diagnosed">Diagnosed (optional)</label>
              <DateField id="cond-diagnosed" max={todayIso()} bind:value={diagnosed} />
            </div>
            <div class="span2">
              <label class="field-label" for="cond-notes">Notes (optional)</label>
              <textarea id="cond-notes" class="field" rows="3" bind:value={notes}></textarea>
            </div>
          </div>
          <p class="hint small">
            You can add targets and tests later, and link medications from their own pages.
          </p>
          {#if formError && !phone.on}<p class="error" role="alert">{formError}</p>{/if}
          {#if !phone.on}
            <div class="row">
              <span class="grow"></span>
              <button type="button" class="btn" onclick={() => (adding = null)}>Cancel</button>
              <button type="submit" class="btn btn-primary" disabled={saving}>Add condition</button>
            </div>
          {/if}
        </form>
      {:else}
        <p class="hint">
          What you’re looking after, with its readings, tests and medications in one place.
        </p>

        {#if list.length === 0}
          <EmptyState lead="No conditions yet.">
            {#snippet note()}
              Start from a plan for diabetes or an underactive thyroid, or make your own. You review
              it first.
            {/snippet}
          </EmptyState>
        {:else}
          <ul class="list">
            {#each list as c (c.id)}
              <li>
                <button
                  class="row-main"
                  class:list-row={phone.on}
                  class:page-card={!phone.on}
                  onclick={() => health.openCondition(c.id)}
                >
                  <span class="top">
                    <span class="name">{c.name}</span>
                    {#if c.status !== 'active'}<span class="tag">{statusName(c.status)}</span>{/if}
                  </span>
                  <span class="sub">
                    {[
                      templateName(c) === c.name ? '' : templateName(c),
                      since(c),
                      medCount(c) > 0
                        ? `${medCount(c)} medication${medCount(c) === 1 ? '' : 's'}`
                        : '',
                    ]
                      .filter(Boolean)
                      .join(' · ') || 'No plan yet'}
                  </span>
                </button>
              </li>
            {/each}
          </ul>
        {/if}
      {/if}
    </div>
  </div>
{/if}

<style>
  .conditions {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  .page {
    gap: var(--sp-4);
  }
  .grow {
    flex: 1;
  }

  /* Out by a row's own padding, so its words stand under the page's. */
  .list {
    margin: 0 calc(-1 * var(--sp-3));
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
  }
  .row-main {
    width: 100%;
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: var(--sp-3);
    text-align: left;
  }
  /* Beside a pointer, cards in a grid from the column's left edge: one
     condition across the whole of it would be a banner. */
  :global(:root:not([data-phone])) .list {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 22rem), 1fr));
    gap: var(--sp-3);
    margin: 0;
  }
  :global(:root:not([data-phone])) .list li {
    max-width: 36rem;
  }
  :global(:root:not([data-phone])) .row-main {
    height: 100%;
    padding: var(--sp-4) var(--sp-5);
  }
  :global(:root:not([data-phone])) .row-main:hover {
    border-color: var(--border-strong);
  }
  .top {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }
  .name {
    font-size: var(--text-base);
    font-weight: 500;
    color: var(--fg);
  }
  .sub {
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }

  .card {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--sp-3);
  }
  .span2 {
    grid-column: 1 / -1;
  }
  .field-label {
    margin-bottom: var(--sp-1);
  }
  .hint.small {
    margin: 0;
    font-size: var(--text-xs);
  }
  .row {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }

  /* A phone: the blank form's pairs stack; a condition's row is a finger tall. */
  .page.narrow > .list {
    width: auto;
  }
  :global([data-phone]) .grid {
    grid-template-columns: minmax(0, 1fr);
  }
  :global([data-phone]) .row-main {
    min-height: 56px;
  }
</style>

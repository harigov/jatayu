<script lang="ts">
  // What is under way, a line per kind of thing.

  import { overview } from '../../lib/overview/overview.svelte'
  import { purpose } from '../../lib/goals/purpose.svelte'
  import { app } from '../../lib/state.svelte'
  import { todo } from '../../lib/todo/todo.svelte'
  import { openGoal, openItem } from '../../lib/cards/open'
  import { handedOver } from '../../lib/shell/handed-over'

  // ── What's going on ──────────────────────────────────────────────────
  //
  // What they are in the middle of, one line per kind of thing: projects,
  // each shelf under its own verb ("Reading", "Watching"), and the goals they
  // are working on. Names only, each a way into its own app -- this is the
  // page of a notebook that says what you are up to these days, not a report.

  interface GoingRow {
    label: string
    things: { id: string; name: string; open: () => void }[]
  }

  const goingRows = $derived.by((): GoingRow[] => {
    const rows: GoingRow[] = []
    if (overview.goingProjects.length > 0) {
      rows.push({
        label: 'Projects',
        things: overview.goingProjects.map((p) => ({
          id: p.id,
          name: p.name,
          open: () => void openProject(p.id),
        })),
      })
    }
    // One row per verb rather than per shelf: Movies and TV Shows are both
    // "Watching", and two rows of the same name would be one list read twice.
    const byVerb = new Map<string, GoingRow>()
    for (const shelf of overview.goingShelves) {
      const items = overview.goingItems.filter((i) => i.kindId === shelf.id)
      if (items.length === 0) continue
      const label = shelf.verbs.active || shelf.name
      const row = byVerb.get(label) ?? { label, things: [] }
      if (!byVerb.has(label)) {
        byVerb.set(label, row)
        rows.push(row)
      }
      row.things.push(
        ...items.map((i) => ({ id: i.id, name: i.title, open: () => void openItem(i.id) })),
      )
    }
    const goals = purpose.goals.filter((g) => g.status === 'active')
    if (goals.length > 0) {
      rows.push({
        label: 'Goals',
        things: goals.map((g) => ({ id: g.id, name: g.title, open: () => void openGoal(g.id) })),
      })
    }
    return rows
  })

  /** As many as a kind shows before the rest are asked for: past a handful,
   *  names run together into a paragraph nobody reads. */
  const SHOWN = 4
  let opened = $state<Record<string, boolean>>({})

  async function openProject(id: string) {
    if (handedOver('todo', `project:${id}`)) return
    if (!(await app.goTo('todo'))) return
    await todo.setScope({ kind: 'project', id })
  }
</script>

<!-- ── What's going on ───────────────────────────────────────────── -->
{#if goingRows.length === 0}
  <p class="dim">Nothing under way yet. Projects, goals and the books you’re reading show here.</p>
{:else}
  <dl class="going">
    {#each goingRows as row, i (i)}
      {@const all = opened[row.label] === true}
      <dt>{row.label}</dt>
      <dd class:all>
        {#each all ? row.things : row.things.slice(0, SHOWN) as thing (thing.id)}
          <button class="thing" onclick={thing.open}>{thing.name}</button>
        {/each}
        {#if row.things.length > SHOWN}
          <button class="thing rest" aria-expanded={all} onclick={() => (opened[row.label] = !all)}>
            {all ? 'Show fewer' : `+${row.things.length - SHOWN} more`}
          </button>
        {/if}
      </dd>
    {/each}
  </dl>
{/if}

<style>
  /* What's going on: a label per kind of thing, and its names beside it. The
     column is one width, so the names start in one line whatever the shelves
     are called. */
  .going {
    display: grid;
    grid-template-columns: 5.5rem minmax(0, 1fr);
    gap: var(--sp-3);
    align-items: baseline;
    margin: 0;
  }
  .going dt {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    overflow-wrap: anywhere;
  }
  .going dd {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1) var(--sp-2);
    min-width: 0;
    /* A name's padding hangs into the gap, so its first letter starts the column. */
    margin: 0 0 0 calc(var(--sp-2) * -1);
  }
  /* Names, not a field of outlined pills: the fill comes under the pointer. */
  .thing {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    padding: 2px var(--sp-2);
    border-radius: var(--radius-pill);
    color: var(--fg);
    font-size: var(--text-base);
    text-align: left;
  }
  .thing:hover {
    background: var(--bg-hover);
  }
  .rest {
    color: var(--fg-subtle);
  }
  /* The whole list, asked for: one name to a line, in two columns. */
  .going dd.all {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    justify-items: start;
  }

  .dim {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }

  /* A phone: what a card lists is a thing to press, and a pointer's target is
     not a fingertip's. */
  :global([data-phone]) .thing {
    min-height: 40px;
    padding: 0 var(--sp-3);
  }
  :global([data-phone]) .going {
    gap: var(--sp-1) var(--sp-3);
  }
  :global([data-phone]) .going dd.all {
    grid-template-columns: minmax(0, 1fr);
  }
</style>

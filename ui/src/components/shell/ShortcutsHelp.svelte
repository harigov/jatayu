<script lang="ts">
  // Every shortcut that applies right now, on one sheet.
  //
  // "Right now" is the part that matters. A cheat sheet listing the whole
  // table would show the calendar's `d`, `w` and `m` to somebody in the
  // library, where they do nothing, and would offer the todo app on a vault
  // whose backend has no tasks. `applicableBindings` asks each binding's
  // `when` and leaves out the ones that answer no, so the sheet is a true
  // statement about the window it is over.
  //
  // The app on screen comes first, since it is what somebody pressed `?` in;
  // what works everywhere is after it, and the keys of the text editor last.

  import { EDITOR_KEYS } from '../../lib/editor/editor-keys'
  import { help } from '../../lib/help/help.svelte'
  import { panels } from '../../lib/ui/panels.svelte'
  import { applicableBindings, spellings } from '../../lib/shell/shortcuts.svelte'
  import { app } from '../../lib/state.svelte'
  import { APPS, WRITING_APPS } from '../../lib/apps'
  import Kbd from '../ui/Kbd.svelte'
  import Sheet from '../ui/Sheet.svelte'

  /** Typed to find one key among a hundred. */
  let query = $state('')

  interface Line {
    label: string
    keys: string[]
  }
  // Read once, when the sheet opens: the bindings' `when` closures read the
  // stores, and nothing behind a modal is moving.
  const here = APPS[app.section].label as string
  const groups: { group: string; lines: Line[] }[] = [
    ...applicableBindings().map(({ group, items }) => ({
      group,
      lines: items.map((b) => ({ label: b.label, keys: spellings(b) })),
    })),
    ...(WRITING_APPS.has(app.section) ? [{ group: 'Writing', lines: EDITOR_KEYS }] : []),
  ].sort((a, b) => Number(b.group === here) - Number(a.group === here))

  const shown = $derived.by(() => {
    const words = query.toLowerCase().split(/\s+/).filter(Boolean)
    if (words.length === 0) return groups
    return groups
      .map(({ group, lines }) => ({
        group,
        lines: lines.filter((l) => {
          const text = `${group} ${l.label} ${l.keys.join(' ')}`.toLowerCase()
          return words.every((w) => text.includes(w))
        }),
      }))
      .filter((g) => g.lines.length > 0)
  })
</script>

<Sheet title="Keyboard shortcuts" size="large" onclose={() => (panels.shortcuts = false)}>
  <input
    class="field find"
    type="search"
    placeholder="Find a shortcut"
    aria-label="Find a shortcut"
    bind:value={query}
    onkeydown={(e) => {
      // The key that opened this puts it away, as long as nothing is typed.
      if (e.key !== '?' || query !== '') return
      e.preventDefault()
      panels.shortcuts = false
    }}
  />
  <div class="groups">
    {#each shown as group (group.group)}
      <section>
        <h3 class="eyebrow">{group.group}</h3>
        {#each group.lines as line (line.label)}
          <div class="line">
            <span class="what">{line.label}</span>
            <span class="spellings">
              {#each line.keys as keys, i (keys)}
                {#if i > 0}<span class="or">or</span>{/if}
                <Kbd {keys} />
              {/each}
            </span>
          </div>
        {/each}
      </section>
    {:else}
      <p class="hint">
        No shortcut for that. <Kbd keys="mod+k" /> finds everything Jatayu can do.
      </p>
    {/each}
  </div>
  {#snippet footer()}
    <span class="hint">
      Single letters work when you’re not typing. <Kbd keys="mod+k" /> finds everything by name.
    </span>
    <span class="spacer"></span>
    <button
      type="button"
      class="btn"
      onclick={() => {
        panels.shortcuts = false
        help.show()
      }}>Help</button
    >
  {/snippet}
</Sheet>

<style>
  .find {
    margin-bottom: var(--sp-4);
  }
  /* Two columns where there is room. The groups are short and the sheet is
     read by scanning, so a single tall column costs a scroll for nothing. */
  .groups {
    columns: 2;
    column-gap: var(--sp-8);
  }
  section {
    /* A group is not split across the fold of the columns: a heading at the
       bottom of one with its rows at the top of the next is unreadable. */
    break-inside: avoid;
    margin-bottom: var(--sp-5);
  }
  .eyebrow {
    display: block;
    margin-bottom: var(--sp-2);
  }
  .line {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--sp-3);
    padding: 4px 0;
  }
  .what {
    min-width: 0;
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  .spellings {
    display: flex;
    align-items: baseline;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 4px;
  }
  .or {
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }

  /* A phone has no keyboard to look these up for, but a hardware one may be
     attached, and the sheet may be opened -- so it is drawn properly: one
     column, and the keys shown (the shared rule that hides them is for hints
     beside controls, and here they are the content). */
  :global([data-phone]) .groups {
    columns: 1;
  }
  :global([data-phone]) .groups :global(kbd),
  :global([data-phone]) .hint :global(kbd) {
    display: inline-block;
  }
</style>

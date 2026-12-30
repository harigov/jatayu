<script lang="ts" module>
  import { app } from '../../lib/state.svelte'

  // A lock or a closing window writes what was typed a moment ago. Registered
  // once: a hook cannot be taken back.
  let flushPlan: (() => Promise<unknown>) | null = null
  app.onFlush(() => flushPlan?.() ?? Promise.resolve())
</script>

<script lang="ts">
  // A set's plan, to look at before anything is written: a title, why this
  // many, and the parts with one line for each card. Everything can be changed
  // in place and is saved as it goes. A part that is closed draws nothing
  // inside, which keeps 300 lines quick.

  import { onDestroy, untrack } from 'svelte'
  import { plural } from '../../lib/format'
  import { practice } from '../../lib/practice/practice.svelte'
  import { Autosave } from '../../lib/store/autosave'
  import { focusOnMount } from '../../lib/ui/focus'
  import { notify } from '../../lib/ui/notify.svelte'
  import type { PracticeItem, PracticeSet, PracticeSetLine } from '../../lib/types'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'

  let { item, set }: { item: PracticeItem; set: PracticeSet } = $props()

  type Line = PracticeSetLine & { key: number }
  interface Part {
    key: number
    name: string
    covers: string
    open: boolean
    lines: Line[]
  }

  let keys = 0

  // Read once: the draft is the person's from here, so that a save coming back
  // takes nothing from under their typing. The page is made again for another
  // set, and after another plan.
  let title = $state(untrack(() => set.title ?? ''))
  let parts = $state<Part[]>(
    untrack(() =>
      (set.parts ?? []).map((part, i) => ({
        key: keys++,
        name: part.name,
        covers: part.covers ?? '',
        open: i === 0,
        lines: part.lines.map((line) => ({ ...line, key: keys++ })),
      })),
    ),
  )

  let alive = true
  /** Why the last thing did not take. */
  let failed = $state(false)

  const id = untrack(() => item.id)
  const saver = new Autosave<'plan'>(async () => {
    const sent = $state.snapshot(parts).map(({ name, covers, lines }) => ({
      name,
      covers,
      lines: lines.filter((l) => l.text.trim()).map(({ key: _, ...line }) => line),
    }))
    const done = await practice.savePlan(id, title, sent)
    failed = !done
    // Thrown, so that it is tried again. Not once the page has gone.
    if (!done && alive) throw new Error('not saved')
  })
  const flush = () => saver.flush()
  flushPlan = flush
  onDestroy(() => {
    void saver.flush()
    alive = false
    if (flushPlan === flush) flushPlan = null
  })

  const touch = () => saver.touch('plan')

  const count = (part: Part) => part.lines.filter((l) => l.text.trim()).length
  const total = $derived(parts.reduce((n, part) => n + count(part), 0))

  /** The line that has just been added, which takes the focus. */
  let added = $state<number | null>(null)

  function addLine(part: Part, at: number) {
    const line = { key: keys++, text: '', theirs: true }
    part.lines.splice(at, 0, line)
    added = line.key
  }

  /** A line that says something else is theirs, and rests on no words. */
  function changed(line: Line) {
    line.theirs = true
    delete line.quote
    delete line.from
    touch()
  }

  function removeLine(part: Part, at: number) {
    part.lines.splice(at, 1)
    touch()
  }

  function addPart() {
    const part = { key: keys++, name: '', covers: '', open: true, lines: [] }
    parts.push(part)
    addLine(parts[parts.length - 1]!, 0)
  }

  /** The toast that puts back the part that was last removed. */
  let removed: number | null = null

  function removePart(at: number) {
    const [part] = $state.snapshot(parts.splice(at, 1))
    touch()
    if (!part || count(part) === 0) return
    removed = notify.info(
      `Removed “${part.name || 'a part'}” and its ${plural(count(part), 'card')}`,
      {
        key: 'practice-part-removed',
        action: {
          label: 'Undo',
          run: () => {
            parts.splice(at, 0, part)
            touch()
          },
        },
      },
    )
  }

  // There is no plan to put it back in once the page has gone.
  onDestroy(() => {
    if (removed !== null) notify.dismiss(removed)
  })

  let wish = $state('')
  let busy = $state(false)

  /** Save what is typed, then go on: not with the plan as it was. */
  async function then(go: () => Promise<boolean>) {
    if (busy) return
    busy = true
    await saver.flush()
    if (!saver.pending) failed = !(await go())
    busy = false
  }
</script>

<section class="page-card" aria-label="The plan">
  <input
    class="field-quiet title"
    aria-label="Title"
    placeholder="A title"
    bind:value={title}
    oninput={touch}
  />
  {#if set.why}<p class="why">{set.why}</p>{/if}
  {#if set.cut}
    <p class="quiet">
      This is planned from the first part of the file: it is too long to use whole.
    </p>
  {/if}

  <ul class="parts">
    {#each parts as part, p (part.key)}
      <li>
        <div class="head">
          <IconButton
            icon="chevron"
            label="{part.open ? 'Close' : 'Open'} {part.name || 'this part'}"
            class={part.open ? 'open-part' : ''}
            aria-expanded={part.open}
            onclick={() => (part.open = !part.open)}
          />
          <input
            class="field-quiet name"
            aria-label="Name of this part"
            placeholder="Name of this part"
            bind:value={part.name}
            oninput={touch}
          />
          <span class="quiet count">{plural(count(part), 'card')}</span>
          <IconButton
            icon="close"
            label="Remove {part.name || 'this part'}"
            danger
            onclick={() => removePart(p)}
          />
        </div>
        {#if part.open}
          <div class="inside">
            <textarea
              class="field-quiet covers"
              rows="1"
              aria-label="What this part covers"
              placeholder="What this part covers"
              bind:value={part.covers}
              oninput={touch}
            ></textarea>
            <ol>
              {#each part.lines as line, l (line.key)}
                <li>
                  <textarea
                    class="field-quiet text"
                    rows="1"
                    aria-label="Card {l + 1}"
                    placeholder="What this card teaches"
                    bind:value={line.text}
                    use:focusOnMount={added === line.key}
                    oninput={() => changed(line)}
                    onkeydown={(e) => {
                      if (e.key !== 'Enter' || e.shiftKey || e.ctrlKey || e.metaKey) return
                      if (e.isComposing) return
                      e.preventDefault()
                      addLine(part, l + 1)
                    }}
                  ></textarea>
                  <IconButton
                    icon="close"
                    label="Remove this line"
                    size="small"
                    onclick={() => removeLine(part, l)}
                  />
                </li>
              {/each}
            </ol>
            <button
              type="button"
              class="btn btn-sm"
              onclick={() => addLine(part, part.lines.length)}
            >
              <Icon name="plus" size={14} />
              Add a line
            </button>
          </div>
        {/if}
      </li>
    {/each}
  </ul>
  <div>
    <button type="button" class="btn btn-sm" onclick={addPart}>
      <Icon name="plus" size={14} />
      Add a part
    </button>
  </div>
</section>

<section class="page-card" aria-label="Another plan">
  <label>
    <span class="field-label">What should be different?</span>
    <textarea class="field" rows="2" bind:value={wish}></textarea>
  </label>
  <p class="quiet">
    Lines you wrote or changed stay. This goes to your AI provider, with the plan.
  </p>
  <div>
    <button
      type="button"
      class="btn btn-outline"
      disabled={busy || !wish.trim()}
      onclick={() => then(() => practice.replanSet(id, wish.trim()))}
    >
      Plan again
    </button>
  </div>
</section>

{#if failed && practice.problem}<p class="error" role="alert">{practice.problem}</p>{/if}
<div class="go">
  <p class="quiet">Writing sends the plan to your AI provider.</p>
  <button
    type="button"
    class="btn btn-primary"
    disabled={busy || total === 0}
    onclick={() => then(() => practice.writeSet(id))}
  >
    Write {plural(total, 'card')}
  </button>
</div>

<style>
  .page-card {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
  p {
    margin: 0;
  }
  .title {
    font-size: var(--text-lg);
    font-weight: 600;
  }
  .why {
    line-height: var(--leading-normal);
  }
  .quiet {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  ul,
  ol {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .parts > li {
    padding: var(--sp-2) 0;
  }
  .parts > li + li {
    border-top: 1px solid var(--border);
  }
  .head,
  ol li {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }
  ol li {
    align-items: flex-start;
  }
  .head :global(.open-part svg) {
    rotate: 90deg;
  }
  .name {
    flex: 1;
    min-width: 0;
    font-weight: 500;
  }
  .count {
    flex: none;
  }
  .inside {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--sp-1);
    padding-left: var(--sp-6);
  }
  .inside > :is(textarea, ol) {
    width: 100%;
  }
  .text {
    flex: 1;
    min-width: 0;
    line-height: var(--leading-normal);
  }
  /* Where a box cannot grow with its words, room for two lines of them. */
  @supports not (field-sizing: content) {
    .text {
      min-height: calc(2lh + 2 * var(--sp-2));
    }
  }
  :global([data-phone]) .inside {
    padding-left: 0;
  }
  /* Forty filled boxes under each other are a wall. A phone's lines are words
     with a rule between them, and a box only for the one being changed. */
  :global([data-phone]) .inside :is(.covers, .text):not(:focus) {
    padding-inline: 0;
    background: transparent;
  }
  :global([data-phone]) ol li + li {
    border-top: 1px solid var(--border);
  }
  :global([data-phone]) .go {
    padding-bottom: var(--sp-3);
  }
  .go {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: var(--sp-3);
  }
</style>

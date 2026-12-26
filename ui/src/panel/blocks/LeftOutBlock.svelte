<script lang="ts">
  // A meeting's next steps that were not suggested, folded to one quiet line:
  // open, each in the notes' words with why, and a press to make it a task.
  import type { PanelAction, PanelBlock } from '../panel'

  let {
    block,
    locked,
    onpress,
  }: {
    block: Extract<PanelBlock, { type: 'leftOut' }>
    locked: boolean
    onpress: (action: PanelAction) => void
  } = $props()

  let open = $state(false)

  function press(id: string, label: string) {
    onpress({ id, label, primary: false, danger: false })
  }
</script>

<section>
  {#if block.added}
    <p class="added" role="status">
      <span>Added. Jatayu will learn from it.</span>
      <button
        type="button"
        disabled={locked}
        onclick={() => press(`openTask:${block.added}`, 'Open task')}
      >
        Open task
      </button>
    </p>
  {/if}
  {#if block.items.length > 0}
    <button type="button" class="head" aria-expanded={open} onclick={() => (open = !open)}>
      <svg class:open viewBox="0 0 24 24" aria-hidden="true"><path d="m9.5 5 7 7-7 7" /></svg>
      Left in the notes ({block.items.length})
    </button>
    {#if open}
      <ul>
        {#each block.items as item (item.id)}
          <li>
            <span class="words">
              <span class="title">{item.words}</span>
              {#if item.detail}<span class="detail">{item.detail}</span>{/if}
            </span>
            <button
              type="button"
              class="make"
              aria-label="Make a task: {item.words}"
              disabled={locked}
              onclick={() => press(`make:${item.id}`, 'Make a task')}
            >
              Make a task
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  {/if}
</section>

<style>
  button {
    border: 0;
    font: inherit;
    cursor: pointer;
  }

  button:disabled {
    opacity: 0.5;
    cursor: default;
  }

  .head {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 0;
    background: none;
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }

  svg {
    width: 14px;
    height: 14px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
    transition: rotate var(--fast) var(--ease);
  }

  svg.open {
    rotate: 90deg;
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 0;
  }

  li + li {
    border-top: 1px solid var(--border);
  }

  .words {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
    overflow-wrap: anywhere;
  }

  .title {
    font-size: var(--text-sm);
    line-height: var(--leading-snug);
  }

  .detail {
    font-size: var(--text-xs);
    color: var(--fg-muted);
  }

  .make,
  .added button {
    flex: none;
    padding: 4px 10px;
    border-radius: 999px;
    background: var(--bg-active);
    font-size: var(--text-xs);
    font-weight: 500;
    color: var(--fg);
  }

  .added {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin: 0 0 4px;
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
</style>

<script lang="ts" module>
  import type { TodayStep } from '../../lib/types'

  /** A step and the break after it, which goes where the step goes. */
  export interface TodayItem {
    step: TodayStep
    rest?: TodayStep
  }
</script>

<script lang="ts">
  // The steps left of a list, to take out, move, lengthen or add to, for this
  // once.

  import { focusOnMount } from '../../lib/ui/focus'
  import IconButton from '../ui/IconButton.svelte'
  import Stepper from './Stepper.svelte'
  import type { Intent } from './intent'

  let {
    items = $bindable(),
    intent,
    onedit,
  }: {
    items: TodayItem[]
    intent: Intent
    onedit: () => void
  } = $props()

  let what = $state('')

  function move(at: number, by: number) {
    const [item] = items.splice(at, 1)
    items.splice(at + by, 0, item!)
    onedit()
  }

  function add() {
    if (!what.trim()) return
    items.push({ step: { what: what.trim() } })
    what = ''
    onedit()
  }
</script>

<ul>
  {#each items as item, at (item.step.id ?? `new-${at}`)}
    <li>
      <div class="lead">
        <span>{item.step.what}</span>
        <IconButton
          icon="chevron"
          label="Move {item.step.what} up"
          size="small"
          class="up"
          disabled={at === 0}
          onclick={() => move(at, -1)}
        />
        <IconButton
          icon="chevron"
          label="Move {item.step.what} down"
          size="small"
          class="down"
          disabled={at === items.length - 1}
          onclick={() => move(at, 1)}
        />
        <IconButton
          icon="close"
          label="Take out {item.step.what}"
          size="small"
          onclick={() => {
            items.splice(at, 1)
            onedit()
          }}
        />
      </div>
      {#if item.step.seconds}
        <div class="time">
          <Stepper
            name="time"
            unit={item.step.seconds < 60 ? 's' : 'min'}
            step={item.step.seconds > 60 ? 1 : item.step.seconds === 60 ? 0.5 : 5}
            min={item.step.seconds < 60 ? 5 : 0.5}
            value={item.step.seconds < 60
              ? item.step.seconds
              : Math.round(item.step.seconds / 6) / 10}
            onchange={(n) => {
              const seconds = item.step.seconds! < 60 ? n : Math.round(n * 60)
              item.step = { ...item.step, seconds }
              onedit()
            }}
          />
        </div>
      {/if}
    </li>
  {/each}
</ul>

<form
  onsubmit={(e) => {
    e.preventDefault()
    add()
  }}
>
  <input
    class="field"
    bind:value={what}
    placeholder="Add a step…"
    aria-label="Add a step"
    use:focusOnMount={intent?.type === 'add'}
  />
</form>

<style>
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    padding: var(--sp-2) 0;
    border-bottom: 1px solid var(--border);
  }
  .lead {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
  }
  .lead span {
    flex: 1;
    min-width: 0;
  }
  .lead :global(.up svg) {
    rotate: -90deg;
  }
  .lead :global(.down svg) {
    rotate: 90deg;
  }
  .time {
    display: flex;
    max-width: 200px;
  }
  form {
    padding-top: var(--sp-3);
  }
</style>

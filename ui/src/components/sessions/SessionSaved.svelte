<script lang="ts">
  // A saved session, read and changed in one place. Its steps are a list to
  // read; pressing one opens its fields under it. Kept as it is changed, so
  // there is no Save.

  import { tick } from 'svelte'
  import { dateFormat } from '../../lib/format'
  import { phone } from '../../lib/phone/phone.svelte'
  import { lookOf } from '../../lib/sessions/sessions'
  import { sessions } from '../../lib/sessions/sessions.svelte'
  import { app } from '../../lib/state.svelte'
  import { daysApart, isoDate, todayIso } from '../../lib/time'
  import type { SavedStep, SessionLook } from '../../lib/types'
  import type { ActionPaneSpec } from '../../lib/ui/action-pane'
  import { focusOnMount } from '../../lib/ui/focus'
  import { reorder } from '../../lib/ui/reorder'
  import type { SwipeAction } from '../../lib/ui/swipe'
  import type { MenuItem } from '../../lib/ui/menu'
  import DetailShell from '../ui/DetailShell.svelte'
  import Icon from '../ui/Icon.svelte'
  import SwipeRow from '../ui/SwipeRow.svelte'
  import { addToTasks } from './actions'
  import SessionHead from './SessionHead.svelte'
  import { durationWords } from './unit'

  let {
    onback,
    onclose,
  }: {
    /** To the list, where it is in the pane. */
    onback?: () => void
    onclose: () => void
  } = $props()

  /** A line at the top with the way out, or back to the list. */
  const headed = $derived(phone.on || !!onback)

  const LOOKS: SessionLook[] = ['windDown', 'stretch', 'focus', 'review', 'checklist', 'other']
  const MOST_ROUNDS = 20

  const saved = $derived(sessions.editing)
  /** It is under way itself: there is nothing to start, or to change for today. */
  const going = $derived(
    sessions.open.find((s) => s.from.type === 'saved' && s.from.id === saved?.id)?.id,
  )
  const looks = $derived(saved && !LOOKS.includes(saved.look) ? [...LOOKS, saved.look] : LOOKS)
  const rounds = $derived(
    Array.from({ length: Math.max(MOST_ROUNDS, saved?.rounds ?? 1) }, (_, i) => i + 1),
  )

  /** "Last done Sunday", or nothing. */
  const last = $derived.by(() => {
    if (!saved?.lastDone) return ''
    const day = isoDate(new Date(saved.lastDone))
    const ago = daysApart(day, todayIso())
    if (ago <= 0) return 'Last done today'
    if (ago === 1) return 'Last done yesterday'
    const format: Intl.DateTimeFormatOptions =
      ago < 7 ? { weekday: 'long' } : { month: 'short', day: 'numeric' }
    return `Last done ${dateFormat(format).format(new Date(saved.lastDone))}`
  })

  // Steps have no ids, so each gets one here: a field keeps the keyboard when
  // its step moves. A copy read again from another device is made of new
  // objects, and takes the ids of the places they stand in.
  const ids = new WeakMap<SavedStep, number>()
  let nextId = 0
  let placed: number[] = []
  const rows = $derived.by(() => {
    const steps = saved?.steps ?? []
    const known = new Set(steps.map((s) => ids.get(s)))
    const out = steps.map((step, at) => {
      let id = ids.get(step)
      if (id === undefined) {
        const was = placed[at]
        id = was !== undefined && !known.has(was) ? was : nextId++
        known.add(id)
        ids.set(step, id)
      }
      return { id, step }
    })
    placed = out.map((r) => r.id)
    return out
  })

  let openId = $state<number | null>(null)
  let root = $state<HTMLElement | null>(null)
  let starting = $state(false)

  const rowButton = (id: number) => root?.querySelector<HTMLElement>(`[data-step="${id}"]`)

  function facts(step: SavedStep): string {
    return [
      step.seconds ? durationWords(step.seconds) : '',
      step.rest ? 'Break' : '',
      step.ask?.to === 'journal' ? 'Asks for your journal' : '',
      step.ask?.to === 'tracker' ? 'Asks for a number' : '',
    ]
      .filter(Boolean)
      .join(' · ')
  }

  const words = (step: SavedStep) => step.what.trim() || (step.rest ? 'Break' : 'New step')

  function patch(at: number, how: (step: SavedStep) => void) {
    sessions.change((s) => {
      const step = s.steps[at]
      if (step) how(step)
    })
  }

  /** An empty field is somebody about to type another number, and only once it is
   *  left does it take the time away. A break has to have one, so it would stop
   *  being a break. */
  function minutes(at: number, value: string, left = false) {
    const seconds = Math.round(Number(value) * 60)
    if (!(seconds > 0) && !left) return
    patch(at, (step) => {
      step.seconds = seconds > 0 ? seconds : undefined
      if (!step.seconds) step.rest = undefined
    })
  }

  function move(from: number, to: number) {
    if (to < 0 || to >= rows.length || to === from) return
    sessions.change((s) => {
      const [step] = s.steps.splice(from, 1)
      if (step) s.steps.splice(to, 0, step)
    })
  }

  /** A finger's drag: `before` is the step it goes in front of, or null for
   *  the end. */
  function moveBefore(id: string, before: string | null) {
    const from = rows.findIndex((r) => String(r.id) === id)
    if (from < 0) return
    const others = rows.filter((_, i) => i !== from)
    const to = before === null ? others.length : others.findIndex((r) => String(r.id) === before)
    move(from, to)
  }

  function toLeft(at: number): SwipeAction[] {
    return [
      {
        label: 'Remove',
        icon: 'trash',
        color: 'var(--danger)',
        goes: true,
        run: () => remove(at),
      },
    ]
  }

  /** Open a step's fields, with the keyboard in its first. */
  async function write(id: number) {
    openId = id
    await tick()
    root?.querySelector<HTMLInputElement>('[data-what]')?.focus()
  }

  /** A new step at `at`, ready to be typed. */
  async function add(at: number) {
    sessions.change((s) => void s.steps.splice(at, 0, { what: '' }))
    await tick()
    const row = rows[at]
    if (row) await write(row.id)
  }

  function addAtEnd() {
    const end = rows.at(-1)
    // One still blank is the one to type in.
    if (end && !end.step.what.trim() && !end.step.rest) void write(end.id)
    else void add(rows.length)
  }

  async function remove(at: number) {
    openId = null
    sessions.removeStep(at)
    await tick()
    const near = rows[Math.min(at, rows.length - 1)]
    if (near) rowButton(near.id)?.focus()
    else root?.querySelector<HTMLElement>('[data-add]')?.focus()
  }

  async function rowKey(e: KeyboardEvent, at: number, id: number) {
    if (!e.altKey || (e.key !== 'ArrowUp' && e.key !== 'ArrowDown')) return
    e.preventDefault()
    e.stopPropagation()
    move(at, at + (e.key === 'ArrowUp' ? -1 : 1))
    await tick()
    rowButton(id)?.focus()
  }

  // An open step answers Escape before the column or pane round it does.
  function onkeydown(e: KeyboardEvent) {
    if (e.key !== 'Escape' || openId === null) return
    e.preventDefault()
    e.stopPropagation()
    const id = openId
    openId = null
    rowButton(id)?.focus()
  }

  // ── dragging, with a pointer ─────────────────────────────────────────

  let dragging = $state<number | null>(null)
  let over = $state<{ id: number; after: boolean } | null>(null)

  function dragStart(e: DragEvent, id: number) {
    dragging = id
    if (!e.dataTransfer) return
    e.dataTransfer.effectAllowed = 'move'
    // WebKit starts no drag without something to carry.
    e.dataTransfer.setData('text/plain', String(id))
  }

  function dragOver(e: DragEvent, id: number) {
    if (dragging === null) return
    e.preventDefault()
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect()
    const after = e.clientY > box.top + box.height / 2
    if (over?.id !== id || over.after !== after) over = { id, after }
  }

  function drop(e: DragEvent) {
    e.preventDefault()
    const from = rows.findIndex((r) => r.id === dragging)
    const at = rows.findIndex((r) => r.id === over?.id)
    if (from >= 0 && at >= 0) {
      let to = at + (over?.after ? 1 : 0)
      if (from < to) to--
      move(from, to)
    }
    endDrag()
  }

  function endDrag() {
    dragging = null
    over = null
  }

  // ── the row over it ──────────────────────────────────────────────────

  async function start() {
    if (!saved) return
    starting = true
    await sessions.start({ type: 'saved', id: saved.id })
    starting = false
  }

  function more(): MenuItem[] {
    const one = saved
    if (!one) return []
    const items: MenuItem[] = []
    if (sessions.startable) {
      if (!going) {
        items.push({ label: 'Change today…', icon: 'hourglass', run: () => void sessions.adjust() })
      }
      if (sessions.stored && app.canShow('todo')) {
        items.push({
          label: 'Add to tasks',
          icon: 'plus',
          run: () => void addToTasks(one.name.trim(), { type: 'saved', id: one.id }),
        })
      }
    }
    if (sessions.stored) {
      items.push({
        label: 'Delete',
        icon: 'trash',
        danger: true,
        run: () => void sessions.remove(one.id),
      })
    } else if (!sessions.startable) {
      items.push({ label: 'Discard', icon: 'trash', danger: true, run: onback ?? onclose })
    }
    return items
  }

  const spec = $derived<ActionPaneSpec>({
    // Otherwise the way out is in the line at the top.
    back: headed ? undefined : { label: 'Close', run: onclose },
    main: going
      ? { id: 'start', label: 'Go on', icon: 'play', run: () => sessions.bring(going) }
      : sessions.startable
        ? { id: 'start', label: 'Start', icon: 'play', disabled: starting, run: () => void start() }
        : null,
    actions: [],
    more,
  })
</script>

{#if saved}
  <div class="saved" role="presentation" bind:this={root} {onkeydown}>
    {#if headed}
      <SessionHead title={sessions.stored ? 'Session' : 'New session'} {onback} {onclose} />
    {/if}
    <DetailShell {spec} label="Actions for this session">
      <div class="scroll body">
        <input
          class="title"
          placeholder="Name this session"
          aria-label="Name"
          value={saved.name}
          use:focusOnMount={!sessions.stored && !saved.name}
          oninput={(e) => {
            const name = e.currentTarget.value
            sessions.change((s) => void (s.name = name))
          }}
          onkeydown={(e) => {
            const first = rows[0]
            if (e.key === 'Enter' && first && !first.step.what.trim()) void write(first.id)
          }}
        />

        <div class="quiet">
          <select
            class="field-quiet"
            aria-label="What sort"
            value={saved.look}
            onchange={(e) => {
              const look = e.currentTarget.value as SessionLook
              sessions.change((s) => void (s.look = look))
            }}
          >
            {#each looks as look (look)}
              <option value={look}>{lookOf(look).label}</option>
            {/each}
          </select>
          <select
            class="field-quiet"
            aria-label="Rounds"
            value={saved.rounds || 1}
            onchange={(e) => {
              const n = Number(e.currentTarget.value)
              sessions.change((s) => void (s.rounds = n))
            }}
          >
            {#each rounds as n (n)}
              <option value={n}>{n === 1 ? 'Once' : `${n} rounds`}</option>
            {/each}
          </select>
          {#if last}<span>{last}</span>{/if}
        </div>

        <h3 class="eyebrow">Steps</h3>
        <ol use:reorder={{ move: moveBefore }}>
          {#each rows as { id, step }, at (id)}
            <li
              data-order={id}
              class:dragging={dragging === id}
              class:before={over?.id === id && !over.after}
              class:after={over?.id === id && over.after}
              draggable={!phone.on && openId !== id}
              ondragstart={(e) => dragStart(e, id)}
              ondragover={(e) => dragOver(e, id)}
              ondrop={drop}
              ondragend={endDrag}
            >
              <SwipeRow toLeft={() => toLeft(at)} disabled={openId === id}>
                <div class="line">
                  <button
                    type="button"
                    class="step"
                    data-step={id}
                    aria-expanded={openId === id}
                    onclick={() => (openId = openId === id ? null : id)}
                    onkeydown={(e) => void rowKey(e, at, id)}
                  >
                    <span class="lead" aria-hidden="true">
                      <span class="number">{at + 1}</span>
                      {#if !phone.on}
                        <span class="grip"><Icon name="grip" size={14} /></span>
                      {/if}
                    </span>
                    <span class="what" class:blank={!step.what.trim()}>{words(step)}</span>
                    <span class="facts">{facts(step)}</span>
                  </button>
                  {#if phone.on}
                    <span class="grip" data-grip aria-hidden="true">
                      <Icon name="grip" size={18} />
                    </span>
                  {/if}
                </div>
              </SwipeRow>

              {#if openId === id}
                <div class="fields">
                  <label>
                    <span class="field-label">What</span>
                    <input
                      class="field"
                      data-what
                      value={step.what}
                      oninput={(e) => {
                        const what = e.currentTarget.value
                        patch(at, (s) => (s.what = what))
                      }}
                      onkeydown={(e) => {
                        if (e.key !== 'Enter' || e.isComposing || !step.what.trim()) return
                        e.preventDefault()
                        void add(at + 1)
                      }}
                    />
                  </label>
                  <label>
                    <span class="field-label">How it’s done</span>
                    <input
                      class="field"
                      value={step.how ?? ''}
                      oninput={(e) => {
                        const how = e.currentTarget.value
                        patch(at, (s) => (s.how = how || undefined))
                      }}
                    />
                  </label>
                  <label>
                    <span class="field-label">Minutes</span>
                    <input
                      class="field minutes"
                      type="number"
                      min="0"
                      step="0.5"
                      value={step.seconds ? Math.round((step.seconds / 60) * 100) / 100 : ''}
                      oninput={(e) => minutes(at, e.currentTarget.value)}
                      onchange={(e) => minutes(at, e.currentTarget.value, true)}
                    />
                  </label>
                  <div class="checks">
                    <label>
                      <input
                        type="checkbox"
                        checked={!!step.rest}
                        disabled={!step.seconds || step.ask?.to === 'tracker'}
                        onchange={(e) => {
                          const rest = e.currentTarget.checked
                          patch(at, (s) => {
                            s.rest = rest || undefined
                            if (rest) s.ask = undefined
                          })
                        }}
                      />
                      A break
                    </label>
                    {#if step.ask?.to === 'tracker'}
                      <span>Asks for a number</span>
                    {:else}
                      <label>
                        <input
                          type="checkbox"
                          checked={step.ask?.to === 'journal'}
                          disabled={step.rest}
                          onchange={(e) => {
                            const asks = e.currentTarget.checked
                            patch(at, (s) => (s.ask = asks ? { to: 'journal' } : undefined))
                          }}
                        />
                        Ask for my journal
                      </label>
                    {/if}
                  </div>
                  <div class="moves">
                    <button
                      type="button"
                      class="btn btn-sm"
                      disabled={at === 0}
                      onclick={() => move(at, at - 1)}>Move up</button
                    >
                    <button
                      type="button"
                      class="btn btn-sm"
                      disabled={at === rows.length - 1}
                      onclick={() => move(at, at + 1)}>Move down</button
                    >
                    <button type="button" class="btn btn-sm" onclick={() => void remove(at)}>
                      Remove
                    </button>
                  </div>
                </div>
              {/if}
            </li>
          {/each}
        </ol>
        <button type="button" class="add" data-add onclick={addAtEnd}>
          <Icon name="plus" size={14} />Add a step
        </button>
        {#if sessions.startable && !going}
          <p class="note">Changes here are for every time. For today only, use Change today…</p>
        {/if}
      </div>
    </DetailShell>
  </div>
{/if}

<style>
  .saved {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .body {
    flex: 1;
    min-height: 0;
    padding: 0 var(--sp-4) var(--sp-8);
  }
  .title {
    width: 100%;
    border: none;
    background: none;
    color: var(--fg);
    font-size: var(--text-lg);
    font-weight: 600;
    letter-spacing: var(--track-title);
    line-height: var(--leading-snug);
    user-select: text;
  }
  .title:focus:not(:focus-visible) {
    outline: none;
  }
  .quiet {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-1) var(--sp-2);
    margin-top: var(--sp-2);
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .quiet select {
    width: auto;
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  h3 {
    margin: var(--sp-4) 0 var(--sp-1);
  }
  ol {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    position: relative;
    border-bottom: 1px solid var(--border);
  }
  li.dragging {
    opacity: 0.45;
  }
  /* Where a dropped step would land: a line along the edge it goes against. */
  li.before::before,
  li.after::after {
    content: '';
    position: absolute;
    left: 0;
    right: 0;
    height: 2px;
    background: var(--accent);
  }
  li.before::before {
    top: -1px;
  }
  li.after::after {
    bottom: -1px;
  }
  .line {
    display: flex;
    align-items: center;
  }
  .step {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    width: 100%;
    min-height: var(--row-h);
    padding: var(--sp-2) 0;
    text-align: left;
  }
  .step:hover {
    background: var(--bg-hover);
  }
  .lead {
    flex: none;
    display: grid;
    place-items: center;
    width: 20px;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
  }
  .lead > span {
    grid-area: 1 / 1;
  }
  .lead .grip {
    display: grid;
    visibility: hidden;
    cursor: grab;
  }
  :global(:root:not([data-phone])) .step:hover .grip {
    visibility: visible;
  }
  :global(:root:not([data-phone])) .step:hover .number {
    visibility: hidden;
  }
  .what {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .blank {
    color: var(--fg-faint);
  }
  .facts {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    text-align: right;
  }
  .fields {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding: var(--sp-1) 0 var(--sp-3);
  }
  .minutes {
    width: 6.5rem;
  }
  .checks {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2) var(--sp-4);
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .checks label {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
  }
  .moves {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1);
  }
  .add {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    min-height: var(--ctl);
    margin-top: var(--sp-2);
    color: var(--accent);
    font-size: var(--text-sm);
    font-weight: 500;
  }
  .note {
    margin: var(--sp-3) 0 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  :global([data-phone]) .body {
    padding-bottom: var(--fab-clear);
  }
  :global([data-phone]) .step,
  :global([data-phone]) .add,
  :global([data-phone]) .checks label,
  :global([data-phone]) .moves .btn,
  :global([data-phone]) .quiet select {
    min-height: 44px;
  }
</style>

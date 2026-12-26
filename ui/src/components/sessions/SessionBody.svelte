<script lang="ts">
  // Whichever screen of one session is showing. The column in Tasks and the
  // pane over the right edge are two frames round this.

  import { untrack } from 'svelte'
  import { sessions } from '../../lib/sessions/sessions.svelte'
  import type { SittingId, TodayChange } from '../../lib/types'
  import SessionDone from './SessionDone.svelte'
  import SessionNow from './SessionNow.svelte'
  import SessionReady from './SessionReady.svelte'
  import SessionSaved from './SessionSaved.svelte'
  import SessionToday from './SessionToday.svelte'
  import type { Intent } from './intent'

  let { onclose }: { onclose: () => void } = $props()

  /** "Change today" asked for on this one under way, and not the one looked at. */
  let changing = $state<{ intent: Intent; id: SittingId } | null>(null)
  /** The one being finished early. */
  let finishing = $state<SittingId | null>(null)

  const front = $derived(sessions.front)
  const ready = $derived(sessions.ready)
  // Its own, whichever comes to the front meanwhile: steps are numbered from 1
  // in every session, so another's would be renamed.
  const target = $derived(
    changing ? sessions.open.find((s) => s.id === changing?.id) : ready?.sitting,
  )

  function change(intent: Intent) {
    if (!front) return
    changing = { intent, id: front.id }
    sessions.place = 'today'
  }

  function back() {
    if (!changing) return sessions.backFromToday()
    changing = null
    sessions.place = 'now'
  }

  function use(to: TodayChange) {
    if (!changing && ready) {
      void sessions.start(ready.from, to)
      return
    }
    sessions.press({ type: 'change', change: to }, changing?.id)
    back()
  }

  // Never a frame with nothing in it: what a screen was about can be finished,
  // thrown away or deleted from somewhere else.
  $effect(() => {
    const place = sessions.place
    if (place !== 'today') changing = null
    const gone =
      (place === 'now' && !front) ||
      (place === 'ready' && !ready) ||
      (place === 'saved' && !sessions.editing) ||
      (place === 'today' && !target)
    if (!gone) return
    untrack(() => {
      if (place !== 'today') return onclose()
      changing = null
      if (sessions.editing) sessions.backFromToday()
      else if (front) sessions.place = 'now'
      else onclose()
    })
  })
</script>

{#if sessions.place === 'ready' && ready}
  <SessionReady from={ready.from} sitting={ready.sitting} {onclose} />
{:else if sessions.place === 'today' && target}
  {#key target.id}
    <SessionToday
      sitting={target}
      intent={changing?.intent ?? null}
      onuse={use}
      oncancel={back}
      {onclose}
    />
  {/key}
{:else if sessions.place === 'saved' && sessions.editing}
  {#key sessions.editing.id}
    <SessionSaved {onclose} />
  {/key}
{:else if sessions.place === 'now' && front}
  {#key front.id}
    {#if front.look !== 'clock' && (front.current === undefined || finishing === front.id)}
      <SessionDone sitting={front} oncarryon={() => (finishing = null)} {onclose} />
    {:else}
      <SessionNow
        sitting={front}
        onchange={change}
        onfinish={() => (finishing = front.id)}
        {onclose}
      />
    {/if}
  {/key}
{/if}

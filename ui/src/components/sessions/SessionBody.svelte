<script lang="ts">
  // Whichever screen of one session is showing. The column in Tasks and the
  // pane over the right edge are two frames round this. With no page of them
  // in Tasks, the pane shows the list too.

  import { untrack } from 'svelte'
  import { sessions } from '../../lib/sessions/sessions.svelte'
  import { app } from '../../lib/state.svelte'
  import type { TodayChange } from '../../lib/types'
  import type { Intent } from './intent'
  import SessionDone from './SessionDone.svelte'
  import SessionNow from './SessionNow.svelte'
  import SessionReady from './SessionReady.svelte'
  import SessionSaved from './SessionSaved.svelte'
  import SessionsPane from './SessionsPane.svelte'
  import SessionToday from './SessionToday.svelte'

  let { onclose }: { onclose: () => void } = $props()

  const front = $derived(sessions.front)
  const ready = $derived(sessions.ready)
  const changing = $derived(sessions.changing)
  // Its own, whichever comes to the front meanwhile: steps are numbered from 1
  // in every session, so another's would be renamed.
  const target = $derived(
    changing ? sessions.open.find((s) => s.id === changing.id) : ready?.sitting,
  )
  /** From one session back to the list, where the list is in here. */
  const onback = $derived(app.canShow('todo') ? undefined : () => void sessions.showList())

  function use(to: TodayChange) {
    if (!changing && ready) {
      void sessions.start(ready.from, to)
      return
    }
    sessions.press({ type: 'change', change: to }, changing?.id)
    sessions.backFromToday()
  }

  // Never a frame with nothing in it: what a screen was about can be finished,
  // thrown away or deleted from somewhere else.
  $effect(() => {
    const place = sessions.place
    const gone =
      (place === 'now' && !front) ||
      (place === 'ready' && !ready) ||
      (place === 'saved' && !sessions.editing) ||
      (place === 'today' && !target)
    if (!gone) return
    untrack(() => {
      if (place === 'today' && (sessions.editing || front)) sessions.backFromToday()
      else onclose()
    })
  })
</script>

{#if sessions.place === 'list'}
  <SessionsPane {onclose} />
{:else if sessions.place === 'ready' && ready}
  <SessionReady from={ready.from} sitting={ready.sitting} {onback} {onclose} />
{:else if sessions.place === 'today' && target}
  {#key target.id}
    <SessionToday
      sitting={target}
      intent={changing?.intent ?? null}
      onuse={use}
      oncancel={() => sessions.backFromToday()}
      {onclose}
    />
  {/key}
{:else if sessions.place === 'saved' && sessions.editing}
  {#key sessions.editing.id}
    <SessionSaved {onback} {onclose} />
  {/key}
{:else if sessions.place === 'now' && front}
  {#key front.id}
    {#if front.look !== 'clock' && (front.current === undefined || sessions.finishing === front.id || sessions.closing)}
      <SessionDone
        sitting={front}
        oncarryon={() => (sessions.finishing = null)}
        {onback}
        {onclose}
      />
    {:else}
      <SessionNow
        sitting={front}
        onchange={(intent: Intent) => sessions.changeToday(intent)}
        onfinish={() => (sessions.finishing = front.id)}
        {onback}
        {onclose}
      />
    {/if}
  {/key}
{/if}

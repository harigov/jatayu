<script lang="ts">
  // A session looked at before it is started: what is in it, and why each
  // weight is what it is.

  import { phone } from '../../lib/phone/phone.svelte'
  import { sessions } from '../../lib/sessions/sessions.svelte'
  import type { SittingFrom, Sitting } from '../../lib/types'
  import type { ActionPaneSpec } from '../../lib/ui/action-pane'
  import type { MenuItem } from '../../lib/ui/menu'
  import { notify } from '../../lib/ui/notify.svelte'
  import DetailShell from '../ui/DetailShell.svelte'
  import { editInHealth } from './actions'
  import SessionHead from './SessionHead.svelte'
  import SessionSteps from './SessionSteps.svelte'

  let {
    from,
    sitting,
    onback,
    onclose,
  }: {
    from: SittingFrom
    sitting: Sitting
    /** To the list, where it is in the pane. */
    onback?: () => void
    onclose: () => void
  } = $props()

  /** A line at the top with the name and the way out, or back to the list. */
  const headed = $derived(phone.on || !!onback)

  let starting = $state(false)

  async function start() {
    starting = true
    await sessions.start(from)
    starting = false
  }

  async function keep() {
    const list = from
    await sessions.keep(sitting)
    // Refused, it can still be kept.
    if (!sessions.canKeep(list)) notify.success('Saved to your sessions.')
  }

  function more(): MenuItem[] {
    return [
      { label: 'Change today…', icon: 'hourglass', run: () => void sessions.adjust() },
      ...(sessions.canKeep(from)
        ? [{ label: 'Save to do again', icon: 'star' as const, run: () => void keep() }]
        : []),
      ...(from.type === 'workout'
        ? [{ label: 'Edit in Health', icon: 'pencil' as const, run: () => void editInHealth() }]
        : []),
    ]
  }

  const spec = $derived<ActionPaneSpec>({
    // Otherwise the way out is in the line at the top.
    back: headed ? undefined : { label: 'Close', run: onclose },
    title: headed ? undefined : sitting.name,
    main: {
      id: 'start',
      label: 'Start',
      icon: 'play',
      disabled: starting,
      run: () => void start(),
    },
    actions: [],
    more,
  })
</script>

{#if headed}<SessionHead title={sitting.name} {onback} {onclose} />{/if}
<DetailShell {spec} label="Actions for this session">
  <div class="body scroll">
    <SessionSteps {sitting} why />
  </div>
</DetailShell>

<style>
  .body {
    flex: 1;
    min-height: 0;
  }
  :global([data-phone]) .body {
    padding-bottom: var(--fab-clear);
  }
</style>

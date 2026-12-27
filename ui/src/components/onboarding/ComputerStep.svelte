<script lang="ts">
  // Whether Jatayu may open things on this computer, and see its screen and
  // use its mouse and keyboard. Both off until ticked: see
  // docs/plans/onboarding.md.
  import { onMount } from 'svelte'
  import { api } from '../../lib/api'
  import { agent } from '../../lib/assistant/agent.svelte'
  import { computerStepWords } from '../../lib/assistant/desk'
  import { models } from '../../lib/models/models.svelte'
  import type { StepProps } from '../../lib/onboarding/onboarding.svelte'
  import type { DeskAbilities } from '../../lib/types'
  import Stage from './Stage.svelte'

  let { done, skip, onback, at, of }: StepProps = $props()

  let open = $state(false)
  let see = $state(false)
  /** Ticked here: what was only read is not written back. */
  let touched = false
  let busy = $state(false)
  let error = $state<string | null>(null)
  /** What this computer lets Jatayu do, as its own shell reports it. */
  let can = $state<DeskAbilities | null>(null)
  const words = $derived(computerStepWords(can))

  // Setup gone through again starts from what is set.
  onMount(async () => {
    void api
      .deskAbilities()
      .then((a) => (can = a))
      .catch(() => {})
    await Promise.all([agent.loadSettings(), models.load()])
    if (touched) return
    const settings = agent.settings
    open = settings?.desktop ?? false
    see = open && (settings?.seeScreen ?? false) && (settings?.useComputer ?? false)
  })

  // The screen is only used where Jatayu may act on the computer at all, so
  // the second box takes the first with it.
  function tickOpen(on: boolean) {
    touched = true
    open = on
    if (!on) see = false
  }

  function tickSee(on: boolean) {
    touched = true
    see = on
    if (on) open = true
  }

  async function next() {
    error = null
    if (touched) {
      busy = true
      const saved = await agent.change({ desktop: open, seeScreen: see, useComputer: see })
      busy = false
      if (!saved) {
        error = 'That couldn’t be saved. Try again.'
        return
      }
    }
    await done()
  }
</script>

<Stage
  mark={{ app: 'monitor', tint: 'var(--app-assistant)' }}
  title="Let Jatayu use this computer?"
  line="Only when you ask from here. You can change this in Settings → Assistant."
  next={{ label: 'Continue', run: next, busy }}
  later={{ label: 'Not now', run: skip }}
  {onback}
  {at}
  {of}
  {error}
>
  <label class="check-row">
    <input type="checkbox" checked={open} onchange={(e) => tickOpen(e.currentTarget.checked)} />
    <span>
      <b>{words.label}</b>
      <small>{words.also}</small>
    </span>
  </label>
  <label class="check-row">
    <input type="checkbox" checked={see} onchange={(e) => tickSee(e.currentTarget.checked)} />
    <span>
      <b>See the screen and use the mouse and keyboard</b>
      <small>
        {#if models.staysHere}
          A picture of the screen is read by the model on this computer each time it looks.
        {:else}
          A picture of the screen goes to {models.sentTo} each time it looks.
        {/if}
      </small>
    </span>
  </label>
</Stage>

<style>
  .check-row + .check-row {
    margin-top: var(--sp-4);
  }
</style>

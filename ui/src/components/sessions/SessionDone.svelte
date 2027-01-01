<script lang="ts">
  // The end of a session: how hard it was, a word on it, and Finish. Nothing
  // is logged before that.

  import { sessions } from '../../lib/sessions/sessions.svelte'
  import type { Sitting } from '../../lib/types'
  import Segmented from '../ui/Segmented.svelte'
  import SessionHead from './SessionHead.svelte'

  let {
    sitting,
    oncarryon,
    onback,
    onclose,
  }: {
    sitting: Sitting
    /** Back to the steps, for one finished early. */
    oncarryon: () => void
    /** To the list, where it is in the pane. */
    onback?: () => void
    onclose: () => void
  } = $props()

  const EFFORTS = Array.from({ length: 10 }, (_, i) => ({ value: i + 1, label: `${i + 1}` }))

  let finishing = $state(false)
  /** Pressed, and not in the vault yet. What was written stays as it is. */
  const saving = $derived(finishing || sessions.closing)

  /** Where it goes, in a line. */
  const logged = $derived.by(() => {
    // A list that is exercise, such as a saved one of stretches, has no sets.
    if (sitting.exercises?.length || sitting.activity) return 'It goes to Health as a workout.'
    const written = sitting.steps.some((s) => s.ask?.to === 'journal' && s.did?.text)
    if (written) return 'What you wrote goes in your journal.'
    const timed = ['focus', 'review', 'clock', 'other'].includes(sitting.look)
    return timed ? 'The time it took goes on your calendar.' : ''
  })

  async function finish() {
    finishing = true
    await sessions.finish()
    finishing = false
  }
</script>

<SessionHead title={sitting.name} {onback} away {onclose} />

<div class="body scroll">
  <h3 class="eyebrow" id="session-effort">How hard was it?</h3>
  <Segmented
    value={sessions.ending.effort}
    options={EFFORTS}
    onchange={(n: number | null) => n && sessions.say({ effort: n })}
    disabled={saving}
    labelledby="session-effort"
  />
  <input
    class="field"
    value={sessions.ending.felt}
    oninput={(e) => sessions.say({ felt: e.currentTarget.value })}
    placeholder="A word on how it went"
    disabled={saving}
    aria-label="How it went"
  />
</div>

<footer>
  {#if sessions.closing && sessions.away}
    <p role="status">
      Your computer isn’t answering. Keep Jatayu open, and this is saved as soon as it does.
    </p>
  {:else if logged}
    <p>{logged}</p>
  {/if}
  <div>
    {#if sitting.current !== undefined}
      <button class="btn" disabled={saving} onclick={oncarryon}>Carry on</button>
    {:else if sitting.order?.length}
      <button class="btn" disabled={saving} onclick={() => sessions.undo()}>Undo</button>
    {/if}
    <button class="btn btn-primary" disabled={saving} onclick={() => void finish()}>
      {saving ? 'Saving…' : 'Finish'}
    </button>
  </div>
</footer>

<style>
  .body {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding: var(--sp-3) var(--sp-5);
  }
  h3 {
    margin: 0;
  }
  .field {
    flex: none;
    margin-top: var(--sp-2);
  }
  footer {
    flex: none;
    padding: var(--sp-3) var(--sp-5) calc(var(--safe-bottom) + var(--sp-4));
    border-top: 1px solid var(--border);
  }
  p {
    margin: 0 0 var(--sp-3);
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  footer div {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-2);
  }
  :global([data-phone]) footer .btn {
    flex: 1;
    height: 48px;
  }
</style>

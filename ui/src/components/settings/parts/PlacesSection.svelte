<script lang="ts">
  // Settings → Assistant, Computer, Places: the applications Jatayu may go
  // about in on this computer, and the names the person gave places. The first
  // is this computer's own; the names are in the vault. Drawn only where the
  // computer can go to places, and with the switches off too: what is known can
  // still be forgotten. See `docs/plans/going-places.md`.

  import { onMount } from 'svelte'
  import { api } from '../../../lib/api'
  import { app, handle } from '../../../lib/state.svelte'
  import { VaultError } from '../../../lib/types'
  import type { GoingKnown, PlaceName } from '../../../lib/types'
  import { notify } from '../../../lib/ui/notify.svelte'
  import Fold from '../Fold.svelte'
  import SettingsSection from '../SettingsSection.svelte'

  interface Props {
    /** Every switch it needs is on. */
    on: boolean
  }
  const { on }: Props = $props()

  /** `null` until read, so that no list is called empty before it is. */
  let known = $state<GoingKnown[] | null>(null)
  let names = $state<PlaceName[] | null>(null)
  let busy = $state(false)

  onMount(() => {
    void readKnown()
    void readNames()
  })

  async function readKnown() {
    try {
      known = await api.goingKnown()
    } catch (e) {
      await handle(e)
    }
  }

  async function readNames() {
    if (app.screen !== 'main') return
    try {
      names = (await api.placeNames()).names
    } catch (e) {
      // The computer with the vault may be too old to keep names.
      const older =
        e instanceof VaultError && (e.code === 'unknown_command' || e.code === 'unsupported')
      if (!older) await handle(e)
    }
  }

  async function forgetApp(one: GoingKnown) {
    busy = true
    try {
      await api.goingForget(one.id)
      known = (known ?? []).filter((k) => k.id !== one.id)
      notify.info(`Forgot ${one.app}. Jatayu will ask again the next time.`)
    } catch (e) {
      await handle(e)
    } finally {
      busy = false
    }
  }

  async function forgetName(one: PlaceName) {
    busy = true
    try {
      names = (await api.forgetPlaceName(one.says, one.app)).names
    } catch (e) {
      await handle(e)
    } finally {
      busy = false
    }
  }
</script>

<SettingsSection
  title="Places"
  note={on
    ? 'Say “Find Nick on Slack”, “Switch to the browser workspace in Paseo” or “Back”.'
    : 'Turn on everything under This computer, then say “Find Nick on Slack”.'}
>
  <div class="set-group">Apps Jatayu can go to</div>
  {#if known && known.length > 0}
    <ul class="set-list" aria-label="Apps Jatayu can go to">
      {#each known as one (one.id)}
        <li>
          <div class="set-item">
            <Fold label={one.app}>
              <ul class="lines">
                {#each one.said as line, i (i)}
                  <li>{line}</li>
                {:else}
                  <li>Nothing learned yet.</li>
                {/each}
              </ul>
            </Fold>
          </div>
          <button
            type="button"
            class="btn btn-sm btn-ghost-danger forget"
            disabled={busy}
            aria-label="Forget {one.app}"
            onclick={() => void forgetApp(one)}>Forget</button
          >
        </li>
      {/each}
    </ul>
  {:else if known}
    <p class="set-pad set-empty">Jatayu asks the first time you say to go somewhere in an app.</p>
  {/if}

  <div class="set-group">Names you gave places</div>
  {#if names && names.length > 0}
    <ul class="set-list" aria-label="Names you gave places">
      {#each names as one (`${one.app ?? ''}\n${one.says}`)}
        <li>
          <span class="set-item">{one.says} → {one.standsFor}{one.app ? ` in ${one.app}` : ''}</span
          >
          <button
            type="button"
            class="btn btn-sm btn-ghost-danger forget"
            disabled={busy}
            aria-label="Forget {one.says}"
            onclick={() => void forgetName(one)}>Forget</button
          >
        </li>
      {/each}
    </ul>
  {:else if names}
    <p class="set-pad set-empty">Say “call this one browser” to give a place a name of yours.</p>
  {/if}
</SettingsSection>

<style>
  .lines {
    margin: 0;
    padding: 0 0 0 19px;
    list-style: none;
    font-size: var(--text-sm);
    line-height: var(--leading-snug);
    color: var(--fg-muted);
  }
  .lines > li + li {
    margin-top: var(--sp-1);
  }
  :global([data-phone]) .forget {
    min-height: 44px;
  }
</style>

<script lang="ts">
  // One shortcut, as keys to press: `mod+shift+r`, `g j`. The help sheet, the
  // tooltips, the menus and the command bar all draw it with this, so a key
  // looks like a key wherever it is met.

  import { keysLabel } from '../../lib/ui/keys'
  import { appleKeyboard } from '../../lib/platform'

  let {
    keys,
    plain = false,
  }: {
    /** As the shortcut table spells it. */
    keys: string
    /** Letters alone, without the drawn key: the quiet hint at the end of a
     *  menu's row. */
    plain?: boolean
  } = $props()

  const parts = $derived(keysLabel(keys, appleKeyboard).split(' then '))
</script>

<span class="keys" class:plain>
  {#each parts as part, i (i)}
    {#if i > 0}<span class="then">then</span>{/if}
    <kbd>{part}</kbd>
  {/each}
</span>

<style>
  .keys {
    display: inline-flex;
    align-items: center;
    flex: none;
    gap: 4px;
    white-space: nowrap;
  }
  /* No keyboard on a phone, so no hints about its shortcuts. */
  :global([data-phone]) .keys {
    display: none;
  }
  .then {
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  .plain kbd {
    min-width: 0;
    padding: 0;
    border: 0;
    background: none;
    color: var(--fg-subtle);
    font-weight: 500;
  }
  .plain .then {
    display: none;
  }
</style>

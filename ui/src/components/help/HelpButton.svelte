<script lang="ts">
  // The `?` at the top right of the window. The one way into help that is
  // always in the same place, so it is on the screens before the vault is
  // open as well.

  import { help } from '../../lib/help/help.svelte'
  import Icon from '../ui/Icon.svelte'
</script>

<button
  type="button"
  class:on={help.open}
  aria-label="Help"
  aria-expanded={help.open}
  data-shortcut="app:help"
  onclick={() => help.toggle()}
>
  <Icon name="help" size={17} weight={1.7} />
</button>

<style>
  button {
    display: grid;
    place-items: center;
    flex: none;
    width: 30px;
    height: 28px;
    margin: 0 var(--sp-1);
    border-radius: var(--radius-sm);
    color: var(--fg-subtle);
    transition:
      background var(--fast) var(--ease),
      color var(--fast) var(--ease);
  }
  button:hover,
  button.on {
    background: var(--bg-hover);
    color: var(--fg);
  }
  :global([data-phone]) button {
    width: 40px;
    height: 40px;
  }
</style>

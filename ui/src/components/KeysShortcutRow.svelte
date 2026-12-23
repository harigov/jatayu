<script lang="ts">
  // The key a switch above it answers to: typed here where Jatayu claims it,
  // read here where the desktop keeps the binding and changes it itself.

  import type { KeyStatus } from '../lib/types'
  import SettingRow from './settings/SettingRow.svelte'

  let {
    name,
    keyStatus,
    current,
    draft = $bindable(),
    placeholder,
    hint,
    info,
    busy,
    onuse,
  }: {
    /** The box's name for a screen reader: "Voice typing shortcut". */
    name: string
    keyStatus: KeyStatus
    /** The combination chosen here, as it is stored. */
    current: string
    draft: string
    placeholder: string
    /** What may be typed in the box. */
    hint: string
    /** The (i)'s text, about keys worth choosing. */
    info?: string | null
    busy: boolean
    onuse: () => unknown
  } = $props()
</script>

{#if keyStatus.desktopManaged}
  <SettingRow
    label="Shortcut"
    hint="The desktop keeps this key. Change it in the desktop’s keyboard settings."
    {info}
    child
  >
    <span class="set-value">{keyStatus.shortcut || current}</span>
  </SettingRow>
{:else}
  <SettingRow label="Shortcut" {hint} {info} child>
    <form
      class="set-inline"
      onsubmit={(e) => {
        e.preventDefault()
        void onuse()
      }}
    >
      <input
        class="field"
        aria-label={name}
        {placeholder}
        spellcheck="false"
        autocomplete="off"
        bind:value={draft}
      />
      <button
        class="btn btn-outline"
        type="submit"
        disabled={busy || !draft.trim() || draft.trim() === current}
      >
        Use this shortcut
      </button>
    </form>
  </SettingRow>
{/if}

<style>
  form {
    flex-wrap: wrap;
  }
  .set-inline > .field {
    flex: 1 1 9rem;
    width: 11rem;
  }
</style>

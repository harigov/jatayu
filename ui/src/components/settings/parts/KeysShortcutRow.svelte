<script lang="ts">
  // The key a switch above it answers to: typed here where Jatayu claims it,
  // or where the desktop keeps it and can be asked for another, and only read
  // here where the desktop keeps it and changes it itself.

  import { api } from '../../../lib/api'
  import { errorMessage } from '../../../lib/errors'
  import type { KeyBinding, KeyStatus } from '../../../lib/types'
  import SettingRow from '../SettingRow.svelte'

  let {
    name,
    binding,
    keyStatus,
    current,
    draft = $bindable(),
    placeholder,
    hint,
    info,
    busy,
    onuse,
    onchosen,
  }: {
    /** The box's name for a screen reader: "Voice typing shortcut". */
    name: string
    binding: KeyBinding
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
    /** Claim the key in the box; not called where the desktop is asked for it. */
    onuse?: () => unknown
    /** The desktop has answered: any of its keys may be another now. */
    onchosen: () => unknown
  } = $props()

  /** Its own dialog is up, waiting for a yes or a no. */
  let asking = $state(false)
  let problem = $state<string | null>(null)

  /** The key in force, which there is no point in asking for again. */
  const inForce = $derived(
    !keyStatus.desktopManaged ? current : keyStatus.registered ? keyStatus.shortcut : '',
  )

  async function use() {
    if (!keyStatus.asksDesktop) {
      await onuse?.()
      return
    }
    problem = null
    asking = true
    const typed = draft
    try {
      await api.chooseShortcut(binding, typed)
      await onchosen()
    } catch (e) {
      problem = errorMessage(e)
      // Read again all the same: a refusal can cost the keys there were. What
      // was typed stays, to be put right.
      await onchosen()
      draft = typed
    } finally {
      asking = false
    }
  }
</script>

{#if keyStatus.desktopManaged && !keyStatus.asksDesktop}
  <SettingRow
    label="Shortcut"
    hint="The desktop keeps this key. Change it in the desktop’s keyboard settings."
    {info}
    child
  >
    <span class="set-value">{keyStatus.shortcut || current}</span>
  </SettingRow>
{:else}
  <SettingRow
    label="Shortcut"
    hint={asking
      ? 'Confirm it in the desktop’s dialog.'
      : keyStatus.asksDesktop
        ? `${hint} The desktop asks first.`
        : hint}
    {info}
    child
  >
    <form
      class="set-inline"
      onsubmit={(e) => {
        e.preventDefault()
        void use()
      }}
    >
      <input
        class="field"
        aria-label={name}
        {placeholder}
        spellcheck="false"
        autocomplete="off"
        disabled={asking}
        bind:value={draft}
      />
      <button
        class="btn btn-outline"
        type="submit"
        disabled={busy || asking || !draft.trim() || draft.trim() === inForce}
      >
        Use this shortcut
      </button>
    </form>
  </SettingRow>
  {#if problem}<p class="set-pad set-problem" role="alert">{problem}</p>{/if}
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

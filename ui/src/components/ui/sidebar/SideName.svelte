<script lang="ts">
  // The field a new or renamed thing is named in, standing where its row
  // will be. Enter and leaving the field keep the name; Escape drops it.
  //
  // Use it in a sidebar, for a name and nothing else. A field with more to it
  // than a name is a dialog (`Sheet`).

  import { focusOnMount } from '../../../lib/ui/focus'

  let {
    value = $bindable(),
    placeholder,
    label,
    oncommit,
    oncancel,
  }: {
    value: string
    placeholder?: string
    /** The field's name, where it has no placeholder to say it. */
    label?: string
    /** Keep what is typed. Also called on leaving the field, so it must
     *  make nothing of a name already kept or dropped. */
    oncommit: () => unknown
    oncancel: () => void
  } = $props()
</script>

<input
  class="side-new"
  aria-label={label}
  {placeholder}
  bind:value
  use:focusOnMount
  onblur={() => oncommit()}
  onkeydown={(e) => {
    if (e.key === 'Enter') void oncommit()
    if (e.key === 'Escape') oncancel()
  }}
/>

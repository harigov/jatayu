<script lang="ts">
  // A button that is only an icon: a dialog's close, a row's delete, the ⋯.
  //
  // There were about thirty of these, each with a `.close` or an `.icon-btn` of
  // its own, from 22 to 36 pixels across, some round and some square, some
  // named for a screen reader and some not. What it does is `label`: said
  // aloud, and shown as its tooltip with the key it has (`Tooltips.svelte`), so
  // there is no `title` to write as well. See docs/plans/consistency.md.

  import type { HTMLButtonAttributes } from 'svelte/elements'
  import type { IconName } from '../../lib/icons'
  import Icon from './Icon.svelte'

  let {
    icon,
    label,
    size = 'medium',
    danger = false,
    on,
    busy = false,
    menu = false,
    filled = false,
    shortcut,
    class: extra = '',
    button = $bindable(null),
    ...rest
  }: {
    icon: IconName
    /** What pressing it does: "Delete", "Move to…". */
    label: string
    /** 28 inside a row or a field, 32, or 36 in a header. */
    size?: 'small' | 'medium' | 'large'
    /** Removes something: red under the pointer. */
    danger?: boolean
    /** A toggle, and whether it is on. Leave out for anything else. */
    on?: boolean
    /** Working on it: the icon turns. */
    busy?: boolean
    /** Opens a menu. */
    menu?: boolean
    filled?: boolean
    /** Its row in the shortcut table: "mail:archive". */
    shortcut?: string
    class?: string
    button?: HTMLButtonElement | null
  } & Omit<HTMLButtonAttributes, 'class' | 'aria-label' | 'title'> = $props()

  const ICON = { small: 15, medium: 16, large: 18 }
</script>

<button
  type="button"
  {...rest}
  bind:this={button}
  class={['icon-button', size, extra, { danger, on, busy, starred: on && icon === 'star' }]}
  aria-label={label}
  aria-pressed={on}
  aria-haspopup={menu ? 'menu' : undefined}
  data-shortcut={shortcut}
>
  <Icon name={icon} size={ICON[size]} {filled} />
</button>

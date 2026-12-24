<script lang="ts">
  // The heading over a run of sidebar rows, with the small button that adds
  // one to it.
  //
  // Use it for every heading in a sidebar. More buttons than the one, or one
  // that is not an add (a sync that turns, a Select), go in as children,
  // before it. Not for a heading inside a page, which is an `.eyebrow`.

  import type { Snippet } from 'svelte'
  import type { ClassValue, HTMLAttributes } from 'svelte/elements'
  import type { IconName } from '../../../lib/icons'
  import Icon from '../Icon.svelte'

  let {
    label,
    add,
    children,
    class: kind,
    before,
    ...rest
  }: Omit<HTMLAttributes<HTMLDivElement>, 'class' | 'children'> & {
    label: string
    add?: {
      /** The button's name: it is only an icon. */
      label: string
      run: () => unknown
      icon?: IconName
      size?: number
      disabled?: boolean
    }
    children?: Snippet
    class?: ClassValue
    /** Attributes ahead of the class (`SideRow`). */
    before?: HTMLAttributes<HTMLDivElement>
  } = $props()
</script>

<div {...{ ...before, class: ['side-head', kind], ...rest }}>
  <span class="eyebrow">{label}</span>
  {@render children?.()}
  {#if add}
    <button
      {...{
        class: 'side-add',
        'aria-label': add.label,
        disabled: add.disabled,
        onclick: () => add.run(),
      }}
    >
      <Icon name={add.icon ?? 'plus'} size={add.size ?? 15} />
    </button>
  {/if}
</div>

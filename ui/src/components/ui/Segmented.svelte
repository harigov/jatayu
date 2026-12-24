<script lang="ts" generics="T">
  // A segmented control: a few choices, all on show, one of them on.
  //
  // Use it for one value inside a form or above a list, when the choices are
  // few and each is a word or two. On a settings page use `Choice`, which
  // draws this or a menu by how many there are. Not for a page's own sections
  // (`SubTabs`), and not for choices that carry facts or buttons of their own
  // (a theme, a local model, a swatch): those are cards to pick from.

  let {
    value,
    options,
    onchange,
    label,
    labelledby,
    describedby,
    id,
    class: kind,
    optionClass,
    disabled,
    type,
    tabindex,
    keys = false,
  }: {
    value: T
    options: readonly {
      value: NoInfer<T>
      label: string
      disabled?: boolean
      /** A line about it, shown as a tooltip. */
      title?: string
      /** Its name where the label is too short to say it. */
      name?: string
      /** A typeface, for a choice of typefaces. */
      font?: string
    }[]
    onchange: (value: T) => unknown
    /** The group's name, or `labelledby`: the id of the words that name it. */
    label?: string
    labelledby?: string
    describedby?: string
    id?: string
    /** Classes of the group, beside `seg-group`. A screen that styles them
     *  reaches them through `:global`. */
    class?: string
    /** A class for each choice, where a screen dresses them its own way. */
    optionClass?: string
    /** The whole control: given at all, the group dims when it is true. */
    disabled?: boolean
    /** `button` inside a form, where a button without it would send it. */
    type?: 'button'
    /** The group's own, where it takes the focus to hear the keys. */
    tabindex?: number
    /** The arrows move the choice, as in any group of radio buttons, and the
     *  group is one stop of Tab. `first`: with nothing picked, any arrow
     *  picks the first. */
    keys?: boolean | 'first'
  } = $props()

  const at = $derived(options.findIndex((o) => o.value === value))

  function onkeydown(e: KeyboardEvent & { currentTarget: HTMLElement }) {
    const step =
      e.key === 'ArrowRight' || e.key === 'ArrowDown'
        ? 1
        : e.key === 'ArrowLeft' || e.key === 'ArrowUp'
          ? -1
          : 0
    if (step === 0 || disabled) return
    e.preventDefault()
    const n = options.length
    const from = at < 0 && keys === 'first' ? -step : at
    for (let i = 1; i <= n; i++) {
      const next = (((from + step * i) % n) + n) % n
      const option = options[next]
      if (!option || option.disabled) continue
      onchange(option.value)
      e.currentTarget.querySelectorAll<HTMLButtonElement>('button')[next]?.focus()
      return
    }
  }

  // Spread, so that the attributes come in the order each screen wrote them
  // before this part: the phone check compares the markup of two runs as text.
  const group = $derived.by(() => {
    const classes = ['seg-group', kind, disabled && 'disabled']
    const names = {
      'aria-label': label,
      'aria-labelledby': labelledby,
      'aria-describedby': describedby,
      onkeydown: keys ? onkeydown : undefined,
    }
    return disabled === undefined
      ? { class: classes, role: 'radiogroup', ...names }
      : { role: 'radiogroup', tabindex, id, class: classes, ...names }
  })
</script>

<!-- The radios inside take the focus, so the group needs no tabindex. -->
<div {...group}>
  {#each options as o, i (i)}
    <button
      {...{
        type,
        role: 'radio',
        class: ['seg-opt', optionClass, i === at && 'on'],
        'aria-checked': i === at,
        'aria-label': o.name,
        title: o.title,
        tabindex: keys ? (i === at || (at < 0 && i === 0) ? 0 : -1) : undefined,
        disabled: disabled || o.disabled,
        onclick: () => onchange(o.value),
      }}
      style:font-family={o.font}
    >
      {o.label}
    </button>
  {/each}
</div>

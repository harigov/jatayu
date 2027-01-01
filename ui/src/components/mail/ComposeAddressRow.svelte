<script lang="ts">
  // One of To, Cc and Bcc as it is drawn: the chips, the field being typed in
  // and who it suggests. The draft, what is typed, the suggestions and the
  // chip being dragged are the sheet's (`MailCompose`), since all three rows
  // share them.

  import { phone } from '../../lib/phone/phone.svelte'
  import { focusOnMount } from '../../lib/ui/focus'
  import type { MailAddress } from '../../lib/types'
  import Icon from '../ui/Icon.svelte'

  type Field = 'to' | 'cc' | 'bcc'

  let {
    field,
    label,
    addresses,
    typed,
    suggestions,
    active,
    lifted,
    dropInto,
    offerCcBcc = false,
    focus = false,
    on,
  }: {
    field: Field
    label: string
    addresses: MailAddress[]
    /** What is in the field, not yet a chip. */
    typed: string
    /** Who is suggested under this field; empty when the list is not its. */
    suggestions: MailAddress[]
    /** The suggestion Enter or Tab would take. */
    active: number
    /** The address of this row's chip that is being dragged. */
    lifted: string | null
    /** A dragged chip is over this row, and will land here. */
    dropInto: boolean
    /** Show the link that brings out Cc and Bcc. */
    offerCcBcc?: boolean
    /** Put the caret here as the row appears. */
    focus?: boolean
    on: {
      type: (field: Field, text: string) => void
      keydown: (e: KeyboardEvent, field: Field) => void
      blur: (field: Field, input: HTMLInputElement) => void
      pick: (field: Field, address: MailAddress) => void
      hover: (index: number) => void
      remove: (field: Field, email: string) => void
      chipMenu: (e: MouseEvent, field: Field, email: string) => void
      chipDragStart: (e: DragEvent, field: Field, email: string) => void
      chipDragEnd: () => void
      dragOver: (e: DragEvent, field: Field) => void
      dragLeave: () => void
      drop: (e: DragEvent, field: Field) => void
      showCcBcc: () => void
    }
  } = $props()
</script>

<div
  class="line address"
  class:drop-into={dropInto}
  role="group"
  aria-label={label}
  ondragover={(e) => on.dragOver(e, field)}
  ondragleave={(e) => {
    if (!e.currentTarget.contains(e.relatedTarget as Node | null) && dropInto) {
      on.dragLeave()
    }
  }}
  ondrop={(e) => on.drop(e, field)}
>
  <span class="label">{label}</span>
  <div class="chips">
    {#each addresses as a (a.email)}
      <span
        class="chip"
        class:lifted={lifted === a.email}
        title={phone.on ? a.email : `${a.email} · drag to To, Cc or Bcc, or right-click to move`}
        role="listitem"
        draggable={!phone.on}
        ondragstart={(e) => on.chipDragStart(e, field, a.email)}
        ondragend={on.chipDragEnd}
        oncontextmenu={(e) => on.chipMenu(e, field, a.email)}
        >{a.name || a.email}<button
          aria-label={`Remove ${a.name || a.email}`}
          onclick={() => on.remove(field, a.email)}><Icon name="close" size={10} /></button
        ></span
      >
    {/each}
    <input
      use:focusOnMount={focus}
      value={typed}
      aria-label={label}
      aria-autocomplete="list"
      aria-expanded={suggestions.length > 0}
      autocomplete="off"
      spellcheck="false"
      inputmode="email"
      autocapitalize="off"
      autocorrect="off"
      enterkeyhint="next"
      oninput={(e) => {
        on.type(field, e.currentTarget.value)
      }}
      onkeydown={(e) => on.keydown(e, field)}
      onblur={(e) => on.blur(field, e.currentTarget)}
      placeholder={field === 'to' && addresses.length === 0 ? 'Name or email address' : ''}
    />
  </div>
  {#if offerCcBcc}
    <button class="textlink" onclick={on.showCcBcc}>Cc/Bcc</button>
  {/if}
  {#if suggestions.length > 0}
    <div class="suggestions" role="listbox" aria-label="Suggested people">
      {#each suggestions as s, i (s.email)}
        <button
          class="suggestion"
          class:active={i === active}
          role="option"
          aria-selected={i === active}
          onmousedown={(e) => e.preventDefault()}
          onmouseenter={() => on.hover(i)}
          onclick={() => on.pick(field, s)}
        >
          <span class="avatar" aria-hidden="true"
            >{(s.name || s.email).trim().charAt(0).toUpperCase()}</span
          >
          <span class="s-text">
            <span class="s-name">{s.name || s.email}</span>
            {#if s.name}<span class="s-email">{s.email}</span>{/if}
          </span>
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .line {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-height: 36px;
    padding: var(--sp-1) 0;
    border-bottom: 1px solid var(--border);
  }
  /* What the suggestions hang from. */
  .line.address {
    position: relative;
  }
  .label {
    flex: none;
    width: 52px;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  .chips {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    align-items: center;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px var(--sp-2);
    border-radius: var(--radius-pill);
    background: var(--bg-hover);
    font-size: var(--text-sm);
  }
  .chip[draggable='true'] {
    cursor: grab;
  }
  .chip.lifted {
    opacity: 0.45;
  }
  /* The line a dragged chip will land on. */
  .line.address.drop-into {
    background: color-mix(in srgb, var(--accent) 14%, var(--bg-hover));
  }
  .chip button {
    display: grid;
    place-items: center;
    color: var(--fg-subtle);
  }
  .chips input {
    flex: 1;
    min-width: 80px;
    border: 0;
    background: none;
    color: var(--fg);
    font-size: var(--text-base);
  }
  .chips input:focus {
    outline: none;
  }
  .chips input::placeholder {
    color: var(--fg-faint);
  }
  .textlink {
    flex: none;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  .textlink:hover {
    color: var(--fg);
  }

  /* Under the field being typed in, over whatever is below it -- the
     subject, the body -- rather than pushing it all down a row at a time
     as the list fills. */
  .suggestions {
    position: absolute;
    top: calc(100% + 2px);
    left: 60px;
    z-index: 30;
    display: flex;
    flex-direction: column;
    width: min(420px, calc(100% - 60px));
    max-height: 280px;
    overflow-y: auto;
    padding: 4px;
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--float);
    box-shadow: var(--shadow-lg);
  }
  .suggestion {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: 6px var(--sp-2);
    border-radius: var(--radius-sm);
    text-align: left;
  }
  .suggestion.active {
    background: var(--bg-hover);
  }
  .avatar {
    flex: none;
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border-radius: 50%;
    background: var(--bg-active);
    color: var(--fg);
    font-size: var(--text-xs);
    font-weight: 600;
  }
  .s-text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .s-name,
  .s-email {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .s-name {
    font-size: var(--text-sm);
    color: var(--fg);
  }
  .s-email {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }

  /* The fields: a row a finger can aim at, in letters iOS leaves alone. */
  :global([data-phone]) .line {
    min-height: 48px;
  }
  :global([data-phone]) .chips input {
    min-height: 40px;
    font-size: var(--text-md);
  }
  :global([data-phone]) .chips input {
    min-width: 64px;
  }
  :global([data-phone]) .chip {
    min-height: 32px;
    padding: 0 0 0 var(--sp-3);
  }
  :global([data-phone]) .chip button {
    width: 32px;
    height: 32px;
  }
  :global([data-phone]) .textlink {
    min-height: 44px;
    padding: 0 var(--sp-2);
  }
  :global([data-phone]) .suggestions {
    left: 0;
    width: 100%;
    max-height: 40vh;
  }
  :global([data-phone]) .suggestion {
    min-height: 48px;
  }
</style>

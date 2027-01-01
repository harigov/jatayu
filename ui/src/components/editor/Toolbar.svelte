<script lang="ts">
  import { onDestroy, tick as rendered } from 'svelte'
  import type { Editor } from '@tiptap/core'
  import Icon from '../ui/Icon.svelte'
  import Sheet from '../ui/Sheet.svelte'
  import { focusOnMount } from '../../lib/ui/focus'
  import type { IconName } from '../../lib/icons'
  import { SEP } from '../../lib/ui/menu'
  import { menu } from '../../lib/ui/menu.svelte'
  import { phone } from '../../lib/phone/phone.svelte'
  import { practice } from '../../lib/practice/practice.svelte'
  import { app } from '../../lib/state.svelte'
  import { notify } from '../../lib/ui/notify.svelte'
  import { templates } from '../../lib/meetings/templates.svelte'
  import type { PracticeSource, Template, TemplateUse } from '../../lib/types'

  let {
    editor,
    templateFor,
    oninsert,
    markdown,
    source,
    onfiles,
  }: {
    editor: Editor | null
    /**
     * Offer "Insert template" with the templates kept for this place. The
     * caller fills the chosen one in -- it knows the day and the journal --
     * and puts it at the caret.
     */
    templateFor?: TemplateUse
    oninsert?: (template: Template) => void
    /**
     * Offer "Copy as Markdown", with the page as the caller writes it. Asked
     * for at the press rather than handed over ready-made, so what lands on
     * the clipboard is the page as it is now, not as it was last render --
     * and the caller owns the title, which is not in the editor.
     */
    markdown?: () => string
    /**
     * Offer "Keep in Practice" for the selected words, saying where they are
     * from as the caller names its page. Asked for at the press.
     */
    source?: () => PracticeSource
    /** Offer "Add a photo or file", handing over what was chosen. */
    onfiles?: (files: File[]) => void
  } = $props()

  let picker = $state<HTMLInputElement | null>(null)

  function pickFiles(e: Event) {
    const input = e.currentTarget as HTMLInputElement
    const chosen = [...(input.files ?? [])]
    // Cleared so that choosing the same file again still fires.
    input.value = ''
    if (chosen.length > 0) onfiles?.(chosen)
  }

  $effect(() => {
    if (templateFor) void templates.ensure()
  })

  const offered = $derived(templateFor ? templates.for(templateFor) : [])

  const templateMenu = Symbol('templates')

  function pickTemplate(e: MouseEvent) {
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect()
    menu.showAt(
      box.left,
      box.bottom + 4,
      [
        { kind: 'heading', label: 'Insert template' },
        ...offered.map((t) => ({ label: t.name, run: () => oninsert?.(t) })),
      ],
      templateMenu,
    )
  }

  // ── A table ────────────────────────────────────────────────────────────
  //
  // Its rows and columns, while the caret is in one: there is no other way to
  // them, by key or by pointer.

  const tableMenu = Symbol('table')

  function openTable(e: MouseEvent) {
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect()
    const c = () => editor!.chain().focus()
    menu.showAt(
      box.left,
      box.bottom + 4,
      [
        { label: 'Add row below', run: () => c().addRowAfter().run() },
        { label: 'Add column after', run: () => c().addColumnAfter().run() },
        SEP,
        { label: 'Delete row', run: () => c().deleteRow().run() },
        { label: 'Delete column', run: () => c().deleteColumn().run() },
        { label: 'Delete table', danger: true, run: () => c().deleteTable().run() },
      ],
      tableMenu,
    )
  }

  // Re-read the editor's mark/node state after a transaction, so the buttons
  // reflect the caret rather than the last click.
  //
  // Coalesced to one bump per frame. Writing state straight out of the
  // handler meant a re-render of all twelve buttons -- and twelve `isActive`
  // walks -- per character typed, and it wrote to state from inside whatever
  // effect happened to be dispatching the transaction, which is exactly the
  // pattern Svelte refuses to let recurse.
  let tick = $state(0)
  $effect(() => {
    if (!editor) return
    let queued = 0
    const bump = () => {
      if (queued) return
      queued = requestAnimationFrame(() => {
        queued = 0
        tick += 1
      })
    }
    editor.on('transaction', bump)
    editor.on('selectionUpdate', bump)
    return () => {
      if (queued) cancelAnimationFrame(queued)
      editor.off('transaction', bump)
      editor.off('selectionUpdate', bump)
    }
  })

  function active(name: string, attrs?: Record<string, unknown>): boolean {
    void tick
    return editor?.isActive(name, attrs) ?? false
  }

  // ── Keep in Practice ───────────────────────────────────────────────────

  /** The selected words; empty with a bare caret. */
  function selectedWords(): string {
    void tick
    if (!editor || editor.state.selection.empty) return ''
    const { from, to } = editor.state.selection
    return editor.state.doc.textBetween(from, to, '\n\n').trim()
  }

  const selected = $derived(selectedWords() !== '')

  /** The kind of list item the caret is in, the innermost; null in none. */
  function listItem(): 'listItem' | 'taskItem' | null {
    void tick
    const at = editor?.state.selection.$from
    for (let depth = at?.depth ?? 0; depth > 0; depth--) {
      const name = at?.node(depth).type.name
      if (name === 'listItem' || name === 'taskItem') return name
    }
    return null
  }

  // A phone has no Tab key to nest an item with, so there the strip does it.
  const inList = $derived(phone.on ? listItem() : null)

  type Tool = {
    label: string
    icon: IconName
    run: () => void
    on?: () => boolean
    /** Nothing for it to do just now. */
    off?: () => boolean
    /** Its row in `editor-keys.ts`, for the tooltip. */
    keys?: string
  }

  /** Ordered groups; the gaps between them are the only separators. */
  const groups = (): Tool[][] => {
    if (!editor) return []
    const c = () => editor.chain().focus()
    const item = inList
    const nesting: Tool[] = item
      ? [
          {
            label: 'Outdent',
            icon: 'outdent',
            run: () => c().liftListItem(item).run(),
            off: () => {
              void tick
              return !editor.can().liftListItem(item)
            },
          },
          {
            label: 'Indent',
            icon: 'indent',
            run: () => c().sinkListItem(item).run(),
            off: () => {
              void tick
              return !editor.can().sinkListItem(item)
            },
          },
        ]
      : []
    // A phone has no keys for these. Computers do.
    const history: Tool[] = [
      {
        label: 'Undo',
        icon: 'undo',
        keys: 'undo',
        run: () => c().undo().run(),
        off: () => {
          void tick
          return !editor.can().undo()
        },
      },
      {
        label: 'Redo',
        icon: 'redo',
        keys: 'redo',
        run: () => c().redo().run(),
        off: () => {
          void tick
          return !editor.can().redo()
        },
      },
    ]
    return [
      ...(phone.on ? [history] : []),
      [
        {
          label: 'Bold',
          icon: 'bold',
          keys: 'bold',
          run: () => c().toggleBold().run(),
          on: () => active('bold'),
        },
        {
          label: 'Italic',
          icon: 'italic',
          keys: 'italic',
          run: () => c().toggleItalic().run(),
          on: () => active('italic'),
        },
        {
          label: 'Underline',
          icon: 'underline',
          keys: 'underline',
          run: () => c().toggleUnderline().run(),
          on: () => active('underline'),
        },
        {
          label: 'Strikethrough',
          icon: 'strike',
          keys: 'strike',
          run: () => c().toggleStrike().run(),
          on: () => active('strike'),
        },
        {
          label: 'Highlight',
          icon: 'highlight',
          keys: 'highlight',
          run: () => c().toggleHighlight().run(),
          on: () => active('highlight'),
        },
      ],
      [
        {
          label: 'Heading',
          icon: 'heading',
          keys: 'heading',
          run: () => c().toggleHeading({ level: 2 }).run(),
          on: () => active('heading', { level: 2 }),
        },
        {
          label: 'Quote',
          icon: 'quote',
          keys: 'quote',
          run: () => c().toggleBlockquote().run(),
          on: () => active('blockquote'),
        },
        {
          label: 'Code',
          icon: 'code',
          keys: 'code',
          run: () => c().toggleCode().run(),
          on: () => active('code'),
        },
      ],
      [
        {
          label: 'Bullet list',
          icon: 'bulletList',
          keys: 'bullets',
          run: () => c().toggleBulletList().run(),
          on: () => active('bulletList'),
        },
        {
          label: 'Numbered list',
          icon: 'orderedList',
          keys: 'numbers',
          run: () => c().toggleOrderedList().run(),
          on: () => active('orderedList'),
        },
        {
          label: 'Checklist',
          icon: 'taskList',
          keys: 'checklist',
          run: () => c().toggleTaskList().run(),
          on: () => active('taskList'),
        },
        ...nesting,
      ],
      [
        {
          label: 'Divider',
          icon: 'divider',
          keys: 'divider',
          run: () => c().setHorizontalRule().run(),
        },
        { label: 'Link', icon: 'link', keys: 'link', run: promptLink, on: () => active('link') },
      ],
    ]
  }

  /**
   * A press on a button takes the focus from the editor, and on a phone that
   * puts the keyboard away for as long as it takes the command to hand the
   * focus back. Keeping the press from moving it leaves the keyboard where
   * it is -- and the caret, and the selection the command is about.
   */
  function keepFocus(e: MouseEvent) {
    if (phone.on) e.preventDefault()
  }

  // ── A phone: only while writing ────────────────────────────────────────
  //
  // There the strip is a second bar under the title, over a page that is
  // mostly being read. So it is there while the caret is in the text, and
  // while something of its own has taken the caret for a moment: the list of
  // templates, the link's sheet. Beside a pointer it always stands.

  let writing = $state(false)
  /** The link's sheet is up. */
  let linkOpen = $state(false)
  const borrowed = $derived(linkOpen || menu.owner === templateMenu || menu.owner === tableMenu)

  $effect(() => {
    const page = editor
    // Read, so that the look is taken again once the caret is given back.
    const held = borrowed
    if (!page || !phone.on) return
    let timer: ReturnType<typeof setTimeout> | null = null
    const look = () => {
      if (timer) clearTimeout(timer)
      // Not at once. The press that brings the caret is still under way, and
      // a strip pushed in above the words would put it on another line.
      timer = setTimeout(() => {
        if (held || page.isDestroyed || writing === page.isFocused) return
        writing = page.isFocused
        // The strip took its height from the page: bring the caret along.
        if (writing) void rendered().then(() => page.commands.scrollIntoView())
      }, 150)
    }
    look()
    page.on('focus', look)
    page.on('blur', look)
    return () => {
      if (timer) clearTimeout(timer)
      page.off('focus', look)
      page.off('blur', look)
    }
  })

  // Which side of a strip too narrow for its tools has more to scroll to, so
  // that side fades out rather than slicing a button in half unexplained.
  let before = $state(false)
  let after = $state(false)

  function edges(node: HTMLElement, _tools: number) {
    const measure = () => {
      before = node.scrollLeft > 1
      after = node.scrollLeft + node.clientWidth < node.scrollWidth - 1
    }
    node.addEventListener('scroll', measure, { passive: true })
    const resized = new ResizeObserver(measure)
    resized.observe(node)
    measure()
    return {
      // Once the new buttons are in the page.
      update: () => void rendered().then(measure),
      destroy: () => {
        resized.disconnect()
        node.removeEventListener('scroll', measure)
      },
    }
  }

  // ── Copy as Markdown ───────────────────────────────────────────────────

  /** Whether the button is showing its tick, for a moment after a copy. */
  let copied = $state(false)
  let copiedTimer: ReturnType<typeof setTimeout> | null = null

  /**
   * Put the page on the clipboard as Markdown, and show that it went.
   *
   * The tick is the only answer a success gets -- a toast for something the
   * reader just did and can see would be noise -- but a clipboard the webview
   * refuses is a copy that silently did nothing, so that one is said aloud.
   * Not in a dialog: it is a failed convenience, and nothing is lost.
   */
  async function copyMarkdown() {
    if (!markdown) return
    try {
      await navigator.clipboard.writeText(markdown())
      copied = true
      if (copiedTimer) clearTimeout(copiedTimer)
      copiedTimer = setTimeout(() => {
        copiedTimer = null
        copied = false
      }, 1500)
    } catch {
      notify.warn('Couldn’t copy to the clipboard', {
        body: 'Select the text and copy it yourself. It copies as Markdown too.',
      })
    }
  }
  onDestroy(() => {
    if (copiedTimer) clearTimeout(copiedTimer)
  })

  // ── The link sheet ─────────────────────────────────────────────────────
  //
  // Not `window.prompt`. A native JavaScript dialog cannot be styled, blocks
  // the whole webview while it is up, and is titled by the embedder -- which
  // in a Tauri window on Linux means the user is asked for a link address by
  // something calling itself "javascript tauri host".
  let linkDraft = $state('')

  function promptLink() {
    if (!editor) return
    linkDraft = (editor.getAttributes('link').href as string) ?? ''
    linkOpen = true
  }

  // Ctrl/Cmd Shift U, with the caret in the text. The editor's own keys come
  // from its extensions; this one opens a sheet, which is this component's.
  // Heard on the way down and stopped there: Underline takes Shift U as well as
  // U, and would underline the words before the sheet opened.
  $effect(() => {
    const page = editor?.view.dom
    if (!page) return
    const key = (e: KeyboardEvent) => {
      if (!page.contains(e.target as Node)) return
      if (e.key.toLowerCase() !== 'u' || !e.shiftKey || !(e.ctrlKey || e.metaKey) || e.altKey)
        return
      e.preventDefault()
      e.stopPropagation()
      promptLink()
    }
    document.addEventListener('keydown', key, true)
    return () => document.removeEventListener('keydown', key, true)
  })

  function closeLink() {
    linkOpen = false
    editor?.commands.focus()
  }

  function applyLink(e?: Event) {
    e?.preventDefault()
    if (!editor) return
    const href = normalise(linkDraft.trim())
    linkOpen = false
    if (!href) {
      editor.chain().focus().extendMarkRange('link').unsetLink().run()
      return
    }
    editor.chain().focus().extendMarkRange('link').setLink({ href }).run()
  }

  function removeLink() {
    linkOpen = false
    editor?.chain().focus().extendMarkRange('link').unsetLink().run()
  }

  /** `example.com` is what people type and a URL is what a link needs. */
  function normalise(href: string): string {
    if (!href) return ''
    if (/^(https?|mailto):/i.test(href)) return href
    if (/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(href)) return `mailto:${href}`
    return `https://${href}`
  }
</script>

<!-- The press is only kept from taking the focus; the buttons are what act. -->
<!-- svelte-ignore a11y_interactive_supports_focus -->
<div
  class="bar"
  class:away={phone.on && !writing && !borrowed}
  class:before
  class:after={after && !selected}
  role="toolbar"
  aria-label="Formatting"
  onmousedown={keepFocus}
  use:edges={offered.length + (active('table') ? 1 : 0) + (inList ? 2 : 0)}
>
  {#each groups() as group, g (g)}
    {#if g > 0}<span class="sep" aria-hidden="true"></span>{/if}
    <div class="group">
      {#each group as tool (tool.label)}
        {@const on = tool.on?.() ?? false}
        <button
          class="tool"
          class:on
          aria-label={tool.label}
          data-shortcut={tool.keys && `write:${tool.keys}`}
          aria-pressed={tool.on ? on : undefined}
          disabled={tool.off?.() ?? false}
          onclick={tool.run}
        >
          <Icon name={tool.icon} size={17} weight={1.6} />
        </button>
      {/each}
    </div>
  {/each}
  {#if editor && onfiles}
    <span class="sep" aria-hidden="true"></span>
    <div class="group">
      <button class="tool" aria-label="Add a photo or file" onclick={() => picker?.click()}>
        <Icon name="paperclip" size={17} weight={1.6} />
      </button>
      <input hidden type="file" multiple bind:this={picker} onchange={pickFiles} />
    </div>
  {/if}
  {#if editor && active('table')}
    <span class="sep" aria-hidden="true"></span>
    <div class="group">
      <button class="tool" aria-label="Table" aria-haspopup="menu" onclick={openTable}>
        <Icon name="table" size={17} weight={1.6} />
      </button>
    </div>
  {/if}
  {#if editor && oninsert && offered.length > 0}
    <span class="sep" aria-hidden="true"></span>
    <div class="group">
      <button class="tool" aria-label="Insert template" aria-haspopup="menu" onclick={pickTemplate}>
        <Icon name="layers" size={17} weight={1.6} />
      </button>
    </div>
  {/if}
  {#if editor && markdown}
    <span class="sep" aria-hidden="true"></span>
    <div class="group">
      <button class="tool" aria-label="Copy as Markdown" onclick={() => void copyMarkdown()}>
        <Icon name={copied ? 'tick' : 'copy'} size={17} weight={1.6} />
      </button>
      <!-- Always in the page, so the reader's screen reader has a region to
           hear change; text added to a region that is created with it is
           often not announced. -->
      <span class="sr-only" role="status" aria-live="polite">{copied ? 'Copied' : ''}</span>
    </div>
  {/if}
  {#if editor && source && app.canShow('practice')}
    <span class="sep" aria-hidden="true"></span>
    <div class="group keep" class:ready={selected}>
      <button
        class="tool"
        aria-label="Keep in Practice"
        disabled={!selected}
        onclick={() => void practice.keep(selectedWords(), source())}
      >
        <Icon name="flashcards" size={17} weight={1.6} />
      </button>
    </div>
  {/if}
</div>

{#snippet linkButtons()}
  {#if editor?.isActive('link')}
    <button class="btn btn-ghost-danger" type="button" onclick={removeLink}>Remove</button>
  {/if}
  <span class="spacer"></span>
  <button class="btn" type="button" onclick={closeLink}>Cancel</button>
  <button class="btn btn-primary" type="submit" form="link-form">Apply</button>
{/snippet}

{#if linkOpen}
  <Sheet
    title={editor?.isActive('link') ? 'Edit the link' : 'Add a link'}
    onclose={closeLink}
    onsubmit={() => applyLink()}
    footer={linkButtons}
  >
    <form id="link-form" onsubmit={applyLink}>
      <label class="field-label" for="link-href">Link address</label>
      <input
        id="link-href"
        class="field"
        type="text"
        placeholder="example.com"
        bind:value={linkDraft}
        use:focusOnMount
        spellcheck="false"
        autocapitalize="off"
        autocomplete="off"
      />
    </form>
  </Sheet>
{/if}

<style>
  /* From the left, on the page's own edge. */
  .bar {
    display: flex;
    align-items: center;
    height: 44px;
    padding: 0 var(--sp-3);
    flex: none;
    /* The row is denser than the page; let it scroll rather than wrap or
       clip when the window is narrow. */
    overflow-x: auto;
    scrollbar-width: none;
  }
  .bar::-webkit-scrollbar {
    display: none;
  }
  /* Hidden, not taken down: the link's sheet is this component's. */
  .bar.away {
    display: none;
  }
  .bar.before {
    mask-image: linear-gradient(to right, transparent, #000 24px);
  }
  .bar.after {
    mask-image: linear-gradient(to left, transparent, #000 24px);
  }
  .bar.before.after {
    mask-image: linear-gradient(
      to right,
      transparent,
      #000 24px,
      #000 calc(100% - 24px),
      transparent
    );
  }

  .group {
    display: flex;
    align-items: center;
    gap: 2px;
  }

  .tool {
    display: grid;
    place-items: center;
    width: var(--ctl-sm);
    height: var(--ctl-sm);
    border-radius: 50%;
    color: var(--fg-muted);
    transition:
      background var(--fast) var(--ease),
      color var(--fast) var(--ease);
  }
  .tool:hover {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .tool:active {
    background: var(--bg-active);
  }
  .tool:disabled {
    background: none;
    opacity: 0.4;
  }

  /* What the caret is in, as anything chosen is drawn. */
  .tool.on {
    background: var(--bg-active);
    color: var(--fg);
  }

  .sep {
    width: 1px;
    height: 18px;
    margin: 0 var(--sp-2);
    background: var(--border);
    flex: none;
  }

  /* ── On a phone ──────────────────────────────────────────────────────── */

  /* A strip that scrolls sideways. */
  :global([data-phone]) .bar {
    /* The boundary of what is absolutely placed in it -- the live region at
       its end -- so that a strip wider than the screen does not carry that
       span off past the edge and widen the whole page. */
    position: relative;
    height: 48px;
    padding: 0 var(--sp-2);
    overscroll-behavior-x: contain;
  }
  :global([data-phone]) .group {
    flex: none;
  }
  :global([data-phone]) .tool {
    width: 40px;
    height: 40px;
  }
  :global([data-phone]) .sep {
    margin: 0 var(--sp-1);
  }
  /* The end of the strip is off the screen. While there is something to keep,
     the button that keeps it stays in reach. */
  :global([data-phone]) .keep.ready {
    position: sticky;
    right: 0;
    background: var(--stage);
  }
</style>

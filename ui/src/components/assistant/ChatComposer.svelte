<script lang="ts">
  // The box to say the next thing in, at the foot of `ChatThread`: the words,
  // the pictures and files that go with them, the line naming what else is
  // sent, and the bar that takes its place while somebody talks out loud.

  import { onDestroy, tick, untrack } from 'svelte'
  import { agent } from '../../lib/assistant/agent.svelte'
  import { api, fileUrl, fileVersion } from '../../lib/api'
  import { panels } from '../../lib/ui/panels.svelte'
  import { APPS } from '../../lib/apps'
  import { growingBoxHeight } from '../../lib/ui/boxsize'
  import { clipboardPicture, mayBePicture } from '../../lib/editor/clipboard-picture'
  import { listening } from '../../lib/player/listen.svelte'
  import { player } from '../../lib/player/player.svelte'
  import { whyNotAdded } from '../../lib/files/file-lookup'
  import { addFiles } from '../../lib/files/files'
  import { files as filesStore } from '../../lib/files/files.svelte'
  import { headline, toWire } from '../../lib/shell/onscreen'
  import { phone } from '../../lib/phone/phone.svelte'
  import { onScreenNow } from '../../lib/shell/screen.svelte'
  import { app } from '../../lib/state.svelte'
  import type { Attachment, FileEntry } from '../../lib/types'
  import { voice } from '../../lib/voice/voice.svelte'
  import FileCard from '../files/FileCard.svelte'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import VoiceBar from './VoiceBar.svelte'

  let {
    variant,
    onheld,
  }: {
    /** `page` is the Assistant app; `rail` is the column beside any other. */
    variant: 'page' | 'rail'
    /** A file going with the message being sent, so the thread can draw it at
     *  once. */
    onheld: (entry: FileEntry) => void
  } = $props()

  // ── What goes along with a message ─────────────────────────────────
  //
  // References to whatever is on screen -- the open thread, the selected
  // task -- which the service looks up and describes for the model; see
  // `lib/shell/onscreen.ts`. The rail says which in a strip above the box, because
  // a message that quietly carries "and this email" should not be a
  // surprise, and lets it be left out of one message with a click.
  //
  // On the page there is nothing to say: the conversation is the whole
  // window, so the only thing on screen is the Assistant app itself.

  const screen = $derived(onScreenNow())
  const seenNow = $derived(headline(screen.showing))
  /** Whether the next message carries the screen. On by default, and back
   *  on after every send and whenever what is on screen changes -- leaving
   *  out one email is not leaving out the next one. */
  let withScreen = $state(true)
  /** Which record the strip names, as a string: `seenNow` is a fresh object
   *  whenever anything in the open app's store moves -- a sync, an autosave
   *  -- and an effect on it would turn the switch back on under somebody who
   *  had just turned it off. A string only changes when the record does. */
  const seenKey = $derived(seenNow ? `${seenNow.kind}:${seenNow.id}` : screen.app)
  $effect(() => {
    void seenKey
    withScreen = true
  })
  // Activity stands where Settings does, and is reported as it is.
  const appName = $derived(
    panels.settings === 'activity'
      ? 'Activity'
      : screen.app === 'settings'
        ? 'Settings'
        : APPS[screen.app].label,
  )
  /** What is playing goes with the screen (`player.playingAt`), so the strip
   *  names it too: asked from the player, "this" is the episode. */
  const playingTitle = $derived.by(() => {
    const playing = screen.showing.playing
    if (!playing) return null
    // Already named: the page open is the thing playing.
    if (seenNow && seenNow.id === playing.what.id) return null
    return player.current?.title ?? (listening.title || null)
  })

  let draft = $state('')
  let box = $state<HTMLTextAreaElement | null>(null)

  // ── The composer ────────────────────────────────────────────────────

  // The panel is opened in order to type in it, so the caret starts here
  // rather than making the first thing anyone does be a click -- and moves
  // back here whenever something asks for it (`agent.focusComposer`).
  //
  // Depends on the textarea and the tick and nothing else. It used to read
  // `agent.ready`, which reads the settings -- so every save in the
  // Assistant settings re-ran it and pulled focus out of the dialog into the
  // composer behind it, and the next thing typed went to the wrong box.
  //
  // On a phone only when something asks -- a New conversation -- and never
  // because the box appeared, with the panel or back after a voice
  // conversation: the caret raises the keyboard, which covers the thread
  // that was opened to be read, or the reply just spoken.
  let askedFor = untrack(() => agent.focusTick)
  $effect(() => {
    const tick = agent.focusTick
    const target = box
    if (untrack(() => phone.on) && tick === askedFor) return
    askedFor = tick
    target?.focus()
  })

  /** What the box was last sized for. `height` is what it was pinned to. */
  let sized: {
    box: HTMLTextAreaElement | null
    draft: string
    width: number
    rows: number
    height: number
  } = {
    box: null,
    draft: '',
    width: 0,
    rows: 0,
    height: 0,
  }
  /** The resting height, from `rows`, before a keystroke can collapse it. */
  let floor = 0

  /**
   * Grow with what is typed, up to a limit, rather than scroll a slit.
   *
   * The resting height is the floor: the box only gets taller from there.
   * Text added at the end can only add lines, so a measurement is trusted to
   * shrink the box only when something was taken out or the box itself is new
   * or another width. Letting it go to `auto` on every key, inside this flex
   * row, reported the collapsed height, and pinning that made the sidebar's
   * box shorter with every character.
   */
  function fit() {
    if (!box) return
    // Set here, not by the markup: the box has to be its new width before it
    // is measured, and the markup is not there yet when this runs.
    box.parentElement?.toggleAttribute('data-stacked', phone.on && draft !== '')
    const max = variant === 'page' ? 240 : 160
    const width = box.clientWidth
    const rows = box.rows
    const was = sized
    if (floor === 0 || box !== was.box || rows !== was.rows) {
      const styled = box.style.height
      box.style.height = ''
      if (box.offsetHeight > 0) floor = box.offsetHeight
      box.style.height = styled
    }
    const appended = draft.startsWith(was.draft)
    const sameBox = box === was.box && width === was.width && rows === was.rows
    // A wider or narrower box wraps differently, so its last height is not a
    // floor. Only text added in the same box is: that can only add lines.
    const grew = appended && sameBox
    // Measure against the floor, not `auto`: in this flex row `auto` collapses
    // and `scrollHeight` then reports the collapse.
    if (!grew) box.style.height = `${Math.max(floor, 1)}px`
    const next = growingBoxHeight(box.scrollHeight, floor, max, was.height, grew)
    sized = { box, draft, width, rows, height: next }
    box.style.overflowY = next >= max ? 'auto' : 'hidden'
    const height = `${next}px`
    if (box.style.height !== height) box.style.height = height
  }
  $effect(() => {
    void draft
    fit()
  })

  // The bird listens while something is typed and not yet sent. Cleared on
  // the way out, so a rail closed mid-sentence does not leave it listening.
  $effect(() => {
    agent.composing = draft.trim() !== ''
  })
  onDestroy(() => {
    agent.composing = false
  })

  // ── Pictures, and any other file ────────────────────────────────────
  //
  // Chosen with the paperclip, pasted, or dropped on the composer. Each is
  // stored and made ready for the model the moment it arrives -- shrunk,
  // turned upright, stripped of where it was taken; see `pictures.rs` -- so a
  // file that cannot be sent says so while somebody is still choosing, rather
  // than after they have typed a question and waited for an answer. Until
  // then its chip shows the file as it is on disk, and Send waits for it.
  //
  // In a vault with a files catalog (`keepsFiles`) the composer takes any file
  // at all. Each goes into Files through `addFiles`, the way every app adds
  // one, and is sent by its id; a picture is also made ready for the model
  // as above, because that small copy is what the model is shown. In a vault
  // without one it is pictures only, stored as blobs, exactly as it was.

  /** The most pictures one message carries; the service holds to the same. */
  const MAX_PICTURES = 4

  const keepsFiles = $derived(app.supportsFiles)
  // Whether this window is on the vault's own machine decides how the
  // paperclip adds files (see `choose`), so it is known before it is pressed:
  // the page's file input has to be opened by the press itself, and cannot
  // wait for an answer first.
  $effect(() => {
    if (keepsFiles && filesStore.status === null) void untrack(() => filesStore.refreshStatus())
  })

  interface Picking {
    /** For the `{#each}`: a picture is not stored until it is ready. */
    key: number
    name: string
    /** A picture as chosen, drawn at once while it is being stored. Empty
     *  for a file that is not one. */
    preview: string
    /** What `sendMessage` is given as a picture, once it is ready. */
    ready: Attachment | null
    /** The file in Files, once it has arrived there. Only with `keepsFiles`. */
    entry: FileEntry | null
    /** Still being stored or made ready; Send waits for it. */
    busy: boolean
  }

  let picking = $state<Picking[]>([])
  let pictureError = $state<string | null>(null)
  let nextPicture = 0
  let chooser = $state<HTMLInputElement | null>(null)
  /** Whether something with files in it is being dragged over the composer. */
  let dragging = $state(false)
  const preparing = $derived(picking.some((p) => p.busy))
  const canSend = $derived(!preparing && (draft.trim() !== '' || picking.length > 0))

  /** Store and prepare `files`, skipping what is not a picture. */
  function addPictures(files: File[]) {
    const images = files.filter((f) => f.type.startsWith('image/'))
    pictureError = null
    if (images.length < files.length) {
      pictureError = 'Only pictures can be added here.'
    }
    const room = MAX_PICTURES - picking.length
    if (images.length > room) {
      pictureError = `At most ${MAX_PICTURES} pictures go with one message.`
    }
    for (const file of images.slice(0, Math.max(0, room))) {
      const key = ++nextPicture
      picking.push({
        key,
        name: file.name,
        preview: URL.createObjectURL(file),
        ready: null,
        entry: null,
        busy: true,
      })
      void (async () => {
        try {
          const blob = await api.putBlob(new Uint8Array(await file.arrayBuffer()))
          const ready = await api.preparePicture(blob, file.name)
          const at = picking.findIndex((p) => p.key === key)
          // Removed while it was being stored: the blob is left for the
          // garbage collector, as an unsaved editor's picture is.
          if (at >= 0) {
            picking[at]!.ready = ready
            picking[at]!.busy = false
          }
        } catch (e) {
          removePicture(key)
          pictureError = e instanceof Error ? e.message : String(e)
        }
      })()
    }
    box?.focus()
  }

  /** Files are added one at a time, in the order chosen, so that it is the
   *  first pictures that get the small copy a model is shown, and there are
   *  never more than `MAX_PICTURES` of them however fast somebody drops. */
  let queue: Promise<void> = Promise.resolve()
  function enqueue(job: () => Promise<void>) {
    queue = queue.then(job).catch(() => {})
  }

  /** Add `list` to the next message, whatever it is, through Files. */
  function addAnyFiles(list: File[]) {
    pictureError = null
    for (const file of list) {
      const key = ++nextPicture
      const picture = file.type.startsWith('image/')
      picking.push({
        key,
        name: file.name,
        preview: picture ? URL.createObjectURL(file) : '',
        ready: null,
        entry: null,
        busy: true,
      })
      enqueue(async () => {
        try {
          const [entry] = await addFiles([file], { origin: 'assistant' })
          if (!entry) throw new Error(whyNotAdded(file))
          await attach(key, entry, file)
        } catch (e) {
          removePicture(key)
          pictureError = e instanceof Error ? e.message : String(e)
        }
      })
    }
    box?.focus()
  }

  /** The system's own picker, which imports by path: on the vault's own
   *  machine nothing has to go through this window at all. Anywhere else the
   *  page's input is the way in. */
  async function choose() {
    if (!(keepsFiles && filesStore.canPickNatively)) return void chooser?.click()
    pictureError = null
    try {
      for (const entry of await filesStore.pickAndImport({ origin: 'assistant' })) {
        const key = ++nextPicture
        picking.push({ key, name: entry.name, preview: '', ready: null, entry, busy: true })
        enqueue(() => attach(key, entry, null))
      }
    } catch (e) {
      pictureError = e instanceof Error ? e.message : String(e)
    }
    box?.focus()
  }

  /**
   * A file that has arrived in Files, taken as what the next message carries.
   * A picture also gets the small copy a model is shown, from the file's own
   * bytes -- `source` if they are at hand, else read back from the catalog.
   * One that cannot be made ready (a format it cannot read, a fifth picture)
   * still goes, as the file it is.
   */
  async function attach(key: number, entry: FileEntry, source: File | null) {
    const item = () => picking.find((p) => p.key === key)
    const held = item()
    if (!held) return
    held.entry = entry
    if (entry.kind === 'image' && picking.filter((p) => p.ready).length < MAX_PICTURES) {
      try {
        let bytes: ArrayBuffer
        if (source) {
          bytes = await source.arrayBuffer()
        } else {
          const response = await fetch(fileUrl(entry.id, fileVersion(entry)))
          if (!response.ok) throw new Error(String(response.status))
          bytes = await response.arrayBuffer()
        }
        const blob = await api.putBlob(new Uint8Array(bytes))
        const ready = await api.preparePicture(blob, entry.name)
        const now = item()
        if (now) now.ready = ready
      } catch {
        /* Not something a model can be shown: it goes as a file only. */
      }
    }
    const done = item()
    if (done) done.busy = false
  }

  function removePicture(key: number) {
    const at = picking.findIndex((p) => p.key === key)
    if (at < 0) return
    if (picking[at]!.preview) URL.revokeObjectURL(picking[at]!.preview)
    picking.splice(at, 1)
  }

  function clearPictures() {
    for (const p of picking) if (p.preview) URL.revokeObjectURL(p.preview)
    picking = []
  }
  onDestroy(clearPictures)

  /** Take what was chosen, dropped or pasted: any file in a vault that keeps
   *  them, pictures only in one that does not. */
  function take(list: File[]) {
    if (keepsFiles) addAnyFiles(list)
    else addPictures(list)
  }

  function onChosen(e: Event) {
    const input = e.currentTarget as HTMLInputElement
    take(Array.from(input.files ?? []))
    // So choosing the same file again, after removing it, is a change.
    input.value = ''
  }

  /** A pasted picture -- a screenshot on the clipboard -- is attached, and
   *  with a files catalog so is any other file; a paste of text is left to
   *  the box.
   *
   *  WebKitGTK brings the page no file for a screenshot: the paste is empty,
   *  or only the HTML of an `<img>`. When `mayBePicture` says it might have
   *  been one, the desktop shell is asked for the picture on the clipboard
   *  (`clipboardPicture`) and what it finds is attached as if it had come as
   *  a file. The box would have pasted nothing from such a paste, there
   *  being no words in it, so stopping it loses nothing. */
  function onPaste(e: ClipboardEvent) {
    const pasted = Array.from(e.clipboardData?.files ?? [])
    const list = keepsFiles ? pasted : pasted.filter((f) => f.type.startsWith('image/'))
    if (list.length === 0) {
      if (!mayBePicture(e)) return
      e.preventDefault()
      // The shell can be five seconds answering, and the picture is for the
      // conversation that was open when it was pasted, not one opened since.
      const asked = agent.conversationId
      void clipboardPicture().then((picture) => {
        if (picture && agent.conversationId === asked) take([picture])
      })
      return
    }
    e.preventDefault()
    take(list)
  }

  function carriesFiles(e: DragEvent): boolean {
    return Array.from(e.dataTransfer?.types ?? []).includes('Files')
  }

  function onDragOver(e: DragEvent) {
    if (!carriesFiles(e)) return
    e.preventDefault()
    dragging = true
  }

  function onDrop(e: DragEvent) {
    dragging = false
    if (!carriesFiles(e)) return
    e.preventDefault()
    take(Array.from(e.dataTransfer?.files ?? []))
  }

  /** Exported: a suggestion or a choice pressed in the thread is sent from here
   *  too, so it takes what is waiting in the composer with it. */
  export async function send(text = draft) {
    const pictures = picking.flatMap((p) => (p.ready ? [p.ready] : []))
    const attached = picking.flatMap((p) => (p.entry ? [p.entry.id] : []))
    if (
      agent.busy ||
      preparing ||
      (!text.trim() && pictures.length === 0 && attached.length === 0)
    ) {
      return
    }
    // Cleared optimistically, because leaving the question in the box reads
    // as though nothing was sent. Put back if the store refuses it -- which
    // it does when there is no thread open -- so a paragraph is never
    // silently eaten, and nor are the pictures that went with it.
    const was = draft
    const held = picking
    // Known already, so the files the message carries are drawn with it and
    // not after a round trip to ask what they are.
    for (const p of held) if (p.entry) onheld(p.entry)
    draft = ''
    picking = []
    pictureError = null
    const accepted = await agent.send(
      text,
      variant === 'rail' && withScreen ? toWire(screen.app, screen.showing) : null,
      pictures,
      attached,
    )
    withScreen = true
    if (accepted) {
      for (const p of held) if (p.preview) URL.revokeObjectURL(p.preview)
    } else {
      draft = was
      picking = held
    }
    box?.focus()
  }

  function onKeydown(e: KeyboardEvent) {
    // Enter sends, Shift+Enter breaks the line. The other way round is
    // defensible and is not what anyone's fingers expect here. While a turn
    // is running Enter does nothing -- the box stays open so the next
    // question can be written while this one is answered, and Escape stops
    // the one running, the way it stops everything else.
    //
    // On a phone Enter breaks the line, as it does in every messaging app --
    // the on-screen keyboard has no Shift to do it with -- and the Send
    // button sends. A keyboard attached to the phone still sends with Ctrl
    // or Command and Enter.
    const sends = phone.on ? e.ctrlKey || e.metaKey : !e.shiftKey
    if (e.key === 'Enter' && sends && !e.isComposing) {
      e.preventDefault()
      void send()
    } else if (e.key === 'Escape' && agent.busy) {
      e.preventDefault()
      e.stopPropagation()
      void agent.stop()
    }
  }

  // ── Talking ─────────────────────────────────────────────────────────
  //
  // While a conversation out loud is running the bar takes the box's place,
  // inside the same frame, held at the height the box had so the thread above
  // does not jump when it starts or ends. Typing is not available meanwhile,
  // and what is said lands in the thread as what is typed does.

  let compose = $state<HTMLDivElement | null>(null)
  /** What the composer's frame measured as a session began. */
  let composeHeight = $state<number | null>(null)
  // Before the bar is drawn, while the box still is.
  $effect.pre(() => {
    if (voice.active) composeHeight = untrack(() => compose?.offsetHeight ?? null)
  })
  // And the caret back in the box once it has been.
  let wasTalking = false
  $effect(() => {
    const now = voice.active
    if (wasTalking && !now) void tick().then(() => box?.focus())
    wasTalking = now
  })
</script>

<!-- The whole composer is where a picture -- or, with Files, any file --
     can be dropped; the paperclip is the way in from the keyboard. -->
<div
  class="composer"
  class:dragging
  ondragover={onDragOver}
  ondragleave={() => (dragging = false)}
  ondrop={onDrop}
>
  {#if variant === 'rail'}
    <button
      class="seen"
      class:off={!withScreen}
      onclick={() => (withScreen = !withScreen)}
      aria-pressed={withScreen}
      title={withScreen
        ? `Jatayu sees this, so you can say “this”. ${phone.on ? 'Tap' : 'Click'} to leave it out.`
        : `Left out. ${phone.on ? 'Tap' : 'Click'} to include it.`}
    >
      <Icon name={withScreen ? 'eye' : 'hidden'} size={13} />
      <span class="seen-app">{appName}</span>
      {#if seenNow}
        <span class="seen-sep" aria-hidden="true">›</span>
        <span class="seen-what">{seenNow.label}</span>
      {/if}
      {#if playingTitle}
        <span class="seen-sep" aria-hidden="true">·</span>
        <span class="seen-play" aria-hidden="true"><Icon name="play" size={10} filled /></span>
        <span class="seen-what"><span class="sr-only">Playing: </span>{playingTitle}</span>
      {/if}
    </button>
    {#if phone.on && agent.turns.length === 0}
      <p class="hint">Jatayu sees what’s on screen. Tap to leave it out.</p>
    {/if}
  {/if}
  {#if picking.length || pictureError}
    <div class="picking">
      {#each picking as p (p.key)}
        {#if p.entry}
          <!-- In Files already; the card is how it will be seen there. -->
          <div class="held" class:waiting={p.busy}>
            <FileCard file={p.entry} compact onremove={() => removePicture(p.key)} />
          </div>
        {:else}
          <div class="chip" class:waiting={p.busy} title={p.name}>
            {#if p.preview}
              <img src={p.preview} alt={p.name} />
            {:else}
              <span class="chip-name">{p.name}</span>
            {/if}
            <button
              class="unpick"
              onclick={() => removePicture(p.key)}
              aria-label="Remove {p.name}"
            >
              <Icon name="close" size={10} weight={2} />
            </button>
          </div>
        {/if}
      {/each}
      {#if pictureError}<p class="picture-error">{pictureError}</p>{/if}
    </div>
  {/if}
  <div
    class="compose"
    bind:this={compose}
    style:min-height={voice.active && composeHeight ? `${composeHeight}px` : null}
  >
    <input
      bind:this={chooser}
      class="chooser"
      type="file"
      accept={keepsFiles ? undefined : 'image/*'}
      multiple
      onchange={onChosen}
      tabindex="-1"
      aria-hidden="true"
    />
    {#if voice.active}
      <VoiceBar />
    {:else}
      <IconButton
        icon="paperclip"
        label={keepsFiles
          ? 'Add a file, or paste or drop one'
          : 'Add a picture, or paste or drop one'}
        onclick={() => void choose()}
        disabled={!keepsFiles && picking.length >= MAX_PICTURES}
      />
      <textarea
        bind:this={box}
        bind:value={draft}
        onkeydown={onKeydown}
        onpaste={onPaste}
        placeholder="Ask Jatayu…"
        rows={1}
        aria-label="Message Jatayu"
      ></textarea>
      {#if voice.available}
        <IconButton
          icon="mic"
          label="Talk to Jatayu"
          onclick={() => void voice.start()}
          disabled={agent.busy}
        />
      {/if}
      {#if agent.busy}
        <!-- Stop where Send was, so the thing to press is where the hand
             already is. The box stays writable: the next question can be
             typed while this one is answered. -->
        <button
          class="send stop"
          onclick={() => void agent.stop()}
          aria-label="Stop"
          data-shortcut="assistant:stop"
        >
          <Icon name="stop" size={14} weight={2} />
        </button>
      {:else}
        <button
          class="send"
          onclick={() => void send()}
          disabled={!canSend}
          aria-label="Send"
          title={preparing
            ? keepsFiles
              ? 'Adding the files…'
              : 'Getting the picture ready…'
            : undefined}
        >
          <Icon name="arrow-up" size={16} />
        </button>
      {/if}
    {/if}
  </div>
</div>

<style>
  /* ── The composer ─────────────────────────────────────────────────── */

  .composer {
    padding: var(--sp-2);
    border-top: 1px solid var(--border);
  }
  /* Above a phone's floating bar, down to the keyboard while it is up. */
  .composer.dragging .compose {
    outline: 2px dashed var(--accent);
    outline-offset: 2px;
    border-radius: var(--radius-lg);
  }

  /* Pictures waiting to go with the next message, over the box. */
  .picking {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
    margin: 0 0 var(--sp-2);
  }
  .chip {
    position: relative;
    width: 52px;
    height: 52px;
    border-radius: var(--radius);
    border: 1px solid var(--border);
    background: var(--bg-hover);
  }
  .chip img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
    border-radius: inherit;
  }
  /* A file already in Files, as the card it is drawn as there. */
  .held {
    min-width: 0;
    max-width: 220px;
  }
  /* A file that is not a picture, named while it is being added. */
  .chip .chip-name {
    display: grid;
    place-items: center;
    width: 100%;
    height: 100%;
    padding: 4px;
    overflow: hidden;
    font-size: var(--text-2xs);
    line-height: 1.2;
    text-align: center;
    overflow-wrap: anywhere;
    color: var(--fg-muted);
  }
  /* Still being stored and made ready: dimmed, and Send waits for it. */
  .chip.waiting img,
  .chip.waiting .chip-name,
  .held.waiting {
    opacity: 0.45;
  }
  .unpick {
    position: absolute;
    top: -6px;
    right: -6px;
    display: grid;
    place-items: center;
    width: 18px;
    height: 18px;
    padding: 0;
    border: 1px solid var(--border-strong);
    border-radius: 50%;
    background: var(--bg-raised);
    color: var(--fg-muted);
    cursor: pointer;
  }
  .unpick:hover {
    color: var(--fg);
  }
  .picture-error {
    flex-basis: 100%;
    margin: 0;
    color: var(--danger);
    font-size: var(--text-xs);
  }
  .chooser {
    display: none;
  }

  /* What goes along with the message: one quiet line over the box, the
     size of a caption, struck through when it is being left out. */
  .seen {
    display: flex;
    align-items: center;
    gap: 5px;
    max-width: 100%;
    margin: 0 0 var(--sp-2);
    padding: 2px var(--sp-2);
    border-radius: var(--radius-pill);
    background: var(--bg-hover);
    color: var(--fg-muted);
    font-size: var(--text-xs);
    line-height: 1.6;
  }
  .seen:hover {
    color: var(--fg);
  }
  .seen.off {
    background: none;
    color: var(--fg-subtle);
  }
  .seen.off .seen-app,
  .seen.off .seen-what {
    text-decoration: line-through;
  }
  .seen-app {
    flex: none;
    font-weight: 500;
  }
  .seen-sep {
    flex: none;
    color: var(--fg-faint);
  }
  .seen-play {
    flex: none;
    display: inline-flex;
    color: var(--fg-muted);
  }
  .seen-what {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* On the page it floats at the foot of the reading column instead of
     spanning the window under a rule: the box is the one control on the
     page, and it sits where the conversation is. */
  :global(.thread:where(.page)) .composer {
    width: 100%;
    max-width: calc(var(--page-narrow) + var(--sp-6) * 2);
    margin: 0 auto;
    padding: 0 var(--sp-6) var(--sp-5);
    border-top: 0;
  }
  /* One sunken field with the paperclip, the microphone and Send in it, in
     the panel as on the page. The border arrives with focus, in a neutral: the
     box has focus as soon as the page opens, and an accent ring at rest is
     loud. */
  .compose {
    display: flex;
    gap: var(--sp-1);
    align-items: flex-end;
    padding: var(--sp-1) var(--sp-1) var(--sp-1) var(--sp-2);
    border: 1px solid transparent;
    border-radius: var(--radius-lg);
    background: var(--bg-sunken);
  }
  .compose:focus-within {
    border-color: var(--border-strong);
  }
  :global(.thread:where(.page)) .compose {
    gap: var(--sp-2);
    padding: var(--sp-2) var(--sp-2) var(--sp-2) var(--sp-3);
  }
  textarea {
    flex: 1;
    /* It is measured the moment its width changes, so nothing eases here. */
    transition: none;
    resize: none;
    min-height: calc(1lh + 12px);
    overflow-y: hidden;
    user-select: text;
    padding: 6px 0;
    border: 0;
    background: none;
    color: var(--fg);
    font: inherit;
    font-size: var(--text-base);
    line-height: var(--leading-snug);
  }
  textarea:focus {
    outline: none;
  }
  .send {
    display: grid;
    flex: none;
    place-items: center;
    width: 32px;
    height: 32px;
    border: 0;
    border-radius: 50%;
    background: var(--accent);
    color: var(--fg-on-accent);
    cursor: pointer;
  }
  .send:disabled {
    background: var(--bg-hover);
    color: var(--fg-faint);
    cursor: default;
  }
  .send.stop {
    background: var(--fg);
    color: var(--stage);
  }

  /* ── A phone ────────────────────────────────────────────────────────
     A composer whose buttons are a thumb's size and whose box is read at
     16 px (smaller and iOS zooms the page into it). */

  /* Above the floating bar of apps, down to the keyboard while it is up. */
  :global([data-phone]) .composer {
    padding: var(--sp-2) var(--sp-2) calc(var(--sp-2) + var(--bar-clear));
  }
  :global([data-phone] .thread:where(.page)) .composer {
    padding: 0 var(--sp-3) calc(var(--sp-3) + var(--bar-clear));
  }
  :global([data-phone]) .compose,
  :global([data-phone] .thread:where(.page)) .compose {
    gap: var(--sp-2);
    padding: var(--sp-1) var(--sp-1) var(--sp-1) var(--sp-2);
    border-radius: var(--radius-xl);
  }
  :global([data-phone]) textarea {
    padding: 11px 0;
  }
  /* Once something is typed the words take the box's whole width, on a line
     of their own, and the buttons stand under them: beside three thumb-sized
     buttons a sentence is a column of two words. */
  :global([data-phone]) .compose:global([data-stacked]) {
    flex-wrap: wrap;
    row-gap: 0;
  }
  :global([data-phone]) .compose:global([data-stacked]) textarea {
    order: -1;
    flex-basis: 100%;
    padding-inline: var(--sp-2);
  }
  :global([data-phone]) .compose:global([data-stacked]) textarea + :global(*) {
    margin-left: auto;
  }
  :global([data-phone]) .compose :global(.icon-button),
  :global([data-phone]) .send {
    width: 44px;
    height: 44px;
  }
  /* No scrollbar: a finger scrolls it, and Android's webview drew one the
     whole height of an empty field it rounded a fraction of a line over. */
  :global([data-phone]) textarea {
    min-height: 44px;
    font-size: max(var(--text-md), var(--text-base));
    scrollbar-width: none;
  }
  :global([data-phone]) .seen {
    min-height: 32px;
    padding: 0 var(--sp-3);
    font-size: var(--text-sm);
  }
  :global([data-phone]) .unpick {
    top: -10px;
    right: -10px;
    width: 28px;
    height: 28px;
  }
</style>

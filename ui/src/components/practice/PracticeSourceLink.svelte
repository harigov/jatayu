<script lang="ts">
  // Where a card is from, and the way back to it: "from <label>", which opens
  // the document at its place, the page, the note, the story, the
  // conversation, the address or the other item it was kept from. Plain words
  // when there is nothing to open.
  //
  // The card outlives what it was kept from, so each is asked for before the
  // window is taken anywhere: something deleted since is said so here, rather
  // than leaving the person on another app's empty page.

  import { mount, onDestroy, unmount } from 'svelte'
  import { agent } from '../../lib/assistant/agent.svelte'
  import { api } from '../../lib/api'
  import type { Section } from '../../lib/apps'
  import { fileLink, fileLinkTarget } from '../../lib/files/documents'
  import { feed } from '../../lib/feed/feed.svelte'
  import { notes } from '../../lib/notes/notes.svelte'
  import { notify } from '../../lib/ui/notify.svelte'
  import { openExternal } from '../../lib/shell/open-external'
  import { openFileLink } from '../../lib/files/open-file-link'
  import { isWebUrl } from '../../lib/assistant/page-ask'
  import { details, phone } from '../../lib/phone/phone.svelte'
  import { practice } from '../../lib/practice/practice.svelte'
  import { app, handle, isLocked } from '../../lib/state.svelte'
  import {
    VaultError,
    type FileEntry,
    type PracticeLink,
    type PracticeSource,
  } from '../../lib/types'
  import FileViewer from '../files/FileViewer.svelte'
  import { handedOver } from '../../lib/shell/handed-over'

  let {
    source,
    plain = false,
  }: {
    source: PracticeSource
    /** Only say where it is from: following it would lose something. */
    plain?: boolean
  } = $props()

  const label = $derived(source.label.trim() || 'where it was kept')

  /** The app a link opens in. The rest open over this one, or in the journal,
   *  which is always there. */
  const APP_OF: Partial<Record<PracticeLink['type'], Section>> = {
    note: 'notes',
    story: 'feed',
    conversation: 'assistant',
  }
  const link = $derived.by(() => {
    if (plain || !source.link) return null
    const section = APP_OF[source.link.type]
    return !section || app.canShow(section) ? source.link : null
  })

  /** A second press while the first is still looking does nothing. */
  let opening = false

  // The viewer is put at the end of the page and not inside this component:
  // this is drawn in sheets too, and a sheet is moved by a transform, inside
  // which a layer "over the window" is only over the sheet.
  let viewer: Record<string, unknown> | null = null

  function closeViewer() {
    if (viewer) void unmount(viewer)
    viewer = null
  }

  function view(file: FileEntry) {
    closeViewer()
    viewer = mount(FileViewer, {
      target: document.body,
      props: { files: [file], index: 0, onclose: closeViewer },
    })
  }

  // Also what the lock does to it: the page it was opened from goes.
  onDestroy(closeViewer)

  /** Whether `read` finds what it asks for. A failure other than its not
   *  being there is reported as any other is. */
  async function stillThere(read: () => Promise<unknown>, gone: string): Promise<boolean> {
    try {
      await read()
      return true
    } catch (e) {
      if (e instanceof VaultError && e.code === 'not_found') notify.warn(gone)
      else await handle(e)
      return false
    }
  }

  async function openFile(link: Extract<PracticeLink, { type: 'file' }>) {
    const href = fileLink(link.id, {
      page: link.page ?? undefined,
      block: link.block ?? undefined,
      seconds: link.seconds == null ? undefined : Math.floor(link.seconds),
    })
    // Through the link's own spelling, so that a card's place is read by the
    // same rules as a citation's.
    const target = fileLinkTarget(href)
    if (target) await openFileLink(target.file, target.place, target.atMs, view)
  }

  async function follow(link: PracticeLink) {
    switch (link.type) {
      case 'file':
        return openFile(link)
      case 'entry':
        if ((await app.revealEntry(link.id)) === 'gone') {
          notify.warn('That entry is no longer in your journal.')
        }
        return
      case 'note':
        if (!(await stillThere(() => api.note(link.id), 'That note was deleted.'))) return
        if (handedOver('notes', `note:${link.id}`)) return
        if (!(await app.goTo('notes'))) return
        await notes.openNote(link.id)
        if (phone.on) details.open('notes')
        return
      case 'story':
        if (!(await stillThere(() => api.story(link.id), 'That story is no longer in the Feed.'))) {
          return
        }
        if (handedOver('feed', `story:${link.id}`)) return
        if (await app.goTo('feed')) await feed.reveal(link.id)
        return
      case 'conversation':
        return openConversation(link.id)
      case 'web':
        if (!isWebUrl(link.url) || !(await openExternal(link.url))) {
          notify.warn('Couldn’t open that page.', { body: link.url })
        }
        return
      case 'item':
        if (!(await stillThere(() => api.practiceItem(link.id), 'That was deleted.'))) return
        // A sheet left open would stand over the page being gone to.
        practice.closeSheet()
        await practice.reveal(link.id)
    }
  }

  async function openConversation(id: string) {
    try {
      // A conversation that has been deleted has no messages rather than
      // being an error.
      if ((await api.conversationMessages(id)).length === 0) {
        notify.warn('That chat was deleted.')
        return
      }
    } catch (e) {
      if (isLocked(e)) return void (await handle(e))
      notify.warn('Couldn’t open that chat.')
      return
    }
    if (handedOver('assistant', `chat:${id}`)) return
    await agent.load()
    if (!(await app.goTo('assistant'))) return
    // The thread on screen is not swapped under a reply still being written.
    if (agent.busy && agent.conversationId !== id) {
      notify.warn('The assistant is still replying. Open that conversation when it has finished.')
      return
    }
    await agent.openThread(id)
    if (phone.on) details.open('assistant')
  }

  async function open(link: PracticeLink) {
    if (opening) return
    opening = true
    try {
      await follow(link)
    } finally {
      opening = false
    }
  }
</script>

{#if link}
  <button class="source card-link" onclick={() => void open(link)}>from {label}</button>
{:else if source.label.trim()}
  <span class="source">from {label}</span>
{/if}

<style>
  .source {
    display: inline-block;
    max-width: 100%;
    overflow-wrap: anywhere;
    text-align: left;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  /* Something that opens is in the accent, as every such link is. */
  button.source {
    font-weight: 500;
    color: var(--accent);
  }

  :global([data-phone]) button.source {
    min-height: 40px;
  }
</style>

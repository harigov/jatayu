<script lang="ts">
  // Settings → Files, in three tabs: the folder (where it is, whether it can be
  // reached, this computer's copy and what is kept encrypted), reading (what
  // the assistant and the index may read, and the Library) and storage (the
  // trash, how much is kept and the index).
  //
  // The folder is the person's -- ordinary files, in an ordinary place, that
  // other software can use -- so this says where it is in full, says plainly
  // when it is not there, and offers no way to move files around inside it:
  // moving the whole folder is a file manager's job, and pointing Settings at
  // the new place is all it takes (paths in the catalog are relative).
  //
  // Everything here saves as it is changed. The two things that
  // take a while -- looking at the folder again and bringing old pictures in --
  // are buttons that say what they are doing and cannot be pressed twice.
  //
  // Choosing a folder with the system picker is for a window on the computer
  // that holds the vault (`files.local`): anywhere else the picker would offer
  // the wrong machine's folders. A browser or a paired desktop sets the
  // suggested place up and leaves the rest to the vault's own computer.
  //
  // Recordings and pictures: the same index also reads films and recordings
  // (a transcript) and pictures (a description), each with its own switch, and
  // says what it has done, what is waiting and why anything cannot be read.
  //
  // Documents: whether the assistant can search inside the PDFs, EPUBs,
  // Markdown, text and web pages in the folder, and which folders that covers.
  // Only the files folder is ever read for it, so the two lists are paths
  // inside it, relative to it, picked from its own subfolders or typed. The
  // index's state is shown, and refreshed every few seconds while -- and only
  // while -- a pass is running and this panel is on screen (it is not drawn
  // when another page of Settings is). See `docs/plans/reading.md`.

  import Fold from '../Fold.svelte'
  import { onDestroy } from 'svelte'
  import { api, isWeb, mobileShell } from '../../../lib/api'
  import { lookupFiles } from '../../../lib/files/file-lookup'
  import { files } from '../../../lib/files/files.svelte'
  import { crumbsOf } from '../../../lib/files/files-ui.svelte'
  import { formatSize } from '../../../lib/files/files'
  import {
    LEAVES_FOLDER,
    readerName,
    sealingLine,
    stillPlain,
    trashedPlain,
    whereHere,
  } from '../../../lib/files/offers'
  import { plural, relativeTime } from '../../../lib/format'
  import { formatSpan } from '../../../lib/player/podcast'
  import { settingsParts } from '../../../lib/settings/settings-map'
  import { takesPart } from '../../../lib/settings/settings-part.svelte'
  import { app, quietly } from '../../../lib/state.svelte'
  import { latest } from '../../../lib/store/latest'
  import { shownTab } from '../../../lib/ui/subtabs'
  import type {
    DocIndexStatus,
    FileId,
    FileKind,
    FileOrigin,
    FilesSettings,
    FolderInfo,
    MediaIndexStatus,
    ScanReport,
  } from '../../../lib/types'
  import Icon from '../../ui/Icon.svelte'
  import Loading from '../../ui/Loading.svelte'
  import MirrorSettingsPanel from '../parts/MirrorSettingsPanel.svelte'
  import SubTabs from '../../ui/SubTabs.svelte'
  import ActionRow from '../ActionRow.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import FactRow from '../FactRow.svelte'
  import LinkRow from '../LinkRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'

  // The panel needs the status and nothing else, whether or not Files was
  // ever opened.
  void files.refreshStatus()

  const tabs = settingsParts('files')
  let picked = $state('folder')
  takesPart(
    tabs.map((t) => t.id),
    (id) => (picked = id),
  )
  const sub = $derived(shownTab(tabs, picked))

  const status = $derived(files.status)
  const settings = $derived(files.settings)
  const folder = $derived(files.folderState)
  const usage = $derived(status?.usage ?? null)
  const report = $derived(status?.lastReport ?? null)

  /** The apps whose files can be kept encrypted, in the order they are drawn.
   *  `found` is not one: those are put in the folder by something else. */
  const ORIGINS: { id: Exclude<FileOrigin, 'found'>; label: string; words: string }[] = [
    { id: 'files', label: 'The Files app', words: 'Files you add yourself.' },
    { id: 'journal', label: 'Journal', words: 'Photos and files in entries.' },
    { id: 'notes', label: 'Notes', words: 'Photos and files in notes.' },
    {
      id: 'assistant',
      label: 'Assistant',
      words: 'Files you share in chats, and files Jatayu makes.',
    },
    { id: 'mail', label: 'Mail', words: 'Attachments saved from messages.' },
    { id: 'jobs', label: 'Background work', words: 'Files that background work brings back.' },
  ]

  const KINDS: Record<FileKind, string> = {
    image: 'Pictures',
    video: 'Videos',
    audio: 'Recordings',
    document: 'Documents',
    other: 'Other',
  }

  const TRASH: { days: number; label: string }[] = [
    { days: 7, label: '7 days' },
    { days: 14, label: '14 days' },
    { days: 30, label: '30 days' },
    { days: 60, label: '60 days' },
    { days: 90, label: '90 days' },
    { days: 0, label: 'Until I empty it' },
  ]
  const trashOptions = $derived(
    settings && !TRASH.some((t) => t.days === settings.trashDays)
      ? [{ days: settings.trashDays, label: `${settings.trashDays} days` }, ...TRASH]
      : TRASH,
  )

  function save(patch: Partial<FilesSettings>) {
    if (!settings) return
    void files.saveSettings({ ...$state.snapshot(settings), ...patch })
  }

  function setSealed(origin: FileOrigin, on: boolean) {
    if (!settings) return
    const rest = settings.encrypted.filter((o) => o !== origin)
    save({ encrypted: on ? [...rest, origin] : rest })
  }

  // ── Files that are still ordinary files ────────────────────────────

  /** The apps that can have all their plain files encrypted at once, among
   *  those turned on. */
  const offered = $derived(
    (['journal', 'notes'] as const).filter((id) => settings?.encrypted.includes(id)),
  )
  const sealing = $derived(status?.sealing ?? null)
  const toSeal = $derived(
    sealing?.running
      ? []
      : offered
          .map((id) => ({ id, count: status?.plain?.[id].present ?? 0 }))
          .filter((o) => o.count > 0),
  )
  const trashedCount = $derived(
    offered.reduce((n, id) => n + (status?.plain?.[id].trashed ?? 0), 0),
  )

  // How far it has got is read again while it goes.
  const encrypting = $derived(sealing?.running === true)
  $effect(() => {
    if (!encrypting) return
    const timer = setInterval(() => {
      if (!document.hidden) void files.refreshStatus()
    }, 2000)
    return () => clearInterval(timer)
  })

  // ── Where recordings and pictures are read ─────────────────────────

  const here = $derived(whereHere(app.vaultOnThisPhone, files.local))
  const speechHint = $derived.by(() => {
    const reader = status?.readers?.recordings
    if (!reader) return 'With a provider for speech, the sound is sent there.'
    return reader.local
      ? `The sound is turned into text on ${here}.`
      : `The sound is sent to ${readerName(reader, here)}.`
  })
  const pictureHint = $derived.by(() => {
    const reader = status?.readers?.pictures
    if (reader?.local) return `Each picture is read on ${here}.`
    const to = reader ? readerName(reader, here) : 'your model'
    return `Sends a small copy of each picture to ${to}, without location or camera details.`
  })

  /** What a scan found, in a line. */
  function summary(r: ScanReport): string {
    return [
      r.added > 0 ? `${r.added} new` : '',
      r.changed > 0 ? `${r.changed} changed` : '',
      r.moved > 0 ? `${r.moved} moved` : '',
      r.returned > 0 ? `${r.returned} came back` : '',
      r.missing > 0 ? `${r.missing} missing` : '',
      `${r.unchanged.toLocaleString()} unchanged`,
    ]
      .filter(Boolean)
      .join(', ')
  }

  // ── Documents ──────────────────────────────────────────────────────

  type FolderList = 'indexFolders' | 'skipFolders'

  /** The index as the service last said: counts, what could not be read, and
   *  whether a pass is running. Null until the first answer. */
  const index = $derived(files.indexStatus)
  /** The first answer has been asked for, so a null `index` means it failed. */
  let asked = $state(false)
  let rebuilding = $state(false)

  async function loadIndex(): Promise<void> {
    await files.refreshIndexStatus()
    asked = true
  }
  if (files.supported) void loadIndex()

  // Polled only while a pass is running, and not while the window is hidden.
  const working = $derived((index?.media.working.length ?? 0) > 0)
  const running = $derived(index?.running === true || working)
  $effect(() => {
    if (!running) return
    const timer = setInterval(() => {
      if (!document.hidden) void loadIndex()
    }, 3000)
    return () => clearInterval(timer)
  })

  // Changing what is indexed starts a pass in the service, which is not yet
  // running when the save returns: look again a moment later, and the poll
  // above takes over for as long as it is.
  let soon: ReturnType<typeof setTimeout> | null = null
  onDestroy(() => {
    if (soon) clearTimeout(soon)
  })

  async function saveDocuments(patch: Partial<FilesSettings>): Promise<void> {
    if (!settings) return
    await files.saveSettings({ ...$state.snapshot(settings), ...patch })
    await loadIndex()
    if (soon) clearTimeout(soon)
    soon = setTimeout(() => void loadIndex(), 1500)
  }

  async function rebuild(): Promise<void> {
    if (rebuilding) return
    rebuilding = true
    try {
      await files.reindexDocuments()
    } finally {
      rebuilding = false
    }
  }

  /** What could not be read, by file name: asked for once per set of files. */
  const failedIds = $derived(
    (index?.failed ?? [])
      .slice(0, 20)
      .map((f) => f.file)
      .join(','),
  )
  let failedNames = $state.raw<Record<FileId, string>>({})
  $effect(() => {
    const ids = failedIds ? failedIds.split(',') : []
    if (ids.length === 0) return
    let stale = false
    lookupFiles(ids)
      .then((found) => {
        if (!stale) failedNames = Object.fromEntries(found.map((f) => [f.id, f.name]))
      })
      .catch(() => {})
    return () => {
      stale = true
    }
  })

  /** The index in a line: how much is in it, and what is not. */
  function indexLine(s: DocIndexStatus): string {
    return [
      plural(s.indexed, 'document') + ' searchable',
      s.pending > 0 ? `${s.pending.toLocaleString()} waiting` : '',
      s.failed.length > 0 ? `${s.failed.length.toLocaleString()} couldn’t be read` : '',
    ]
      .filter(Boolean)
      .join(', ')
  }

  /** Recordings and pictures in a line: how many are read, and what waits. */
  function mediaLine(m: MediaIndexStatus): string {
    return [
      m.transcribed > 0 ? `${plural(m.transcribed, 'recording')} transcribed` : '',
      m.described > 0 ? `${plural(m.described, 'picture')} described` : '',
      m.waitingRecordings > 0
        ? `${plural(m.waitingRecordings, 'recording')} waiting` +
          (m.waitingMs > 0 ? ` (${formatSpan(m.waitingMs)} of sound)` : '')
        : '',
      m.waitingPictures > 0 ? `${plural(m.waitingPictures, 'picture')} waiting` : '',
      m.failed > 0 ? `${m.failed.toLocaleString()} couldn’t be read` : '',
    ]
      .filter(Boolean)
      .join(', ')
  }

  /** What is being read now, with how far it has got for a recording. The
   *  name is the file's own. */
  function workLine(w: MediaIndexStatus['working'][number]): string {
    const verb = w.reading === 'look' ? 'Describing' : 'Transcribing'
    const pct =
      w.reading === 'listen' && w.totalMs > 0
        ? `, ${Math.min(100, Math.floor((w.doneMs / w.totalMs) * 100))}%`
        : ''
    return `${verb} ${w.name}${pct}`
  }

  // The two lists of folders, and the one box that adds to either.

  /** Which list a folder is being added to, if any. */
  let adding = $state<FolderList | null>(null)
  /** The folder the browser is looking into, relative to the files folder;
   *  empty is the top. */
  let looking = $state('')
  let subfolders = $state.raw<FolderInfo[]>([])
  /** The listing of `looking` has arrived. */
  let listed = $state(false)
  let typed = $state('')
  let problem = $state<string | null>(null)
  const listing = latest()

  async function look(dir: string): Promise<void> {
    const token = listing.next()
    looking = dir
    listed = false
    try {
      const answer = await api.listFolder(dir)
      if (!listing.isCurrent(token)) return
      subfolders = answer.folders
    } catch (e) {
      if (!listing.isCurrent(token)) return
      subfolders = []
      await quietly(e)
    }
    listed = true
  }

  function startAdding(list: FolderList): void {
    adding = list
    typed = ''
    problem = null
    void look('')
  }

  /** A path as the settings keep it: relative to the files folder, with `/`
   *  and no slash at either end. The folder's own full path, pasted, is
   *  shortened to what is inside it. Null, with `problem` saying why, if it
   *  is not a place inside that folder. */
  function relativeFolder(raw: string): string | null {
    const text = raw.trim().replace(/\\/g, '/')
    const root = folder && folder.state !== 'notSetUp' ? folder.path : ''
    const base = root.replace(/\\/g, '/').replace(/\/+$/, '')
    let path = text
    if (base && (text === base || text.startsWith(`${base}/`))) {
      path = text.slice(base.length)
    } else if (/^([A-Za-z]:)?\//.test(text)) {
      problem = 'That’s outside your files folder. Enter a folder inside it, like Reading/Papers.'
      return null
    }
    path = path.replace(/^\/+|\/+$/g, '')
    if (path === '') {
      problem = 'That’s the whole folder. To cover all of it, remove every folder from the list.'
      return null
    }
    if (path.split('/').some((part) => part === '..' || part === '.')) {
      problem = 'Folder paths can’t contain “..”.'
      return null
    }
    return path
  }

  /** Save one of the two lists. */
  function saveFolders(list: FolderList, paths: string[]): void {
    void saveDocuments(list === 'indexFolders' ? { indexFolders: paths } : { skipFolders: paths })
  }

  function addFolder(list: FolderList, raw: string): void {
    if (!settings) return
    problem = null
    const path = relativeFolder(raw)
    if (path === null) return
    adding = null
    if (!settings[list].includes(path)) saveFolders(list, [...settings[list], path])
  }

  function dropFolder(list: FolderList, path: string): void {
    if (settings)
      saveFolders(
        list,
        settings[list].filter((p) => p !== path),
      )
  }

  const scanning = $derived(files.busy || status?.scanning === true)
  const reachable = $derived(folder?.state === 'available')
  const mostBytes = $derived(Math.max(1, ...(usage?.byKind.map((k) => k.bytes) ?? [])))
  const kinds = $derived(
    [...(usage?.byKind ?? [])].filter((k) => k.files > 0).sort((a, b) => b.bytes - a.bytes),
  )
</script>

<!-- Escape puts the folder browser away, and does not also leave Settings. Only
     while it is on the screen: the browser stays open behind another tab. -->
<svelte:window
  onkeydown={(e: KeyboardEvent) => {
    if (adding && sub === 'reading' && e.key === 'Escape') {
      e.stopPropagation()
      adding = null
    }
  }}
/>

<!-- One of the two lists of folders: what is on it, and a way to add -- by
     going down through the files folder's own subfolders, or by typing a
     path. Both are paths inside the files folder, never anywhere else. -->
{#snippet folderList(list: FolderList, label: string, words: string, none: string)}
  <div class="folders">
    <div class="set-group">{label}</div>
    <p class="set-pad words">{words}</p>
    {#if settings}
      <ul class="set-list" aria-label={label}>
        {#each settings[list] as path (path)}
          <li>
            <span class="path-icon"><Icon name="folder" size={14} /></span>
            <code class="set-item">{path}</code>
            <button
              class="btn btn-sm btn-outline btn-ghost-danger"
              title="Remove from the list"
              aria-label="Take {path} off the list"
              onclick={() => dropFolder(list, path)}
            >
              Remove
            </button>
          </li>
        {:else}
          <li class="set-empty">{none}</li>
        {/each}
      </ul>
    {/if}

    <div class="set-pad">
      {#if adding === list}
        <div class="browser" role="group" aria-label="Choose a folder">
          <nav class="crumbs" aria-label="Where you are in the files folder">
            <button class="crumb" onclick={() => void look('')}>Files folder</button>
            {#each crumbsOf(looking) as crumb (crumb.path)}
              <span class="sep" aria-hidden="true">/</span>
              <button class="crumb" onclick={() => void look(crumb.path)}>{crumb.name}</button>
            {/each}
          </nav>
          <div class="dirs scroll">
            {#each subfolders as sub (sub.path)}
              <button class="side-row" onclick={() => void look(sub.path)}>
                <span class="side-icon"><Icon name="folder" size={14} /></span>
                <span class="side-text">{sub.name}</span>
                <span class="side-count">{sub.items.toLocaleString()}</span>
              </button>
            {:else}
              <p class="hint">{listed ? 'No folders inside this one.' : 'Looking…'}</p>
            {/each}
          </div>
          <div class="set-buttons">
            <button
              class="btn btn-sm btn-outline"
              disabled={looking === ''}
              onclick={() => addFolder(list, looking)}
            >
              {looking === '' ? 'Open a folder below first' : `Use “${looking}”`}
            </button>
          </div>
          <form
            class="set-inline"
            onsubmit={(e) => {
              e.preventDefault()
              addFolder(list, typed)
            }}
          >
            <input
              class="field"
              bind:value={typed}
              placeholder="Or type a path, like Reading/Papers"
              aria-label="Path of a folder inside the files folder"
              autocomplete="off"
              spellcheck="false"
            />
            <button class="btn btn-sm" type="submit" disabled={!typed.trim()}>Add</button>
          </form>
          {#if problem}<p class="set-problem">{problem}</p>{/if}
          <div class="set-buttons">
            <button class="btn btn-sm" onclick={() => (adding = null)}>Cancel</button>
          </div>
        </div>
      {:else}
        <button class="btn btn-sm btn-outline" onclick={() => startAdding(list)}>
          <Icon name="plus" size={12} /> Add a folder
        </button>
      {/if}
    </div>
  </div>
{/snippet}

<SubTabs {tabs} bind:value={() => sub, (v: string) => (picked = v)} label="Files sections" />

{#if !files.supported}
  <p class="blank-note">This vault can’t keep files.</p>
{:else if !status || !settings}
  {#if files.error}
    <p class="hint">{files.error}</p>
  {:else}
    <Loading label="Looking at the folder…" />
  {/if}
{:else if sub === 'folder'}
  <SettingsSection title="Folder">
    {#if folder?.state === 'notSetUp'}
      <p class="set-pad">
        {#if app.vaultOnThisPhone}
          Your files stay in a folder inside Jatayu on this phone. To use one in another app, share
          it.
        {:else}
          Choose a folder for your files. Other apps and sync tools can use them there.
        {/if}
        Suggested: <code>{folder.suggested}</code>.
      </p>
      <div class="set-pad set-buttons">
        <button
          class="btn btn-outline"
          disabled={files.busy}
          onclick={() => void files.setUpFolder()}
        >
          Use this folder
        </button>
        {#if files.local}
          <button
            class="btn btn-outline"
            disabled={files.busy}
            onclick={() => void files.chooseFolder()}
          >
            Choose another…
          </button>
        {/if}
      </div>
    {:else if folder}
      <FactRow
        label="Where it is"
        value={folder.path}
        info={app.vaultOnThisPhone
          ? 'Your files stay in a folder inside Jatayu on this phone. To use one in another app, share it.'
          : 'To move it, move the folder yourself, then choose its new place here.'}
      />
      {#if folder.state === 'available'}
        <p class="set-pad state good"><Icon name="tick" size={14} /> Available</p>
      {:else if folder.state === 'unavailable'}
        <div class="set-pad">
          <p class="state bad"><Icon name="alert" size={14} /> Not available: {folder.reason}</p>
          <p>
            Nothing changes while the folder is unavailable. Your captions and tags are safe in the
            vault.
          </p>
        </div>
        <ActionRow
          label="Look for it again"
          button="Try again"
          onclick={() => void files.reload()}
        />
      {/if}
      {#if files.local}
        <ActionRow
          label="Use a different folder"
          button="Choose another…"
          disabled={files.busy}
          onclick={() => void files.chooseFolder()}
        />
      {/if}
      <ActionRow
        label="Look at the folder again"
        hint="Jatayu checks as files change and every five minutes. This checks now."
        info="For something a sync tool just brought in."
        button={scanning ? 'Looking…' : 'Check now'}
        disabled={scanning || !reachable}
        onclick={() => void files.rescan()}
      />
      {#if status.lastScan}
        <p class="set-pad">
          Last looked at {relativeTime(status.lastScan)}{report ? `: ${summary(report)}.` : '.'}
        </p>
      {/if}
      {#if report?.heldBack}
        <p class="set-pad set-problem">
          Many files disappeared at once, so none were marked missing. Is a drive unplugged? Check,
          then try again.
        </p>
      {/if}
      {#if report?.errors && report.errors.length > 0}
        <Fold label="Couldn’t read {plural(report.errors.length, 'file')}" class="set-pad problems">
          <ul>
            {#each report.errors.slice(0, 20) as problem, i (i)}<li>{problem}</li>{/each}
          </ul>
        </Fold>
      {/if}
    {/if}
  </SettingsSection>

  <!-- This computer's own copy of a server's files: only for a window on a
       server, from the desktop app, which is the one that keeps it. -->
  {#if app.remote && !isWeb && !mobileShell}
    <MirrorSettingsPanel />
  {/if}

  {#if !files.sealsEverything}
    <SettingsSection
      title="Encryption"
      note="Files from apps you turn on are encrypted in the vault instead of the folder. Other programs can’t open or change them, and searching what files say skips them."
      info="Sync tools don’t see them either. You can change any file later in its details."
    >
      {#each ORIGINS as o (o.id)}
        <SwitchRow
          label={o.label}
          hint={o.words}
          checked={settings.encrypted.includes(o.id)}
          onchange={(on: boolean) => setSealed(o.id, on)}
        />
      {/each}
      {#each toSeal as o (o.id)}
        <ActionRow
          label={stillPlain(o.count, o.id)}
          hint={LEAVES_FOLDER}
          button="Encrypt them"
          disabled={!reachable}
          onclick={() => files.sealOrigins([o.id])}
        />
      {/each}
      {#if sealingLine(sealing)}
        <p class="set-pad" role="status">{sealingLine(sealing)}</p>
      {/if}
      {#if trashedCount > 0}
        <ActionRow
          label={trashedPlain(trashedCount, settings.trashDays)}
          hint="From your journal and notes."
          button="Empty Recently deleted"
          onclick={() => files.emptyTrash()}
        />
      {/if}
    </SettingsSection>
  {/if}
{:else if sub === 'reading'}
  <SettingsSection title="Assistant">
    <SwitchRow
      label="Let Jatayu find and read your files"
      hint="After reading a file, Jatayu asks before opening web pages."
      info="Jatayu can find, read and organize files. It always sees files you attach. It asks about web pages until that reply ends."
      checked={settings.assistantAccess}
      onchange={(assistantAccess: boolean) => save({ assistantAccess })}
    />
    <SwitchRow
      label="Name the places photos were taken"
      hint="Sends a photo’s coordinates, not the photo, to OpenStreetMap."
      info="Finds the town or city. This sends where you were over the internet, so it’s off until you turn it on."
      checked={settings.namePlaces}
      onchange={(namePlaces: boolean) => save({ namePlaces })}
    />
  </SettingsSection>

  <SettingsSection title="Documents">
    <SwitchRow
      label="Let Jatayu search inside documents"
      hint="Makes PDFs, books, text and web pages searchable."
      info="Lets Jatayu find passages across documents. Only your files folder is read, and encrypted files are skipped."
      checked={settings.indexDocuments}
      onchange={(indexDocuments: boolean) => saveDocuments({ indexDocuments })}
    />
    {#if settings.indexDocuments && !settings.assistantAccess}
      <p class="set-pad">Turn on “Let Jatayu find and read your files” to use this.</p>
    {/if}

    {#if settings.indexDocuments || settings.catalogueFiles}
      {@render folderList(
        'indexFolders',
        'Folders to read',
        'Includes subfolders. An empty list means the whole folder.',
        'The whole folder',
      )}
      {@render folderList(
        'skipFolders',
        'Folders to leave out',
        'Skipped even inside a folder listed above.',
        'None',
      )}
    {/if}

    {#if settings.indexDocuments}
      <SwitchRow
        label="Transcribe recordings and videos"
        hint={speechHint}
        info="Makes podcasts, audiobooks, memos and videos searchable. Uses your speech model, and adds nothing to your folder."
        checked={settings.transcribeRecordings}
        onchange={(transcribeRecordings: boolean) => saveDocuments({ transcribeRecordings })}
      />
      {#if settings.transcribeRecordings}
        <SwitchRow
          child
          label="Music too"
          hint="Off: songs are found by tags and lyrics. On takes as long as the songs play."
          checked={settings.transcribeMusic}
          onchange={(transcribeMusic: boolean) => saveDocuments({ transcribeMusic })}
        />
      {/if}
      <SwitchRow
        label="Describe pictures"
        hint={pictureHint}
        info="Uses your Fast model, or Everyday if Fast can’t see pictures. Descriptions make pictures searchable."
        checked={settings.describePictures}
        onchange={(describePictures: boolean) => saveDocuments({ describePictures })}
      />
      <LinkRow
        label="Search index"
        hint={index && (index.media.listenBlocked || index.media.lookBlocked)
          ? 'Some files are waiting. See why.'
          : null}
        value={index ? indexLine(index) : null}
        tab="files"
        part="storage"
        section="Index"
      />
    {/if}
  </SettingsSection>

  <SettingsSection title="Library">
    <SwitchRow
      label="Put books, films and shows in the Library"
      hint="Adds items from your document folders. Deleted items stay deleted."
      info="Books, audiobooks, films, TV, podcasts and albums go on Library shelves, with details from each file."
      checked={settings.catalogueFiles}
      onchange={(catalogueFiles: boolean) => saveDocuments({ catalogueFiles })}
    />
  </SettingsSection>
{:else}
  <SettingsSection title="Recently deleted">
    <ChoiceRow
      label="Keep deleted items for"
      hint="For files here and everything in Recently deleted."
      info="Nothing in the folder is ever deleted any other way."
      value={settings.trashDays}
      options={trashOptions.map((t) => ({ value: t.days, label: t.label }))}
      onchange={(trashDays: number) => save({ trashDays })}
    />
  </SettingsSection>

  {#if usage}
    <SettingsSection title="Used">
      <FactRow label="In the folder and the vault">
        {formatSize(usage.bytes)} in {plural(usage.files, 'file')}
      </FactRow>
      {#if kinds.length > 0}
        <ul class="set-pad kinds">
          {#each kinds as k (k.kind)}
            <li>
              <span class="kind">{KINDS[k.kind]}</span>
              <span
                class="bar"
                role="img"
                aria-label="{formatSize(k.bytes)} of {formatSize(usage.bytes)}"
              >
                <span class="fill" style:width="{Math.max(2, (k.bytes / mostBytes) * 100)}%"></span>
              </span>
              <span class="size">{formatSize(k.bytes)}</span>
              <span class="n">{k.files.toLocaleString()}</span>
            </li>
          {/each}
        </ul>
      {/if}
      {#if usage.sealedFiles > 0 || usage.trashedFiles > 0 || usage.missingFiles > 0}
        <p class="set-pad">
          {#if usage.sealedFiles > 0}
            {plural(usage.sealedFiles, 'file')} ({formatSize(usage.sealedBytes)}) kept encrypted
            inside the vault.
          {/if}
          {#if usage.trashedFiles > 0}
            {plural(usage.trashedFiles, 'file')} ({formatSize(usage.trashedBytes)}) in Recently
            deleted.
          {/if}
          {#if usage.missingFiles > 0}
            {plural(usage.missingFiles, 'file')} missing from the folder.
          {/if}
        </p>
      {/if}
    </SettingsSection>
  {/if}

  {#if settings.indexDocuments}
    <SettingsSection title="Index">
      <div class="set-pad lines">
        {#if !index}
          <p>{asked ? 'Can’t check the index right now.' : 'Looking…'}</p>
        {:else}
          <p class="state">
            {#if index.running}<Icon name="refresh" size={14} /> Reading documents…{/if}
            {indexLine(index)}
          </p>
          {#if mediaLine(index.media) || index.media.working.length > 0}
            <p class="state">{mediaLine(index.media)}</p>
            {#each index.media.working.slice(0, 3) as w (w.file ?? w.name)}
              <p class="state"><Icon name="refresh" size={14} /> {workLine(w)}</p>
            {/each}
          {/if}
          {#if index.media.listenBlocked && settings.transcribeRecordings}
            <p>Recordings wait: {index.media.listenBlocked}</p>
          {/if}
          {#if index.media.lookBlocked && settings.describePictures}
            <p>Pictures wait: {index.media.lookBlocked}</p>
          {/if}
          {#if index.lastPass && !index.running}
            <p>Last updated {relativeTime(index.lastPass)}.</p>
          {/if}
          {#if index.failed.length > 0}
            <Fold label="Couldn’t read {plural(index.failed.length, 'document')}" class="problems">
              <ul>
                {#each index.failed.slice(0, 20) as failure (failure.file)}
                  <li>{failedNames[failure.file] ?? 'A document'}: {failure.reason}</li>
                {/each}
              </ul>
            </Fold>
          {/if}
        {/if}
      </div>
      <ActionRow
        label="Rebuild the index"
        hint="Reads every document again. Searching finds less until it is done."
        button={rebuilding ? 'Starting…' : 'Rebuild the index'}
        disabled={rebuilding || !reachable}
        onclick={() => void rebuild()}
      />
    </SettingsSection>
  {/if}
{/if}

<style>
  code {
    padding: 1px 4px;
    border-radius: 4px;
    background: var(--bg-sunken);
    color: var(--fg-muted);
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    overflow-wrap: anywhere;
    user-select: text;
  }
  code.set-item {
    background: none;
    padding: 0;
  }
  .lines > * + * {
    margin-top: var(--sp-2);
  }

  /* The two lists of folders for the document index. */
  .folders .set-group {
    padding-bottom: 0;
  }
  .words {
    padding-top: var(--sp-1);
    padding-bottom: 0;
    color: var(--fg-subtle);
  }
  .path-icon {
    flex: none;
    display: grid;
    place-items: center;
    color: var(--fg-faint);
  }
  .browser {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding: var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }
  .crumbs {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px;
    font-size: var(--text-sm);
  }
  .crumb {
    padding: 1px var(--sp-1);
    border-radius: var(--radius-sm);
    color: var(--accent);
    font-weight: 500;
  }
  .crumb:hover {
    background: var(--bg-hover);
  }
  .sep {
    color: var(--fg-faint);
  }
  .dirs {
    display: flex;
    flex-direction: column;
    max-height: calc(var(--side-row-h) * 6);
  }
  .dirs .hint {
    padding: var(--sp-2) var(--sp-3);
  }

  .state {
    display: flex;
    align-items: baseline;
    gap: var(--sp-2);
  }
  .state :global(svg) {
    translate: 0 2px;
  }
  .state.good {
    color: var(--fg);
    font-weight: 500;
  }
  .state.bad {
    color: var(--danger);
    font-weight: 500;
  }
  :global(.fold.problems) {
    color: var(--fg-subtle);
  }
  :global(.fold.problems) ul {
    margin: var(--sp-2) 0 0;
    padding-left: var(--sp-5);
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    overflow-wrap: anywhere;
    user-select: text;
  }

  /* One hue, the Files app's: the length is the figure, and the kind is its label. */
  .kinds {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    margin: 0;
    list-style: none;
  }
  .kinds li {
    display: grid;
    grid-template-columns: 6.5em minmax(0, 1fr) 5.5em 4em;
    align-items: center;
    gap: var(--sp-3);
  }
  .bar {
    height: 8px;
    border-radius: 4px;
    background: var(--bg-sunken);
    overflow: hidden;
  }
  .fill {
    display: block;
    height: 100%;
    border-radius: 4px;
    background: var(--app-files);
  }
  .size,
  .n {
    text-align: right;
    font-variant-numeric: tabular-nums;
    color: var(--fg);
  }
  .n {
    color: var(--fg-subtle);
  }
</style>

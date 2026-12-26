<script lang="ts">
  // What the assistant knows about you, as it keeps it: topics in a small
  // tree, each with a gist and the memories under it.
  //
  // Its other tab, `LearnedPanel`, is what Jatayu learned from what you do
  // with its work.
  //
  // The left side is the tree (a picker on a phone); the right is the topic
  // open. You can read, correct, move and delete all of it. What you write
  // wins: a gist you edit is pinned, and the assistant files under it and
  // adds beside it but does not rewrite it until you hand it back.

  import { onDestroy, onMount } from 'svelte'
  import { assistant } from '../../lib/assistant/assistant.svelte'
  import { api } from '../../lib/api'
  import { focusOnMount } from '../../lib/ui/focus'
  import { relativeTime } from '../../lib/format'
  import {
    groupByKind,
    memoriesIn,
    topicCounts,
    topicRows,
    withDescendants,
  } from '../../lib/assistant/memory-topics'
  import { phone } from '../../lib/phone/phone.svelte'
  import { proposals, recordAs } from '../../lib/assistant/proposals.svelte'
  import type { Memory, MemoryTopic } from '../../lib/types'
  import AssistantPicture from './AssistantPicture.svelte'
  import ConfirmDialog from '../ui/ConfirmDialog.svelte'
  import MemoryItem from './MemoryItem.svelte'
  import ProposalGhost from './ProposalGhost.svelte'
  import LearnedPanel from './LearnedPanel.svelte'
  import SubTabs from '../ui/SubTabs.svelte'
  import { settingsParts } from '../../lib/settings/settings-map'
  import { takesPart } from '../../lib/settings/settings-part.svelte'
  import LinkRow from '../settings/LinkRow.svelte'
  import SettingsSection from '../settings/SettingsSection.svelte'

  /** The deepest a topic may sit, as the service allows. */
  const MAX_DEPTH = 3
  const MAX_SUMMARY = 1_200

  const tabs = settingsParts('memory')
  let sub = $state('remembered')
  takesPart(
    tabs.map((p) => p.id),
    (id) => (sub = id),
  )

  onMount(() => {
    void assistant.refreshTopics()
    void assistant.refreshChanges()
  })

  // A proposal saved somewhere else's store, from in here, does not come back
  // as a change event this window raises itself -- see `onAccepted` on
  // `proposals.svelte.ts`. Memory is the one record this app also owns, so it
  // is the one store this view has to reload for itself.
  const unsubscribeMemoryAccepted = proposals.onAccepted('memory', async () => {
    assistant.memories = await api.memories()
  })
  onDestroy(unsubscribeMemoryAccepted)

  const memoryProposals = $derived(proposals.forKind('memory'))

  const rows = $derived(topicRows(assistant.topics))
  const counts = $derived(topicCounts(assistant.memories, assistant.topics))
  const inbox = $derived(memoriesIn(assistant.memories, assistant.topics, 'inbox'))
  const struck = $derived(memoriesIn(assistant.memories, assistant.topics, 'struck'))

  let picked = $state<string | null>(null)
  /** What is open: the pick if it is still there, else the inbox if it has
   *  anything in it, else the first topic. */
  const current = $derived.by((): string => {
    if (picked === 'inbox' || picked === 'struck') return picked
    if (picked && assistant.topics.some((t) => t.id === picked)) return picked
    if (inbox.length > 0) return 'inbox'
    return rows[0]?.topic.id ?? 'inbox'
  })
  const topic = $derived(assistant.topics.find((t) => t.id === current) ?? null)
  const row = $derived(rows.find((r) => r.topic.id === current) ?? null)
  const here = $derived(memoriesIn(assistant.memories, assistant.topics, current))
  const groups = $derived(groupByKind(here))
  const children = $derived(rows.filter((r) => r.topic.parentId === current))

  // ── What changed last night ──────────────────────────────────────────────

  const lastNight = $derived.by(() => {
    const since = Date.now() - 36 * 3_600_000
    return assistant.changes.filter(
      (c) => c.area === 'memory' && !c.undoneAt && new Date(c.at).getTime() > since,
    ).length
  })

  // ── Adding a fact ────────────────────────────────────────────────────────

  let adding = $state(false)
  let newFact = $state('')

  function commitFact() {
    const text = newFact
    newFact = ''
    adding = false
    void assistant.remember(text, topic?.id ?? null)
  }

  // ── Renaming, and the summary ────────────────────────────────────────────

  let renaming = $state(false)
  let nameDraft = $state('')
  let nameError = $state('')
  let editingSummary = $state(false)
  let summaryDraft = $state('')
  let summaryError = $state('')

  function beginRename(t: MemoryTopic) {
    nameDraft = t.name
    nameError = ''
    renaming = true
  }

  async function commitRename(t: MemoryTopic) {
    if (!renaming) return
    const name = nameDraft.trim()
    if (name === t.name) {
      renaming = false
      return
    }
    const refused = await assistant.saveTopic({ ...t, name })
    if (refused) nameError = refused
    else renaming = false
  }

  function beginSummary(t: MemoryTopic) {
    summaryDraft = t.summary
    summaryError = ''
    editingSummary = true
  }

  async function commitSummary(t: MemoryTopic) {
    if (summaryDraft.trim() === t.summary.trim()) {
      editingSummary = false
      return
    }
    const refused = await assistant.saveTopic({ ...t, summary: summaryDraft.trim() })
    if (refused) summaryError = refused
    else editingSummary = false
  }

  async function handBack(t: MemoryTopic) {
    summaryError = (await assistant.unpinTopic(t)) ?? ''
  }

  // ── A new topic ──────────────────────────────────────────────────────────

  /** `false` closed; `null` at the top; an id is the parent. */
  let making = $state<false | null | string>(false)
  let makeName = $state('')
  let makeError = $state('')

  function beginMake(parent: string | null) {
    makeName = ''
    makeError = ''
    making = parent
  }

  async function commitMake() {
    if (making === false) return
    if (!makeName.trim()) {
      making = false
      return
    }
    const parent = making
    const refused = await assistant.addTopic(makeName, parent)
    if (refused) {
      makeError = refused
      return
    }
    making = false
    // Open what was just made.
    const made = assistant.topics.find(
      (t) => (t.parentId ?? null) === parent && t.name === makeName.trim(),
    )
    if (made) picked = made.id
  }

  // ── Deleting ─────────────────────────────────────────────────────────────

  let deleting = $state(false)
  /** Where its memories go: `''` is its parent (the inbox, at the top). */
  let into = $state('')
  let confirming = $state(false)
  let deleteError = $state('')

  const destinations = $derived.by(() => {
    if (!topic) return []
    const gone = withDescendants(assistant.topics, topic.id)
    return rows.filter((r) => !gone.has(r.topic.id))
  })
  const parentName = $derived(
    topic?.parentId ? (rows.find((r) => r.topic.id === topic.parentId)?.path ?? '') : '',
  )
  const intoName = $derived(
    into ? (rows.find((r) => r.topic.id === into)?.path ?? '') : parentName || 'Not yet filed',
  )

  async function removeTopic() {
    if (!topic) return
    const id = topic.id
    confirming = false
    const refused = await assistant.removeTopic(id, into || null)
    if (refused) {
      deleteError = refused
      return
    }
    deleting = false
    picked = null
  }

  // ── Forgetting a memory ──────────────────────────────────────────────────

  let pendingForget = $state<{ id: string; text: string } | null>(null)

  async function forget() {
    const target = pendingForget
    pendingForget = null
    if (target) await assistant.forget(target.id)
  }

  const askForget = (m: Memory) => (pendingForget = { id: m.id, text: m.text })

  /** Leaving a topic closes whatever was half-done on it. */
  $effect(() => {
    void current
    renaming = false
    editingSummary = false
    deleting = false
    confirming = false
    adding = false
    deleteError = ''
  })
</script>

<div class="memory-view">
  <SubTabs {tabs} bind:value={sub} label="Memory" />

  {#if sub === 'learned'}
    <LearnedPanel />
  {:else}
    <AssistantPicture />

    {#if lastNight > 0}
      <p class="note" role="status">
        {lastNight}
        {lastNight === 1 ? 'memory' : 'memories'} changed last night.
        <button class="link" onclick={() => assistant.showChanges('memory')}>
          See what changed
        </button>
      </p>
    {/if}

    {#if memoryProposals.length > 0}
      <SettingsSection title="Should Jatayu remember this?" plain>
        <div class="proposals">
          {#each memoryProposals as p (p.id)}
            <ProposalGhost proposal={p} confirm={true} color="var(--accent)">
              {recordAs(p, 'memory')?.text ?? p.caption}
            </ProposalGhost>
          {/each}
        </div>
      </SettingsSection>
    {/if}

    <SettingsSection
      title="Topics"
      info="Jatayu reads each topic’s summary when a chat starts, and the details when the subject comes up."
      plain
    >
      <div class="split" class:phone={phone.on}>
        {#if phone.on}
          <select
            class="field picker"
            aria-label="Topic"
            value={current}
            onchange={(e) => (picked = e.currentTarget.value)}
          >
            {#if inbox.length > 0}<option value="inbox">Not yet filed · {inbox.length}</option>{/if}
            {#each rows as r (r.topic.id)}
              <option value={r.topic.id}>
                {' '.repeat(r.depth)}{r.topic.name} · {counts.get(r.topic.id) ?? 0}
              </option>
            {/each}
            {#if struck.length > 0}
              <option value="struck">Marked wrong · {struck.length}</option>
            {/if}
          </select>
          <button class="btn btn-sm btn-outline newtopic" onclick={() => beginMake(null)}
            >New topic</button
          >
        {:else}
          <nav class="tree" aria-label="Topics">
            {#if inbox.length > 0}
              <button
                class="side-row"
                class:sel={current === 'inbox'}
                aria-current={current === 'inbox' ? 'true' : undefined}
                onclick={() => (picked = 'inbox')}
              >
                <span class="side-text">Not yet filed</span>
                <span class="side-count strong">{inbox.length}</span>
              </button>
            {/if}
            {#each rows as r (r.topic.id)}
              <button
                class="side-row"
                class:sel={current === r.topic.id}
                style:padding-left="calc(var(--sp-3) + {r.depth} * var(--sp-4))"
                aria-current={current === r.topic.id ? 'true' : undefined}
                onclick={() => (picked = r.topic.id)}
              >
                <span class="side-text">{r.topic.name}</span>
                <span class="side-count">{counts.get(r.topic.id) ?? 0}</span>
              </button>
            {/each}
            {#if struck.length > 0}
              <button
                class="side-row"
                class:sel={current === 'struck'}
                aria-current={current === 'struck' ? 'true' : undefined}
                onclick={() => (picked = 'struck')}
              >
                <span class="side-text">Marked wrong</span>
                <span class="side-count">{struck.length}</span>
              </button>
            {/if}
            <button class="side-row add" onclick={() => beginMake(null)}>
              <span class="side-text">New topic</span>
            </button>
          </nav>
        {/if}

        <section class="content" aria-label={topic?.name ?? 'Memories'}>
          {#if making !== false}
            <div class="make">
              <input
                class="field"
                aria-label="Name of the new topic"
                placeholder={making === null ? 'A new topic' : 'A new subtopic'}
                bind:value={makeName}
                use:focusOnMount
                onkeydown={(e) => {
                  if (e.key === 'Enter') void commitMake()
                  if (e.key === 'Escape') making = false
                }}
              />
              <button class="btn btn-primary" onclick={() => void commitMake()}>Add</button>
              <button class="btn" onclick={() => (making = false)}>Cancel</button>
            </div>
            {#if makeError}<p class="refused" role="alert">{makeError}</p>{/if}
          {/if}

          {#if topic}
            <header class="title">
              {#if renaming}
                <input
                  class="field name"
                  aria-label="Topic name"
                  bind:value={nameDraft}
                  use:focusOnMount
                  onblur={() => void commitRename(topic)}
                  onkeydown={(e) => {
                    if (e.key === 'Enter') void commitRename(topic)
                    if (e.key === 'Escape') renaming = false
                  }}
                />
              {:else}
                <h3 class="topic-name">
                  <button class="rename" title="Rename" onclick={() => beginRename(topic)}>
                    {topic.name}
                  </button>
                </h3>
              {/if}
            </header>
            {#if row && row.depth > 0}<p class="dim">{row.path}</p>{/if}
            {#if nameError && renaming}<p class="refused" role="alert">{nameError}</p>{/if}

            <div class="summary">
              {#if editingSummary}
                <textarea
                  class="field area"
                  rows="5"
                  aria-label="Summary of {topic.name}"
                  maxlength={MAX_SUMMARY}
                  bind:value={summaryDraft}
                  use:focusOnMount
                ></textarea>
                {#if summaryError}<p class="refused" role="alert">{summaryError}</p>{/if}
                <div class="save-row">
                  <span class="dim">{summaryDraft.length} / {MAX_SUMMARY}</span>
                  <span class="spacer"></span>
                  <button class="btn" onclick={() => (editingSummary = false)}>Cancel</button>
                  <button class="btn btn-primary" onclick={() => void commitSummary(topic)}>
                    Save
                  </button>
                </div>
              {:else}
                {#if topic.summary}
                  <p class="gist">{topic.summary}</p>
                {:else}
                  <p class="dim">
                    No summary yet. Jatayu writes one as it learns, or write your own.
                  </p>
                {/if}
                <div class="meta">
                  {#if topic.pinned}
                    <span class="dim">Yours. Jatayu adds beside it, never over it.</span>
                    <button class="btn btn-sm btn-outline" onclick={() => void handBack(topic)}>
                      Let Jatayu update it
                    </button>
                  {:else if topic.summary}
                    <span class="dim">Last rewritten {relativeTime(topic.updatedAt)}</span>
                  {/if}
                  <button class="btn btn-sm btn-outline" onclick={() => beginSummary(topic)}
                    >Edit</button
                  >
                </div>
                {#if summaryError}<p class="refused" role="alert">{summaryError}</p>{/if}
              {/if}
            </div>
          {:else if current === 'inbox'}
            <h3 class="topic-name">Not yet filed</h3>
            <p class="hint">
              Memories without a topic. Jatayu files them over time, or move them yourself.
            </p>
          {:else}
            <h3 class="topic-name">Marked wrong</h3>
            <p class="hint">
              You said these are wrong. They’re kept so Jatayu doesn’t learn them again.
            </p>
          {/if}

          {#if current !== 'struck'}
            {#if adding}
              <input
                class="field"
                aria-label="Something to remember"
                placeholder="Plans the week on Sunday evening"
                bind:value={newFact}
                use:focusOnMount
                onblur={commitFact}
                onkeydown={(e) => {
                  if (e.key === 'Enter') commitFact()
                  if (e.key === 'Escape') {
                    newFact = ''
                    adding = false
                  }
                }}
              />
            {:else}
              <div class="tools">
                <button class="btn btn-sm btn-outline" onclick={() => (adding = true)}
                  >Add a memory</button
                >
                {#if topic && (row?.depth ?? 0) < MAX_DEPTH - 1}
                  <button class="btn btn-sm btn-outline" onclick={() => beginMake(topic.id)}>
                    New subtopic
                  </button>
                {/if}
                <span class="spacer"></span>
                {#if topic}
                  <button
                    class="btn btn-sm btn-ghost-danger"
                    onclick={() => {
                      into = ''
                      deleteError = ''
                      deleting = !deleting
                    }}
                  >
                    Delete topic
                  </button>
                {/if}
              </div>
            {/if}
          {/if}

          {#if deleting && topic}
            <div class="deleting">
              <label class="field-row">
                <span>Where do its memories go?</span>
                <select class="field" bind:value={into}>
                  <option value="">{parentName || 'Not yet filed'}</option>
                  {#each destinations as d (d.topic.id)}
                    {#if d.topic.id !== topic.parentId}
                      <option value={d.topic.id}>{d.path}</option>
                    {/if}
                  {/each}
                </select>
              </label>
              {#if deleteError}<p class="refused" role="alert">{deleteError}</p>{/if}
              <div class="save-row">
                <span class="spacer"></span>
                <button class="btn" onclick={() => (deleting = false)}>Cancel</button>
                <button class="btn btn-danger" onclick={() => (confirming = true)}
                  >Delete topic</button
                >
              </div>
            </div>
          {/if}

          {#if current === 'struck'}
            {#if struck.length > 0}
              <div class="set-card">
                {#each struck as m (m.id)}
                  <MemoryItem memory={m} {rows} onforget={askForget} />
                {/each}
              </div>
            {/if}
          {:else}
            {#if groups.worked.length > 0}
              <SettingsSection
                title="What Jatayu has noticed"
                note="Jatayu worked these out itself. Mark any that are wrong."
              >
                {#each groups.worked as m (m.id)}
                  <MemoryItem memory={m} {rows} onforget={askForget} />
                {/each}
              </SettingsSection>
            {/if}
            {#if groups.plain.length > 0}
              {#if groups.worked.length > 0}
                <SettingsSection title="Facts and instructions">
                  {#each groups.plain as m (m.id)}
                    <MemoryItem memory={m} {rows} onforget={askForget} />
                  {/each}
                </SettingsSection>
              {:else}
                <div class="set-card">
                  {#each groups.plain as m (m.id)}
                    <MemoryItem memory={m} {rows} onforget={askForget} />
                  {/each}
                </div>
              {/if}
            {/if}
            {#if here.length === 0 && !adding}
              <p class="hint">
                {topic
                  ? 'Nothing filed here yet.'
                  : 'Nothing yet. Jatayu remembers things as you talk.'}
              </p>
            {/if}
          {/if}

          {#if children.length > 0}
            <SettingsSection title="Under {topic?.name}">
              {#each children as c (c.topic.id)}
                <button class="sub" onclick={() => (picked = c.topic.id)}>
                  <span class="subname">{c.topic.name}</span>
                  <span class="dim">{counts.get(c.topic.id) ?? 0}</span>
                  {#if c.topic.summary}<span class="subgist">{c.topic.summary}</span>{/if}
                </button>
              {/each}
            </SettingsSection>
          {/if}
        </section>
      </div>
    </SettingsSection>

    <div class="set-card">
      <LinkRow
        label="About you"
        hint="Put lasting facts, like your name and city, there."
        tab="profile"
      />
    </div>
  {/if}
</div>

{#if pendingForget}
  <ConfirmDialog
    title="Forget this?"
    detail={'“' + pendingForget.text + '” goes to Recently deleted, where you can restore it.'}
    confirmLabel="Forget"
    onconfirm={forget}
    oncancel={() => (pendingForget = null)}
  />
{/if}

{#if confirming && topic}
  <ConfirmDialog
    title="Delete “{topic.name}”?"
    detail={`Its ${counts.get(topic.id) ?? 0} ${(counts.get(topic.id) ?? 0) === 1 ? 'memory' : 'memories'} and any subtopics move to ${intoName}. Nothing is lost.`}
    confirmLabel="Delete topic"
    onconfirm={() => void removeTopic()}
    oncancel={() => (confirming = false)}
  />
{/if}

<style>
  .memory-view {
    display: grid;
    gap: var(--sp-3);
    min-width: 0;
  }

  .hint {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: 1.5;
  }

  .link {
    color: var(--accent);
    font-size: var(--text-sm);
  }

  .link:hover {
    text-decoration: underline;
  }

  .dim {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
  }

  .note {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }

  .split {
    display: grid;
    grid-template-columns: minmax(10rem, 14rem) minmax(0, 1fr);
    gap: var(--sp-4);
    align-items: start;
  }

  .split.phone {
    grid-template-columns: minmax(0, 1fr);
  }

  .tree {
    display: grid;
    gap: 2px;
  }

  .side-row.add {
    color: var(--fg-subtle);
  }

  .picker {
    width: 100%;
    min-height: 44px;
  }

  .newtopic {
    justify-self: start;
    min-height: 44px;
  }

  .content {
    display: grid;
    gap: var(--sp-2);
    min-width: 0;
  }

  .title {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }

  /* Under the section's "Topics", so no bigger than it. */
  .topic-name {
    margin: 0;
    font-size: var(--text-base);
    font-weight: 600;
  }

  .rename {
    color: inherit;
    font: inherit;
    text-align: left;
  }

  .rename:hover {
    text-decoration: underline dotted;
  }

  .name {
    flex: 1;
  }

  .summary {
    display: grid;
    gap: var(--sp-2);
  }

  .gist {
    color: var(--fg);
    font-size: var(--text-base);
    line-height: 1.55;
  }

  .meta,
  .tools,
  .make,
  .save-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2) var(--sp-3);
  }

  .make .field {
    flex: 1;
    min-width: 8rem;
  }

  .spacer {
    flex: 1;
  }

  .area {
    resize: vertical;
    font-family: inherit;
    line-height: 1.5;
  }

  .refused {
    color: var(--danger);
    font-size: var(--text-sm);
  }

  .deleting {
    display: grid;
    gap: var(--sp-2);
    padding: var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
  }

  .field-row {
    display: grid;
    gap: var(--sp-1);
    font-size: var(--text-sm);
  }

  .proposals {
    display: grid;
    gap: var(--sp-2);
  }

  .sub {
    width: 100%;
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--sp-1) var(--sp-3);
    padding: var(--sp-3) var(--set-inset, var(--sp-4));
    text-align: left;
  }

  .sub:hover {
    background: var(--bg-hover);
  }

  .subname {
    color: var(--fg);
    font-weight: 500;
  }

  .subgist {
    flex: 1 1 100%;
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }

  :global([data-phone]) .meta .btn,
  :global([data-phone]) .tools .btn,
  :global([data-phone]) .make .btn {
    display: inline-flex;
    align-items: center;
    min-height: 44px;
    font-size: var(--text-base);
  }
  :global([data-phone]) .rename {
    min-height: 44px;
  }
</style>

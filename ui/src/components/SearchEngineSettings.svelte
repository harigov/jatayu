<script lang="ts">
  // Which engine searches the web, and the keys two of them want.
  //
  // Each change is saved as it is made, with no part in the pane's own Save:
  // a key is typed into a box that must be emptied the moment it is kept, and
  // the choice of an engine means nothing until its key is in. Picking an
  // engine that has its key switches to it; picking one that has none opens
  // the box for it and changes nothing until the key is saved. A key is saved
  // once it has answered a search, so that a wrong one never takes the place
  // of one that works.
  //
  // Not under the assistant's web switch, though it sits beside it: the
  // library looks things up, and a meeting's brief does, whether or not the
  // assistant may.

  import { api } from '../lib/api'
  import { openExternal } from '../lib/open-external'
  import { VaultError, type SearchEngine, type WebSearchInfo } from '../lib/types'
  import { web } from '../lib/websearch'
  import Icon from './Icon.svelte'

  interface About {
    id: SearchEngine
    label: string
    about: string
    /** Where a key comes from. */
    keys?: { url: string; site: string }
  }

  const ENGINES: About[] = [
    {
      id: 'duckduckgo',
      label: 'DuckDuckGo',
      about:
        'Works with nothing to set up. It has no search service for apps, so it sometimes takes ' +
        'this one for a robot and turns searches away, for hours or longer.',
    },
    {
      id: 'brave',
      label: 'Brave Search',
      about:
        'Needs a key of your own. About 1,000 searches a month are free; signing up takes a ' +
        'payment card. It says it keeps searches for up to 90 days and does not train on them.',
      keys: {
        url: 'https://api-dashboard.search.brave.com/',
        site: 'api-dashboard.search.brave.com',
      },
    },
    {
      id: 'exa',
      label: 'Exa',
      about:
        'Needs a key of your own. About 1,400 searches a month are free, with no card. It uses ' +
        'what you search for to train its models.',
      keys: { url: 'https://dashboard.exa.ai/', site: 'dashboard.exa.ai' },
    },
  ]

  let info = $state<WebSearchInfo | null>(null)
  /** An older server has no choice to offer, and is searched the one way. */
  let absent = $state(false)
  /** The engine whose key is being typed, when it is not the one in use. */
  let adding = $state<SearchEngine | null>(null)
  let key = $state('')
  let busy = $state(false)
  let said = $state<string | null>(null)
  let error = $state<string | null>(null)
  let group = $state<HTMLElement>()

  const picked = $derived(adding ?? info?.engine ?? 'duckduckgo')
  const current = $derived(ENGINES.find((e) => e.id === picked)!)
  const inUse = $derived(ENGINES.find((e) => e.id === info?.engine)?.label ?? 'DuckDuckGo')
  const stored = $derived.by(() => {
    if (picked === 'brave') return { set: !!info?.braveKeySet, hint: info?.braveKeyHint ?? '' }
    if (picked === 'exa') return { set: !!info?.exaKeySet, hint: info?.exaKeyHint ?? '' }
    return { set: false, hint: '' }
  })

  void load()

  async function load() {
    try {
      info = await api.webSearchInfo()
    } catch (e) {
      if (e instanceof VaultError && e.code === 'unknown_command') absent = true
      else error = message(e)
    }
  }

  function message(e: unknown): string {
    return e instanceof Error ? e.message : String(e)
  }

  /** Run one change, with what it said before cleared and one at a time. */
  async function change(run: () => Promise<void>) {
    if (busy) return
    busy = true
    said = null
    error = null
    try {
      await run()
    } catch (e) {
      error = message(e)
    } finally {
      busy = false
    }
  }

  async function pick(engine: SearchEngine) {
    key = ''
    said = null
    error = null
    const ready =
      engine === 'duckduckgo' || (engine === 'brave' ? info?.braveKeySet : info?.exaKeySet)
    if (!ready) {
      adding = engine
      return
    }
    adding = null
    if (engine === info?.engine) return
    await change(() => save({ engine }))
    // A click moves the dot by itself. When the save failed nothing else
    // changed, so nothing would move it back.
    for (const dot of group?.querySelectorAll('input') ?? []) dot.checked = dot.value === picked
  }

  async function save(wanted: Parameters<typeof api.saveWebSearch>[0]) {
    info = await api.saveWebSearch(wanted)
    // What another engine found is not what this one would.
    web.clear()
  }

  async function saveKey() {
    const typed = key.trim()
    const engine = picked
    if (!typed) return
    const wanted = engine === 'brave' ? { engine, braveKey: typed } : { engine, exaKey: typed }
    await change(async () => {
      let answer: string
      try {
        answer = await ask(wanted)
      } catch (e) {
        // Left in the box, to be put right or tried again.
        throw new Error(`${message(e)} The key was not saved.`, { cause: e })
      }
      await save(wanted)
      key = ''
      adding = null
      said = `${answer} Searches go to it now.`
    })
  }

  /** Make one search as `wanted` would have it, keeping nothing. A refusal is
   *  the error shown. */
  async function ask(wanted: Parameters<typeof api.checkWebSearch>[0]): Promise<string> {
    const { label } = current
    return (await api.checkWebSearch(wanted)) > 0
      ? `${label} answered.`
      : `${label} answered, but found nothing for a word it should know.`
  }

  /** Try the engine on show, by name: another device may have chosen another
   *  since, which reading the choice again then shows. */
  async function checkStored() {
    said = await ask({ engine: picked })
    info = await api.webSearchInfo()
  }

  async function removeKey() {
    const engine = picked
    await change(async () => {
      await save(engine === 'brave' ? { braveKey: '' } : { exaKey: '' })
      adding = null
      said = 'Key removed.'
    })
  }
</script>

{#if !absent}
  <section aria-labelledby="se-title">
    <span class="eyebrow" id="se-title">Search engine</span>
    <p class="hint">
      Who answers a web search: the assistant's, the library's when a shelf's own catalogue has
      nothing, and the one a meeting's brief makes. Saved as you choose.
    </p>

    <div class="engines" role="radiogroup" aria-labelledby="se-title" bind:this={group}>
      {#each ENGINES as engine (engine.id)}
        <label class="check-row">
          <input
            type="radio"
            name="search-engine"
            value={engine.id}
            checked={picked === engine.id}
            disabled={busy || !info}
            onchange={() => void pick(engine.id)}
          />
          <span>
            <b>{engine.label}</b>
            <small>{engine.about}</small>
          </span>
        </label>
      {/each}
    </div>

    {#if current.keys}
      {@const keys = current.keys}
      <div class="key">
        {#if stored.set}
          <div class="stored">
            <span>
              <Icon name="lock" size={14} />
              A key is set{stored.hint ? `, ending …${stored.hint}` : ''}.
            </span>
            <button
              class="btn btn-sm btn-outline"
              disabled={busy}
              onclick={() => void change(checkStored)}
            >
              {busy ? 'Checking…' : 'Check it works'}
            </button>
            <button
              class="btn btn-sm btn-ghost-danger"
              disabled={busy}
              onclick={() => void removeKey()}
            >
              Remove key
            </button>
          </div>
        {:else}
          <div>
            <button class="link" onclick={() => void openExternal(keys.url)}>
              Get a key at {keys.site}
              <Icon name="link" size={13} />
            </button>
          </div>
        {/if}
        <form
          onsubmit={(e) => {
            e.preventDefault()
            void saveKey()
          }}
        >
          <input
            class="field"
            type="password"
            bind:value={key}
            aria-label={stored.set ? `A new key for ${current.label}` : `Key for ${current.label}`}
            placeholder={stored.set ? 'Paste a key to replace it' : 'Paste the key'}
            spellcheck="false"
            autocomplete="new-password"
          />
          <button class="btn btn-sm btn-outline" type="submit" disabled={busy || !key.trim()}>
            {busy ? 'Checking…' : 'Save key'}
          </button>
        </form>
        <p class="hint">
          {#if adding}
            {inUse} answers until you save a key.
          {:else}
            Searches go to {current.label} under your account with them. If it cannot answer, DuckDuckGo
            is asked instead, and the assistant tells you.
          {/if}
        </p>
      </div>
    {/if}

    {#if said}<p class="hint" role="status">{said}</p>{/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
  </section>
{/if}

<style>
  section,
  .engines,
  .key {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  /* Under the choice it belongs to, and in line with its words. */
  .key {
    padding: var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg-sunken);
  }
  .stored,
  form {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
    min-width: 0;
    font-size: var(--text-sm);
  }
  .stored span {
    display: flex;
    flex: 1 1 12rem;
    align-items: center;
    gap: var(--sp-2);
    min-width: 0;
  }
  form input {
    flex: 1 1 12rem;
    min-width: 0;
  }
  .btn {
    flex: none;
  }
  .link {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
    color: var(--accent);
    font-size: var(--text-sm);
    font-weight: 550;
    text-align: start;
  }
  .link:hover {
    text-decoration: underline;
  }
  .hint {
    margin: 0;
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    color: var(--fg-subtle);
    overflow-wrap: anywhere;
  }
</style>

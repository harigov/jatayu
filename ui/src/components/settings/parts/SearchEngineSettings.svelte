<script lang="ts">
  // Which engine searches the web, and the keys two of them want.
  //
  // Each change is saved as it is made: a key is typed into a box that must be emptied the moment it is kept, and
  // the choice of an engine means nothing until its key is in. Picking an
  // engine that has its key switches to it; picking one that has none opens
  // the box for it and changes nothing until the key is saved. A key is saved
  // once it has answered a search, so that a wrong one never takes the place
  // of one that works.
  //
  // Not the assistant's alone: the library looks things up, and a meeting's
  // brief does, whether or not there is an assistant or it may use the web.

  import { api } from '../../../lib/api'
  import { openExternal } from '../../../lib/shell/open-external'
  import { VaultError, type SearchEngine, type WebSearchInfo } from '../../../lib/types'
  import { web } from '../../../lib/library/websearch'
  import PickRow from '../PickRow.svelte'
  import SecretRow from '../SecretRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'

  interface About {
    id: SearchEngine
    label: string
    hint: string
    more: string
    /** For an engine that wants a key: where one comes from, the field a
     *  change carries it in, and what the server says of the one it holds. */
    keys?: {
      url: string
      site: string
      change: 'braveKey' | 'exaKey'
      isSet: (info: WebSearchInfo) => boolean
      hint: (info: WebSearchInfo) => string
    }
  }

  const ENGINES: About[] = [
    {
      id: 'duckduckgo',
      label: 'DuckDuckGo',
      hint: 'No key needed. Sometimes turns searches away.',
      more:
        'It has no search service for apps, so it sometimes takes Jatayu for a robot and refuses ' +
        'searches, for hours or longer.',
    },
    {
      id: 'brave',
      label: 'Brave Search',
      hint: 'Your own key. About 1,000 free searches a month; needs a payment card.',
      more: 'Brave says it keeps searches for up to 90 days and does not train on them.',
      keys: {
        url: 'https://api-dashboard.search.brave.com/',
        site: 'api-dashboard.search.brave.com',
        change: 'braveKey',
        isSet: (info) => info.braveKeySet,
        hint: (info) => info.braveKeyHint,
      },
    },
    {
      id: 'exa',
      label: 'Exa',
      hint: 'Your own key. About 1,400 free searches a month. Trains on what you search for.',
      more: 'Signing up needs no payment card. Exa uses what you search for to train its models.',
      keys: {
        url: 'https://dashboard.exa.ai/',
        site: 'dashboard.exa.ai',
        change: 'exaKey',
        isSet: (info) => info.exaKeySet,
        hint: (info) => info.exaKeyHint,
      },
    },
  ]

  let info = $state<WebSearchInfo | null>(null)
  /** An older server has no choice to offer, and is searched the one way. */
  let absent = $state(false)
  /** The engine whose key is being typed, when it is not the one in use. */
  let adding = $state<SearchEngine | null>(null)
  let busy = $state(false)
  let said = $state<string | null>(null)
  let error = $state<string | null>(null)

  const picked = $derived(adding ?? info?.engine ?? 'duckduckgo')
  const current = $derived(ENGINES.find((e) => e.id === picked)!)
  const inUse = $derived(ENGINES.find((e) => e.id === info?.engine)?.label ?? 'DuckDuckGo')
  const stored = $derived({
    set: !!(info && current.keys?.isSet(info)),
    hint: (info && current.keys?.hint(info)) || '',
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
    said = null
    error = null
    const keys = ENGINES.find((e) => e.id === engine)?.keys
    const ready = !keys || (!!info && keys.isSet(info))
    if (!ready) {
      adding = engine
      return
    }
    adding = null
    if (engine === info?.engine) return
    await change(() => save({ engine }))
  }

  async function save(wanted: Parameters<typeof api.saveWebSearch>[0]) {
    info = await api.saveWebSearch(wanted)
    // What another engine found is not what this one would.
    web.clear()
  }

  /** Keep a key once it has answered a search. Answers whether it was kept. */
  async function saveKey(typed: string): Promise<boolean> {
    const engine = picked
    const { keys } = current
    if (!keys) return false
    const wanted = { engine, [keys.change]: typed }
    let kept = false
    await change(async () => {
      let answer: string
      try {
        answer = await ask(wanted)
      } catch (e) {
        // Left in the box, to be put right or tried again.
        throw new Error(`${message(e)} The key was not saved.`, { cause: e })
      }
      await save(wanted)
      kept = true
      adding = null
      said = `${answer} Searches go to it now.`
    })
    return kept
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
    const { keys } = current
    if (!keys) return
    await change(async () => {
      await save({ [keys.change]: '' })
      adding = null
      said = 'Key removed.'
    })
  }
</script>

{#if absent}
  <p class="hint">
    The computer that holds your vault runs an older Jatayu, which searches with DuckDuckGo.
  </p>
{:else}
  <SettingsSection
    title="Search engine"
    info="Who answers a web search: the assistant's, the Library's when a shelf's own catalogue has nothing, and the one a meeting brief makes."
  >
    <div role="radiogroup" aria-label="Search engine" class="set-rows">
      {#each ENGINES as engine (engine.id)}
        <PickRow
          group="search-engine"
          label={engine.label}
          hint={engine.hint}
          info={engine.more}
          picked={picked === engine.id}
          disabled={busy || !info}
          onpick={() => pick(engine.id)}
        />
      {/each}
    </div>
    {#if current.keys}
      {@const keys = current.keys}
      {#key current.id}
        <SecretRow
          label="{current.label} key"
          hint={adding
            ? `${inUse} answers until you save a key.`
            : 'If it cannot answer, DuckDuckGo is asked instead, and the assistant tells you.'}
          stored={stored.set}
          storedNote={stored.hint ? `Ends in ${stored.hint}` : null}
          link={{ label: `Get a key at ${keys.site}`, onclick: () => openExternal(keys.url) }}
          placeholder="Paste the key"
          disabled={busy}
          onsave={saveKey}
          onremove={removeKey}
        />
      {/key}
      {#if stored.set}
        <div class="set-pad set-buttons">
          <button
            class="btn btn-sm btn-outline"
            disabled={busy}
            onclick={() => void change(checkStored)}
          >
            {busy ? 'Checking…' : 'Check it works'}
          </button>
        </div>
      {/if}
    {/if}
    {#if said}<p class="set-pad" role="status">{said}</p>{/if}
    {#if error}<p class="set-pad set-problem" role="alert">{error}</p>{/if}
  </SettingsSection>
{/if}

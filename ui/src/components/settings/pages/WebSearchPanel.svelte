<script lang="ts">
  // Settings → Web search: which engine answers, what the assistant may do on
  // the web, and the websites it can search by name in your own browser.
  //
  // The engine is everybody's -- the Library and a meeting's brief search with
  // it too -- so it is here with or without an assistant; the other two tabs
  // are the assistant's. Everything saves as it is changed. The safe websites
  // have commands of their own, because "Always allow" on a card in the chat
  // adds to them while this page is open: what is drawn is what the store last
  // heard the backend say.

  import {
    BUILT_IN_SEARCH_SITES,
    MAX_SEARCH_SITES,
    SEARCH_QUERY,
    listedNames,
    searchSiteProblem,
  } from '../../../lib/assistant/agent'
  import { agent } from '../../../lib/assistant/agent.svelte'
  import { settingsParts } from '../../../lib/settings/settings-map'
  import { settingsPartShown } from '../../../lib/settings/settings-shown'
  import { takesPart } from '../../../lib/settings/settings-part.svelte'
  import { app } from '../../../lib/state.svelte'
  import { shownTab } from '../../../lib/ui/subtabs'
  import type { SearchSite } from '../../../lib/types'
  import Loading from '../../ui/Loading.svelte'
  import SearchEngineSettings from '../parts/SearchEngineSettings.svelte'
  import SubTabs from '../../ui/SubTabs.svelte'
  import AssistantOff from '../AssistantOff.svelte'
  import LinkRow from '../LinkRow.svelte'
  import ListEditor from '../ListEditor.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'

  if (agent.supported) void agent.load()
  const settings = $derived(agent.settings)

  const tabs = $derived(settingsParts('web').filter((p) => settingsPartShown('web', p.id)))
  let picked = $state('engine')
  takesPart(
    settingsParts('web').map((p) => p.id),
    (id) => (picked = id),
  )
  const sub = $derived(shownTab(tabs, picked))

  // ── Safe websites ──────────────────────────────────────────────────────

  let busy = $state(false)

  /** Run one change to the list; what was wrong, or null. */
  async function changeSites(run: () => Promise<void>): Promise<string | null> {
    if (busy) return null
    busy = true
    try {
      await run()
      return null
    } catch (e) {
      // The backend's own sentence: "is not a website's address".
      return e instanceof Error ? e.message : String(e)
    } finally {
      busy = false
    }
  }
  let removeProblem = $state<string | null>(null)

  // ── Site shortcuts ─────────────────────────────────────────────────────

  const own = $derived(settings?.searchSites ?? [])
  let form = $state<SearchSite>({ name: '', url: '' })
  /** Which one is being changed, or null while one is being added. */
  let editing = $state<number | null>(null)
  let problem = $state<string | null>(null)

  async function saveSite(e: Event) {
    e.preventDefault()
    const site = { name: form.name.trim(), url: form.url.trim() }
    const at = editing ?? own.length
    const next = own.map((s) => ({ ...s }))
    next[at] = site
    // Checked last in the list, so that a name taken is said of this one.
    const others = next.filter((_, i) => i !== at)
    problem =
      !site.name && !site.url
        ? 'Give it a name and an address.'
        : searchSiteProblem([...others, site], others.length)
    if (problem) return
    if (await agent.change({ searchSites: next })) clearForm()
  }
  function clearForm() {
    form = { name: '', url: '' }
    editing = null
    problem = null
  }
  function edit(at: number) {
    const site = own[at]
    if (!site) return
    form = { ...site }
    editing = at
    problem = null
  }
  function remove(at: number) {
    // The form is another site's unless it is this one's being changed.
    if (editing === at) clearForm()
    else if (editing !== null && editing > at) editing -= 1
    void agent.change({ searchSites: own.filter((_, i) => i !== at).map((s) => ({ ...s })) })
  }
</script>

{#if tabs.length > 1}
  <SubTabs {tabs} bind:value={() => sub, (v: string) => (picked = v)} label="Web search sections" />
{/if}

{#if sub === 'engine'}
  <SearchEngineSettings />
{:else if !settings}
  <Loading />
{:else if sub === 'access'}
  <AssistantOff />
  <SettingsSection title="The web">
    <SwitchRow
      label="Let the assistant use the web"
      hint="Searches, addresses, places and meeting attendees' names leave this computer."
      info="A search, with attendees' names when preparing a meeting, goes to your search engine, a page's address to that site, a forecast's place to Open-Meteo, and places and routes to OpenStreetMap and Transitous."
      checked={settings.web}
      onchange={(web: boolean) => agent.change({ web })}
    />
    {#if settings.web}
      {#if app.can('driveBrowser')}
        <SwitchRow
          child
          label="Let the assistant use a browser"
          hint="For sites that need a click or a form. It asks before typing anything."
          info="It works in a private copy of Chrome or Chromium that is signed in to nothing, is thrown away afterwards, and cannot reach this computer or your network. It never types passwords, codes or card details."
          checked={settings.browser ?? false}
          onchange={(browser: boolean) => agent.change({ browser })}
        />
      {/if}
      <SwitchRow
        child
        label="Ask before opening an address the assistant made up"
        hint="Off, a page it read could steer it into sending something out in an address."
        info="Searches never ask, nor do pages you or a search pointed it to. An address it put together itself does, when it carries what could be data or comes after reading mail or a page. Unattended work always stops there."
        checked={settings.confirmWeb ?? true}
        onchange={(confirmWeb: boolean) => agent.change({ confirmWeb })}
      />
    {/if}
  </SettingsSection>
  {#if settings.web}
    <SettingsSection
      title="Safe websites"
      note="Pages here, and on the sites under them, open without asking."
      info="“Always allow” on a question from the assistant adds a site here too. An address that seems to carry data still asks, after the assistant has read somebody else's words."
    >
      <ListEditor
        label="Safe websites"
        items={settings.safeSites ?? []}
        key={(site: string) => site}
        name={(site: string) => site}
        empty="None yet."
        placeholder="example.com"
        {busy}
        onadd={(site: string) => changeSites(() => agent.trustSite(site))}
        onremove={async (site: string) =>
          (removeProblem = await changeSites(() => agent.untrustSite(site)))}
      />
      {#if removeProblem}
        <p class="set-pad set-problem" role="alert">{removeProblem}</p>
      {/if}
    </SettingsSection>
  {/if}
{:else}
  <AssistantOff />
  <SettingsSection
    title="Site shortcuts"
    note="“Search Amazon for headphones” opens Amazon's results in your browser."
    info="It already knows {listedNames(
      BUILT_IN_SEARCH_SITES,
    )}. Add your own, or one with the same name to replace it: an Amazon for amazon.in, say."
  >
    {#if !(settings.desktop ?? true)}
      <LinkRow
        label="These do nothing yet"
        hint="“Let it act on this computer” is off, under Assistant."
        tab="assistant"
        part="computer"
      />
    {/if}
    {#if own.length > 0}
      <ul class="set-list" aria-label="Site shortcuts">
        {#each own as site, at (site.name)}
          <li>
            <span class="set-item">
              {site.name}
              <small class="address">{site.url}</small>
            </span>
            <button class="btn btn-sm" aria-label="Edit {site.name}" onclick={() => edit(at)}>
              Edit
            </button>
            <button
              class="btn btn-sm btn-ghost-danger"
              aria-label="Remove {site.name}"
              onclick={() => remove(at)}>Remove</button
            >
          </li>
        {/each}
      </ul>
    {:else}
      <p class="set-pad set-empty">None of your own yet.</p>
    {/if}
    {#if own.length < MAX_SEARCH_SITES || editing !== null}
      <form class="set-pad form" onsubmit={saveSite}>
        <input class="field name" aria-label="Name" placeholder="Amazon" bind:value={form.name} />
        <input
          class="field"
          aria-label="Address, with {SEARCH_QUERY} where the words go"
          placeholder="https://www.amazon.in/s?k={SEARCH_QUERY}"
          inputmode="url"
          autocapitalize="off"
          autocomplete="off"
          spellcheck="false"
          bind:value={form.url}
        />
        <span class="set-buttons">
          <button class="btn btn-outline" type="submit" disabled={!form.name && !form.url}>
            {editing === null ? 'Add' : 'Save'}
          </button>
          {#if editing !== null}
            <button class="btn" type="button" onclick={clearForm}>Cancel</button>
          {/if}
        </span>
        {#if problem}<p class="set-problem" role="alert">{problem}</p>{/if}
      </form>
    {/if}
  </SettingsSection>
{/if}

<style>
  .address {
    display: block;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  .form {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
  .form .field {
    flex: 1 1 14rem;
  }
  .form .name {
    flex: 1 1 8rem;
  }
  .form .set-problem {
    flex-basis: 100%;
    margin: 0;
  }
</style>

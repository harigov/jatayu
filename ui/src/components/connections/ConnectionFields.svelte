<script lang="ts">
  // How a connection reaches its server and signs in: the URL or the command,
  // the kind of sign-in, and every secret that goes with them.
  //
  // One set of fields for two places -- the "add" form and an existing
  // connection's detail -- because they are the same fields and a connection
  // that can be added one way and not edited the same way is a trap. The only
  // difference is what is already stored: an existing connection tells which
  // secrets are set (`set`), and then a field is "Set. Type to replace" and
  // never shows a value, since a value is never read back.
  //
  // Drawn as rows of the parent's card, so it wraps nothing round them.
  //
  // The parent owns `transport`, `auth` and `secrets`, all bound: this edits
  // them in place. Names (headers, variables) go in the transport and values
  // in `secrets`, because the two are stored apart and only the names may
  // ever be read again.

  import { untrack } from 'svelte'
  import {
    editedAddress,
    editedArgs,
    fillAddress,
    fillArgs,
    hasGap,
    isBlank,
    joinArgs,
    movedTo,
    splitArgs,
  } from '../../lib/connections/connections'
  import { connections } from '../../lib/connections/connections.svelte'
  import { app } from '../../lib/state.svelte'
  import type {
    ConnectionAuth,
    ConnectionPreset,
    ConnectionPresetNeed,
    ConnectionSecretsPatch,
    ConnectionSecretsSet,
    ConnectionTransport,
  } from '../../lib/types'
  import Advanced from '../settings/Advanced.svelte'
  import ChoiceRow from '../settings/ChoiceRow.svelte'
  import CopyRow from '../settings/CopyRow.svelte'
  import SecretRow from '../settings/SecretRow.svelte'
  import SettingRow from '../settings/SettingRow.svelte'
  import TextRow from '../settings/TextRow.svelte'

  let {
    transport = $bindable(),
    auth = $bindable(),
    secrets = $bindable(),
    set = null,
    preset = null,
    fixedAddress = false,
    onremovesecret,
  }: {
    transport: ConnectionTransport
    auth: ConnectionAuth
    secrets: ConnectionSecretsPatch
    /** Which secrets are stored already, for an existing connection. */
    set?: ConnectionSecretsSet | null
    /** What is being added, for what it asks for and what it fills in. */
    preset?: ConnectionPreset | null
    /** Where it points and how it signs in can't be changed from here. */
    fixedAddress?: boolean
    /** Remove one stored secret at once (an existing connection only). */
    onremovesecret?: (patch: ConnectionSecretsPatch) => void
  } = $props()

  const uid = $props.id()

  // What a program is started with is part of what it runs, so its command and
  // variables go together.
  const fixedProgram = $derived(transport.type === 'stdio' && !app.mayAddPrograms)

  // ── Needs the preset names ──────────────────────────────────────────

  const needs = $derived(preset?.needs ?? [])
  /** A service whose address and sign-in are known: they are folded away,
   *  and only what has to come from the person is in the open. */
  const known = $derived(!!preset && !isBlank(preset))
  const clientIdNeed = $derived(needs.find((n) => n.kind === 'clientId') ?? null)
  const clientSecretNeed = $derived(needs.find((n) => n.kind === 'clientSecret') ?? null)
  const tokenNeed = $derived(needs.find((n) => n.kind === 'token') ?? null)
  /** The header or variable ones are drawn with the named values below. */
  const namedNeeds = $derived(
    needs.filter((n) => (n.kind === 'header' || n.kind === 'env') && !!n.name),
  )
  const needNames = $derived(namedNeeds.map((n) => n.name as string))

  // ── The gaps ────────────────────────────────────────────────────────

  const places = $derived(preset?.places ?? [])
  const gaps = $derived(needs.filter((n) => n.kind === 'address' && !!n.name))
  /** Which of the places, by its address as the catalogue has it. */
  let place = $state(untrack(() => (transport.type === 'http' ? transport.url : '')))
  const firstArgs = untrack(() => (transport.type === 'stdio' ? [...transport.args] : []))
  // The address, and the arguments, before their gaps are filled. What is
  // changed in them by hand is changed here too, so that it is still there
  // when a gap is typed in or another place chosen afterwards.
  let addressTemplate = $state(untrack(() => place))
  let argsTemplate = $state(untrack(() => firstArgs))
  let typed = $state<Record<string, string>>({})

  function choosePlace(url: string) {
    addressTemplate = movedTo(url, place, addressTemplate)
    place = url
    setUrl(fillAddress(addressTemplate, typed))
  }
  function setGap(need: ConnectionPresetNeed, text: string) {
    const name = need.name as string
    typed[name] = text
    // One written over by hand starts again from the catalogue's.
    if (transport.type === 'http') {
      if (!hasGap(addressTemplate, name)) addressTemplate = place
      setUrl(fillAddress(addressTemplate, typed))
    } else {
      if (!argsTemplate.some((arg) => hasGap(arg, name))) argsTemplate = firstArgs
      setArgs(joinArgs(fillArgs(argsTemplate, typed)))
    }
  }
  function editUrl(url: string) {
    const now = editedAddress({ template: addressTemplate, typed }, url)
    addressTemplate = now.template
    typed = now.typed
    setUrl(url)
  }
  function editArgs(text: string) {
    const now = editedArgs({ template: argsTemplate, typed }, splitArgs(text))
    argsTemplate = now.template
    typed = now.typed
    setArgs(text)
  }

  /** The service was told the one address to come back to. As it was when this
   *  was opened: a port being typed moves nothing under the cursor. */
  const toldPort = untrack(() => auth.type === 'oAuth' && !!auth.redirectPort)
  const ownApp = $derived(!!clientIdNeed || (auth.type === 'oAuth' && !!auth.clientId))
  /** Worth showing only to somebody who has to write it down there. */
  const comesBackTo = $derived(
    toldPort || ownApp ? connections.returnAddress(transport, auth) : null,
  )
  /** One that signs in like any other once somebody has allowed that address:
   *  it is said in the open. */
  const allowFirst = $derived(known && !clientIdNeed && toldPort)
  /** What an app made there has to be allowed, when it has to be told. */
  const permissions = $derived(clientIdNeed && auth.type === 'oAuth' ? auth.scopes : [])

  // ── The transport ───────────────────────────────────────────────────

  // Typed text kept apart from what it parses to: re-joining the arguments
  // as they are typed would eat a trailing space the moment it was typed.
  let argsText = $state(untrack(() => (transport.type === 'stdio' ? joinArgs(transport.args) : '')))
  let scopesText = $state(untrack(() => (auth.type === 'oAuth' ? auth.scopes.join(' ') : '')))
  let portText = $state(
    untrack(() => (auth.type === 'oAuth' && auth.redirectPort ? String(auth.redirectPort) : '')),
  )

  function setUrl(url: string) {
    if (transport.type === 'http') transport.url = url
  }
  function setCommand(command: string) {
    if (transport.type === 'stdio') transport.command = command
  }
  function setArgs(text: string) {
    argsText = text
    if (transport.type === 'stdio') transport.args = splitArgs(text)
  }
  function setCwd(cwd: string) {
    if (transport.type === 'stdio') transport.cwd = cwd.trim() === '' ? null : cwd
  }

  // ── The sign-in ─────────────────────────────────────────────────────

  const SIGN_INS: { value: ConnectionAuth['type']; label: string }[] = [
    { value: 'none', label: 'None' },
    { value: 'bearer', label: 'Token' },
    { value: 'oAuth', label: 'OAuth (sign in with a browser)' },
  ]

  function chooseSignIn(type: string) {
    if (type === 'oAuth') {
      auth = { type: 'oAuth', clientId: null, scopes: [], redirectPort: null }
      scopesText = ''
      portText = ''
    } else if (type === 'bearer') {
      auth = { type: 'bearer' }
    } else {
      auth = { type: 'none' }
    }
  }
  function setClientId(id: string) {
    if (auth.type === 'oAuth') auth.clientId = id.trim() === '' ? null : id.trim()
  }
  function setScopes(text: string) {
    scopesText = text
    if (auth.type === 'oAuth') auth.scopes = text.split(/[\s,]+/).filter(Boolean)
  }
  function setPort(text: string) {
    portText = text
    if (auth.type !== 'oAuth') return
    const n = Number.parseInt(text, 10)
    auth.redirectPort = Number.isFinite(n) && n > 0 && n < 65536 ? n : null
  }

  /** Open from the start when something in it was filled in by the person. */
  const oauthOpen = untrack(
    () =>
      !known && auth.type === 'oAuth' && (!!auth.clientId || auth.scopes.length > 0 || !!portText),
  )

  /** What the preset says of a secret it asks for, marked when it must be given. */
  function needHint(need: ConnectionPresetNeed | null): string | null {
    if (!need) return null
    return need.optional && need.kind !== 'address' ? need.help : `Required. ${need.help}`
  }

  // ── Headers or variables ────────────────────────────────────────────

  /** One typed row: `saved` rows are the names the connection already has,
   *  whose name cannot be edited, only its value replaced or the row removed. */
  type Row = { key: number; name: string; value: string; saved: boolean }

  const http = $derived(transport.type === 'http')
  let nextKey = 0

  function namesNow(): string[] {
    return transport.type === 'http' ? transport.headers : transport.env
  }
  function storedNames(): string[] {
    return (transport.type === 'http' ? set?.headers : set?.env) ?? []
  }
  function valuesNow(): Record<string, string> {
    return (transport.type === 'http' ? secrets.headers : secrets.env) ?? {}
  }

  let rows = $state<Row[]>(
    untrack(() =>
      namesNow()
        .filter((n) => !needNames.includes(n))
        .map((name) => ({ key: nextKey++, name, value: '', saved: storedNames().includes(name) })),
    ),
  )
  // Both boxes are opened once, by what was already filled in: tied to what is
  // being typed, emptying the last field would close the box under the cursor.
  const rowsOpen = untrack(() => rows.length > 0)
  const cwdOpen = untrack(() => transport.type === 'stdio' && !!transport.cwd)
  /** Saved names taken out of the list, to be emptied when the patch is sent. */
  let removed = $state<string[]>([])

  /** Write the rows back into the transport's names and the secrets' values,
   *  leaving alone whatever the preset's own needs wrote there. */
  function sync() {
    const fixedNames = namesNow().filter((n) => needNames.includes(n))
    const fixedValues = Object.fromEntries(
      Object.entries(valuesNow()).filter(([n]) => needNames.includes(n)),
    )
    const typed = rows.filter((r) => r.name.trim() !== '')
    const names = [...fixedNames, ...typed.map((r) => r.name.trim())]
    const values: Record<string, string> = { ...fixedValues }
    for (const r of typed) if (r.value !== '') values[r.name.trim()] = r.value
    for (const n of removed) if (!(n in values)) values[n] = ''
    if (transport.type === 'http') {
      transport.headers = names
      secrets.headers = values
    } else {
      transport.env = names
      secrets.env = values
    }
  }

  function addRow() {
    rows.push({ key: nextKey++, name: '', value: '', saved: false })
  }
  function removeRow(row: Row) {
    rows = rows.filter((r) => r.key !== row.key)
    if (row.saved) removed.push(row.name)
    sync()
  }

  /** A needed header or variable: its value, and its name kept in the list
   *  only while there is a value to send under it. */
  function setNeed(need: ConnectionPresetNeed, value: string) {
    const name = need.name as string
    const stored = storedNames().includes(name)
    const names = namesNow().filter((n) => n !== name)
    if (value !== '' || stored) names.push(name)
    const values = { ...valuesNow() }
    if (value === '') delete values[name]
    else values[name] = value
    if (transport.type === 'http') {
      transport.headers = names
      secrets.headers = values
    } else {
      transport.env = names
      secrets.env = values
    }
  }
  function needValue(need: ConnectionPresetNeed): string {
    return valuesNow()[need.name as string] ?? ''
  }
  function needStored(need: ConnectionPresetNeed): boolean {
    return storedNames().includes(need.name as string)
  }
</script>

{#snippet clientId()}
  <TextRow
    label={clientIdNeed?.label ?? 'Client ID (optional)'}
    hint={needHint(clientIdNeed) ?? 'Leave empty if the service sets this up itself.'}
    value={auth.type === 'oAuth' ? (auth.clientId ?? '') : ''}
    oninput={setClientId}
  />
{/snippet}

{#snippet clientSecret()}
  <SecretRow
    label={clientSecretNeed?.label ?? 'Client secret (optional)'}
    hint={needHint(clientSecretNeed)}
    stored={!!set?.clientSecret}
    value={secrets.clientSecret ?? ''}
    oninput={(k: string) => (secrets.clientSecret = k)}
    onremove={onremovesecret ? () => onremovesecret({ clientSecret: '' }) : undefined}
  />
{/snippet}

{#snippet serverAddress()}
  <TextRow
    label="Server address"
    type="url"
    value={transport.type === 'http' ? transport.url : ''}
    disabled={fixedAddress}
    placeholder="https://mcp.example.com/mcp"
    oninput={editUrl}
  />
{/snippet}

<!-- What will run is always in the open. -->
{#snippet program()}
  <TextRow
    label="Command"
    value={transport.type === 'stdio' ? transport.command : ''}
    disabled={fixedProgram}
    placeholder="npx"
    oninput={setCommand}
  />
  <TextRow
    label="Arguments"
    hint="Separated by spaces; put quotes around one that contains a space."
    value={argsText}
    disabled={fixedProgram}
    placeholder="-y some-mcp-server@latest"
    oninput={editArgs}
  />
{/snippet}

{#snippet signInKind()}
  <ChoiceRow
    label="Sign-in"
    value={auth.type}
    options={SIGN_INS}
    disabled={fixedAddress}
    onchange={chooseSignIn}
  />
{/snippet}

{#snippet comesBack()}
  {#if comesBackTo}
    <CopyRow
      label="Return address"
      hint={ownApp
        ? 'Add this to your app there, as its redirect URL.'
        : 'Have this allowed there first.'}
      value={comesBackTo}
    />
  {/if}
  {#if permissions.length > 0}
    <CopyRow
      label="Permissions"
      hint="Allow these in your app there."
      value={permissions.join(', ')}
    />
  {/if}
{/snippet}

{#if transport.type === 'http'}
  {#if places.length > 0}
    <ChoiceRow
      label="Where your account is"
      value={place}
      options={places.map((p) => ({ value: p.url, label: p.label }))}
      disabled={fixedAddress}
      onchange={choosePlace}
    />
  {/if}
{/if}
{#each gaps as need (need.name)}
  <TextRow
    label={need.label}
    hint={needHint(need)}
    value={typed[need.name as string] ?? ''}
    disabled={http ? fixedAddress : fixedProgram}
    autocapitalize="none"
    oninput={(text: string) => setGap(need, text)}
  />
{/each}
{#if !known}
  {#if http}{@render serverAddress()}{:else}{@render program()}{/if}
{/if}

<!-- A program on this computer has no browser to sign in with: it is given
     what it needs as variables, below. -->
{#if http}
  {#if !known}{@render signInKind()}{/if}

  {#if auth.type === 'bearer'}
    <SecretRow
      label={tokenNeed?.label ?? 'Token'}
      hint={needHint(tokenNeed)}
      stored={!!set?.bearer}
      value={secrets.bearer ?? ''}
      oninput={(k: string) => (secrets.bearer = k)}
      onremove={onremovesecret ? () => onremovesecret({ bearer: '' }) : undefined}
    />
  {:else if auth.type === 'oAuth'}
    <!-- What a service cannot do without is asked for in the open. -->
    {#if clientIdNeed && !clientIdNeed.optional}
      {@render comesBack()}
      {@render clientId()}
    {:else if allowFirst}
      {@render comesBack()}
    {/if}
    {#if clientSecretNeed && !clientSecretNeed.optional}{@render clientSecret()}{/if}
  {/if}
{/if}

{#each namedNeeds as need (need.kind + ':' + need.name)}
  <SecretRow
    label={need.label}
    hint={needHint(need)}
    stored={needStored(need)}
    disabled={fixedProgram}
    plain={need.plain}
    value={needValue(need)}
    oninput={(v: string) => setNeed(need, v)}
  />
{/each}
{#if known && !http}{@render program()}{/if}

{#if http && (known || auth.type === 'oAuth')}
  <Advanced open={oauthOpen}>
    {#if known}
      {@render serverAddress()}
      {@render signInKind()}
    {/if}
    {#if auth.type === 'oAuth'}{@render oauthExtras()}{/if}
  </Advanced>
{/if}

{#snippet oauthExtras()}
  {#if !clientIdNeed || clientIdNeed.optional}
    {@render clientId()}
    {#if !allowFirst}{@render comesBack()}{/if}
  {/if}
  {#if !clientSecretNeed || clientSecretNeed.optional}{@render clientSecret()}{/if}
  <TextRow
    label="Permissions (optional)"
    hint="Leave empty for the usual permissions."
    value={scopesText}
    placeholder="Separated by spaces"
    oninput={setScopes}
  />
  <SettingRow
    label="Redirect port (optional)"
    hint="If the service asks, use the port you registered with it."
    for="{uid}-port"
  >
    <input
      id="{uid}-port"
      class="field set-number port"
      type="number"
      min="1"
      max="65535"
      value={portText}
      oninput={(e) => setPort(e.currentTarget.value)}
      placeholder="Any"
    />
  </SettingRow>
{/snippet}

{#if !http}
  <Advanced open={cwdOpen}>
    <TextRow
      label="Working folder (optional)"
      value={transport.type === 'stdio' ? (transport.cwd ?? '') : ''}
      placeholder="Where the program starts"
      disabled={fixedProgram}
      oninput={setCwd}
    />
  </Advanced>
{/if}

<Advanced label={http ? 'Headers' : 'Environment variables'} open={rowsOpen}>
  <div class="set-pad named">
    <span>
      {#if http}
        Sent with every request. Values are encrypted and never shown again.
      {:else}
        Given to the program when it starts. Values are encrypted and never shown again.
      {/if}
    </span>
    {#each rows as row (row.key)}
      <div class="kv">
        {#if row.saved}
          <span class="kv-name" title={row.name}>{row.name}</span>
        {:else}
          <input
            class="field mono"
            disabled={fixedProgram}
            aria-label={http ? 'Header name' : 'Variable name'}
            value={row.name}
            oninput={(e) => {
              row.name = e.currentTarget.value
              sync()
            }}
            placeholder={http ? 'X-Api-Key' : 'API_KEY'}
            spellcheck="false"
            autocomplete="off"
          />
        {/if}
        <input
          class="field"
          type="password"
          disabled={fixedProgram}
          aria-label="Value of {row.name || (http ? 'header' : 'variable')}"
          value={row.value}
          oninput={(e) => {
            row.value = e.currentTarget.value
            sync()
          }}
          placeholder={row.saved ? 'Saved. Type to replace.' : 'Value'}
          spellcheck="false"
          autocomplete="off"
        />
        <button
          class="btn btn-sm btn-ghost-danger"
          disabled={fixedProgram}
          onclick={() => removeRow(row)}>Remove</button
        >
      </div>
    {/each}
    <div>
      <button class="btn btn-sm btn-outline" disabled={fixedProgram} onclick={addRow}>
        Add {http ? 'a header' : 'a variable'}
      </button>
    </div>
  </div>
</Advanced>

<style>
  .named {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
  .kv {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-width: 0;
  }
  .kv > .field {
    flex: 1;
    min-width: 0;
  }
  .mono,
  .kv-name {
    font-family: var(--font-mono);
    font-size: var(--text-sm);
  }
  .kv-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg-muted);
  }
  .port {
    width: 6.5rem;
  }
</style>

<script lang="ts">
  // Looking at a vault on another computer.
  //
  // The link is what somebody copied from that machine's settings, or scanned
  // off its screen. It carries three things: where to dial, a one-time code,
  // and the fingerprint of the certificate to pin — so the check that this is
  // the right computer happens before anything secret is sent.
  //
  // The honest limit is stated here rather than discovered on a train: there is
  // no offline mode. A client keeps no copy of the vault, which is the whole
  // point of the arrangement, so it can do nothing at all without a route to
  // the machine that holds it.
  import { app } from '../../lib/state.svelte'
  import { api, hasShell, isMock, mobileShell } from '../../lib/api'
  import type { FoundServer } from '../../lib/types'
  import { foundServerLink } from './setup-helpers'
  import { friendlyDate } from '../../lib/format'
  import { userAgentMac } from '../../lib/platform'
  import { isoDate } from '../../lib/time'
  import { keysLabel } from '../../lib/ui/keys'
  import { isPairingLink, parseEnrollLink } from '../../lib/onboarding/pairing'
  import { LEND_HINT, LEND_LABEL } from '../../lib/settings/lending'
  import Icon from '../ui/Icon.svelte'
  import RecoveryCodeField from '../shell/RecoveryCodeField.svelte'
  import { latest } from '../../lib/store/latest'
  import SettingsSection from '../settings/SettingsSection.svelte'

  /** Drawn in Settings → Devices rather than on the setup screen: a
   *  computer that already has a vault of its own, which the setup screen
   *  is never shown to. Drawn as a section like those beside it there. */
  let { inSettings = false }: { inSettings?: boolean } = $props()

  let link = $state('')
  let busy = $state(false)

  /**
   * Which way in. A personal computer is paired with a code carried in the
   * link; a server holding several people's vaults signs a person in by
   * name, or lets an invited person join. The app cannot tell which it is
   * dialling until it has dialled, and a link to either looks the same, so the
   * two other ways are offered as plain links under the field rather than
   * guessed at. A forgotten password is a fourth, reached from the password
   * field of the first two.
   */
  let way = $state<'pair' | 'login' | 'join' | 'recover'>('pair')
  let user = $state('')
  let password = $state('')
  let repeat = $state('')
  let invite = $state('')
  /** The vault's password, which pairing asks for as well as the code: a
   *  link on its own does not add a vault. Its own field rather than the
   *  sign-in's, so switching between the two ways keeps neither. Not
   *  required here: a vault made without a password asks for none, and the
   *  other computer says so when one is missing. */
  let vaultPassword = $state('')
  /** Their yes to Jatayu on that computer using this one. Off until
   *  they check it. */
  let desk = $state(false)

  /** This is the desktop app, or the mock standing in for it: a phone has no
   *  screen or keys to lend. */
  const computer = (hasShell && !mobileShell) || (isMock && app.can('runPrograms'))

  // Servers found nearby. Asking is a few seconds of looking, so it starts
  // when the screen opens and the list fills in; it never connects by itself.
  const canFind = (hasShell && !mobileShell) || isMock
  let looking = $state(canFind)
  let found = $state<FoundServer[]>([])
  /** The found server picked, and the code shown on that computer for it. */
  let picked = $state<FoundServer | null>(null)
  let code = $state('')
  /** A server found on the local network that was tapped: only a claim (see
   *  `pick`), so it gets a note and the pairing link field, nothing else. */
  let unverified = $state<FoundServer | null>(null)
  let linkInput = $state<HTMLInputElement>()
  let passwordInput = $state<HTMLInputElement>()

  // A phone can read the link off the other computer's screen: the Share
  // pane draws it as a QR code. What the camera read is checked like a
  // pasted link, and a code that is something else is said to be so rather
  // than dropped into the field.
  let scanning = $state(false)
  let scanProblem = $state<string | null>(null)

  async function scan() {
    if (scanning || busy) return
    scanning = true
    scanProblem = null
    try {
      const text = await api.phoneScanCode()
      if (!text) return
      if (!isPairingLink(text)) {
        scanProblem =
          'That isn’t a Jatayu code. On your computer, open Settings → Devices and choose Add a phone or computer.'
        return
      }
      link = text.trim()
      linkChanged()
      if (way === 'pair') passwordInput?.focus()
    } catch (e) {
      scanProblem = e instanceof Error ? e.message : String(e)
    } finally {
      scanning = false
    }
  }

  if (canFind) {
    void api
      .findServers()
      .then((list) => (found = list))
      .catch(() => {})
      .finally(() => (looking = false))
  }

  function pick(server: FoundServer) {
    code = ''
    unverified = null
    if (server.via !== 'tailnet') {
      // Only your own tailnet machines (same Tailscale user, untagged, not
      // shared in) are vouched for; another person's, a tagged server or a
      // shared-in device is treated like the local network.
      // Anybody on the same Wi-Fi can announce a "My Vault" with a certificate
      // of their own, and pinning the fingerprint the probe saw would send the
      // one-time code (or a person's password) to them. Only a link copied
      // from the real computer carries a fingerprint that can be trusted, so
      // nothing is built from the probe: say so and ask for the link.
      picked = null
      link = ''
      way = 'pair'
      unverified = server
      linkInput?.focus()
      return
    }
    if (server.multiUser) {
      // A household server is joined or signed in to, with the fields below.
      picked = null
      link = foundServerLink(server)
      way = 'login'
      password = ''
      repeat = ''
    } else {
      picked = server
      link = ''
      way = 'pair'
    }
  }

  /** What Connect sends: the picked server's link with the typed code, or
   *  whatever was pasted. */
  const pairLink = $derived(picked ? foundServerLink(picked, code) : link.trim())
  const ready = $derived(isPairingLink(link))
  const pairReady = $derived(picked ? code.trim().length > 0 : ready)
  const loginReady = $derived(ready && user.trim().length > 0 && password.length > 0)
  const joinProblem = $derived.by(() => {
    if (password.length > 0 && password.length < 8) return 'Use at least 8 characters.'
    if (repeat && password !== repeat) return 'The two passwords don’t match.'
    return null
  })
  const joinReady = $derived(
    ready && invite.trim().length > 0 && password.length >= 8 && password === repeat,
  )

  /** An invitation link pasted in: it is for joining, and it carries the
   *  code and the name, so the join form is ready without retyping. */
  function linkChanged() {
    picked = null
    unverified = null
    const enroll = parseEnrollLink(link)
    if (!enroll) return
    way = 'join'
    if (enroll.code) invite = enroll.code
    if (enroll.user) user = enroll.user
  }

  function choose(next: 'pair' | 'login' | 'join') {
    way = next
    password = ''
    repeat = ''
    recovery = ''
  }

  // A new password with the recovery code, for somebody who has no paired
  // device to do it from. Offered only when the computer the link names says
  // it takes one, as it stands.
  let canRecover = $state(false)
  let recovery = $state('')
  /** The way it was reached from: there is a name to give on a shared server,
   *  and a one-time code already in the link otherwise. */
  let cameFrom = $state<'pair' | 'login'>('pair')
  let signOutOthers = $state(false)
  /** The link to ask about. A found server's is asked about once a code is
   *  being typed (it takes one only while pairing is open), not per key. */
  const asked = $derived(
    picked ? (code.trim() ? foundServerLink(picked, 'code') : '') : ready ? link.trim() : '',
  )
  const asking = latest()
  $effect(() => {
    const target = asked
    const token = asking.next()
    canRecover = false
    if (!target) return
    void api
      .remoteCanRecover(target)
      .then((can) => {
        if (asking.isCurrent(token)) canRecover = can
      })
      .catch(() => {})
  })

  const recoverReady = $derived(
    (cameFrom === 'login' ? ready && user.trim().length > 0 : pairReady) &&
      recovery.trim().length > 0 &&
      password.length >= 8 &&
      password === repeat,
  )

  function forgot() {
    cameFrom = way === 'login' ? 'login' : 'pair'
    // Where several people share a server, a forgotten password is a reason
    // to start every other device again; on your own computer it rarely is.
    signOutOthers = cameFrom === 'login'
    way = 'recover'
    password = ''
    repeat = ''
    recovery = ''
  }

  async function recover() {
    if (!recoverReady || busy) return
    busy = true
    try {
      await app.recoverRemote(
        cameFrom === 'login' ? link.trim() : pairLink,
        cameFrom === 'login' ? user.trim() : '',
        recovery.trim(),
        password,
        desk,
        signOutOthers,
      )
    } finally {
      password = ''
      repeat = ''
      recovery = ''
      vaultPassword = ''
      busy = false
    }
  }

  async function signIn() {
    if (!loginReady || busy) return
    busy = true
    try {
      await app.connectRemoteLogin(link.trim(), user.trim(), password, desk)
    } finally {
      password = ''
      busy = false
    }
  }

  async function join() {
    if (!joinReady || busy) return
    busy = true
    try {
      await app.enrollRemote(link.trim(), invite.trim(), password, desk)
    } finally {
      password = ''
      repeat = ''
      busy = false
    }
  }

  const known = $derived(app.remotes)

  async function connect() {
    if (!pairReady || busy) return
    busy = true
    try {
      await app.connectRemote(pairLink, vaultPassword, desk)
    } finally {
      vaultPassword = ''
      busy = false
    }
  }

  async function reconnect(id: string) {
    busy = true
    try {
      await app.reconnectRemote(id)
    } finally {
      busy = false
    }
  }
</script>

<!-- `more` is what the way in adds to the words beside the box. -->
{#snippet lend(more: string = '')}
  {#if computer}
    <label class="check-row">
      <input type="checkbox" bind:checked={desk} disabled={busy} />
      <span>
        <b>{LEND_LABEL}</b>
        <small>{LEND_HINT} {more}</small>
      </span>
    </label>
  {/if}
{/snippet}

{#snippet body()}
  {#if inSettings}
    <p class="lead">
      On the other computer, open <strong>Settings → Devices</strong> and choose
      <strong>Add a phone or computer</strong>. Then paste the link it shows here.
    </p>
  {/if}

  {#if known.length > 0}
    <ul class="known">
      {#each known as connection (connection.id)}
        <li>
          <button class="row" onclick={() => reconnect(connection.id)} disabled={busy}>
            <Icon name="monitor" />
            <span class="what">
              <span class="name">{connection.name}</span>
              <!-- `paired` is an instant; friendlyDate wants a day, and given
                   the instant it drew an invalid date and threw, taking the
                   whole list down with it. -->
              <span class="host"
                >{connection.host} · connected {friendlyDate(
                  isoDate(new Date(connection.paired)),
                )}</span
              >
            </span>
          </button>
          <button
            class="forget"
            onclick={() => app.forgetRemote(connection.id)}
            disabled={busy}
            title="Remove this computer. You’ll need a new link to connect again.">Remove</button
          >
          {#if computer}
            <label class="check-row lending">
              <input
                type="checkbox"
                checked={connection.lendsDesk === true}
                onchange={(e) => app.setLendsDesk(connection.id, e.currentTarget.checked)}
              />
              <span>{LEND_LABEL}</span>
            </label>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}

  {#if canFind && (looking || found.length > 0)}
    <div class="nearby">
      <span class="eyebrow">Found nearby</span>
      {#if looking}
        <p class="lead">Looking nearby…</p>
      {/if}
      {#each found as server (server.fingerprint + server.host)}
        <button
          class="row"
          class:picked={(picked ?? unverified)?.host === server.host}
          onclick={() => pick(server)}
          disabled={busy}
        >
          <Icon name="monitor" />
          <span class="what">
            <span class="name">{server.name}</span>
            <span class="host"
              ><span class="addr">{server.host}</span> · {server.via === 'tailnet'
                ? 'yours, on Tailscale'
                : server.via === 'tailnet-other'
                  ? 'somebody else’s, on Tailscale'
                  : 'on this network'}</span
            >
            {#if server.multiUser || server.locked}
              <span class="badges">
                {[server.multiUser ? 'Shared server' : '', server.locked ? 'Locked' : '']
                  .filter(Boolean)
                  .join(' · ')}
              </span>
            {/if}
          </span>
        </button>
      {/each}
    </div>
  {/if}

  {#if unverified}
    <p class="lead" role="status">
      <strong>{unverified.name}</strong> is on this network, but anyone here could pretend to be it.
      To be sure, copy the link from that computer itself:
      <strong>Settings → Devices → Add a phone or computer</strong>. Then {mobileShell
        ? 'scan or paste it below'
        : 'paste it below'}.
    </p>
  {/if}

  {#if picked}
    <p class="lead">
      On <strong>{picked.name}</strong>, open <strong>Settings → Devices</strong> and choose
      <strong>Add a phone or computer</strong>. Then type the code it shows.
    </p>
    <label class="linkfield">
      <span>Code from that computer</span>
      <input
        type="text"
        bind:value={code}
        placeholder="The one-time code"
        spellcheck="false"
        autocomplete="off"
        autocapitalize="none"
        autocorrect="off"
        enterkeyhint="go"
        disabled={busy}
        onkeydown={(e) => e.key === 'Enter' && connect()}
      />
    </label>
  {/if}

  <!-- On a phone the camera is the easy way; pasting is the fallback. -->
  {#if mobileShell}
    <button class="scan" onclick={scan} disabled={busy || scanning}>
      <Icon name="scan" />
      {scanning ? 'Scanning…' : 'Scan the code on your computer'}
    </button>
    {#if scanProblem}
      <p class="problem" role="alert">{scanProblem}</p>
    {/if}
  {/if}

  <label class="linkfield">
    <span>{mobileShell ? 'Or paste the link' : 'Link from that computer'}</span>
    <input
      type="text"
      bind:value={link}
      bind:this={linkInput}
      oninput={linkChanged}
      placeholder="jatayu://pair?host=…"
      spellcheck="false"
      autocomplete="off"
      inputmode="url"
      autocapitalize="none"
      autocorrect="off"
      enterkeyhint="go"
      disabled={busy}
      onkeydown={(e) => e.key === 'Enter' && connect()}
    />
  </label>

  {#if way === 'pair'}
    <label class="linkfield">
      <span>That computer’s Jatayu password</span>
      <input
        type="password"
        bind:value={vaultPassword}
        bind:this={passwordInput}
        placeholder="Leave empty if there isn’t one"
        autocomplete="current-password"
        enterkeyhint="go"
        disabled={busy}
        onkeydown={(e) => e.key === 'Enter' && connect()}
      />
    </label>
    {@render forgotten()}
    {@render lend(
      'With a code, this needs a link made by “Connect a computer Jatayu can use…” over there.',
    )}
    <button class="primary" onclick={connect} disabled={!pairReady || busy}>
      {busy ? 'Connecting…' : 'Connect'}
    </button>
    <p class="ways">
      On a server you share with others?
      <button type="button" class="linkish" onclick={() => choose('login')}>Sign in</button>
      or
      <button type="button" class="linkish" onclick={() => choose('join')}
        >join with an invitation</button
      >.
    </p>
  {:else if way === 'login'}
    <form
      class="way"
      onsubmit={(e) => {
        e.preventDefault()
        void signIn()
      }}
    >
      <h3>Sign in</h3>
      <label class="linkfield">
        <span>Your name on the server</span>
        <input
          type="text"
          bind:value={user}
          autocomplete="username"
          spellcheck="false"
          autocapitalize="none"
          autocorrect="off"
          enterkeyhint="go"
          disabled={busy}
        />
      </label>
      <label class="linkfield">
        <span>Password</span>
        <input
          type="password"
          bind:value={password}
          autocomplete="current-password"
          enterkeyhint="go"
          disabled={busy}
        />
      </label>
      {@render forgotten()}
      {@render lend()}
      <button class="primary" type="submit" disabled={!loginReady || busy}>
        {busy ? 'Signing in…' : 'Sign in'}
      </button>
      <p class="ways">
        <button type="button" class="linkish" onclick={() => choose('pair')}
          >Connect with a code</button
        >
        or
        <button type="button" class="linkish" onclick={() => choose('join')}>
          join with an invitation</button
        >.
      </p>
    </form>
  {:else if way === 'recover'}
    <form
      class="way"
      onsubmit={(e) => {
        e.preventDefault()
        void recover()
      }}
    >
      <h3>Set a new password</h3>
      <p class="lead">
        Use the recovery code you wrote down. It is sent with the new password to the computer that
        holds your vault, and you get a new code in its place.
      </p>
      {#if cameFrom === 'login'}
        <label class="linkfield">
          <span>Your name on the server</span>
          <input
            type="text"
            bind:value={user}
            autocomplete="username"
            spellcheck="false"
            autocapitalize="none"
            autocorrect="off"
            enterkeyhint="go"
            disabled={busy}
          />
        </label>
      {/if}
      <RecoveryCodeField bind:value={recovery} disabled={busy} />
      <label class="linkfield">
        <span>New password</span>
        <input
          type="password"
          bind:value={password}
          autocomplete="new-password"
          enterkeyhint="go"
          disabled={busy}
        />
      </label>
      <label class="linkfield">
        <span>New password again</span>
        <input
          type="password"
          bind:value={repeat}
          autocomplete="new-password"
          enterkeyhint="go"
          disabled={busy}
        />
      </label>
      <p class="lead">
        {#if joinProblem}{joinProblem}{:else}At least 8 characters.{/if}
        Your other devices will need it to open your vault after that computer restarts.
      </p>
      <label class="check-row">
        <input type="checkbox" bind:checked={signOutOthers} />
        <span>
          <b>Sign out other devices</b>
          <small>Every other phone, computer and browser of yours has to connect again.</small>
        </span>
      </label>
      {@render lend()}
      <button class="primary" type="submit" disabled={!recoverReady || busy}>
        {busy ? 'Setting…' : 'Set password and connect'}
      </button>
      <p class="ways">
        <button type="button" class="linkish" onclick={() => choose(cameFrom)}>Back</button>
      </p>
    </form>
  {:else}
    <form
      class="way"
      onsubmit={(e) => {
        e.preventDefault()
        void join()
      }}
    >
      <h3>Join with an invitation</h3>
      <label class="linkfield">
        <span>Invitation code</span>
        <input
          type="text"
          bind:value={invite}
          spellcheck="false"
          autocomplete="off"
          autocapitalize="none"
          autocorrect="off"
          enterkeyhint="go"
          disabled={busy}
        />
      </label>
      <label class="linkfield">
        <span>Choose a password</span>
        <input
          type="password"
          bind:value={password}
          autocomplete="new-password"
          enterkeyhint="go"
          disabled={busy}
        />
      </label>
      <label class="linkfield">
        <span>Password again</span>
        <input
          type="password"
          bind:value={repeat}
          autocomplete="new-password"
          enterkeyhint="go"
          disabled={busy}
        />
      </label>
      <p class="lead">
        {#if joinProblem}{joinProblem}{:else}At least 8 characters.{/if}
        It opens what’s yours, and the server never sees it. If you forget it, the recovery code you get
        next is the only other way in.
      </p>
      {@render lend()}
      <button class="primary" type="submit" disabled={!joinReady || busy}>
        {busy ? 'Joining…' : 'Join'}
      </button>
      <p class="ways">
        <button type="button" class="linkish" onclick={() => choose('pair')}
          >Connect with a code</button
        >
        or
        <button type="button" class="linkish" onclick={() => choose('login')}
          >sign in with a name</button
        >.
      </p>
    </form>
  {/if}
{/snippet}

{#snippet forgotten()}
  {#if canRecover}
    <p class="ways">
      <button type="button" class="linkish forgot" onclick={forgot} disabled={busy}
        >Forgot your password?</button
      >
    </p>
  {/if}
{/snippet}

{#if inSettings}
  <SettingsSection
    title="Use Jatayu from another computer"
    note={mobileShell
      ? 'This phone’s own vault stays on it. Nothing is merged.'
      : 'This window shows that computer’s Jatayu instead of this one’s.'}
    info={mobileShell
      ? 'Nothing is copied here, so that computer has to be on and reachable. To come back, open Settings → Devices and choose Go back to this phone’s own vault.'
      : `Nothing is copied here, so that computer has to be on and reachable. While you’re connected, this computer’s own Jatayu is closed to other devices too. To come back, press ${keysLabel('mod+k', userAgentMac)} and choose Stop using the other computer.`}
  >
    <div class="set-pad connect in-settings">{@render body()}</div>
  </SettingsSection>
{:else}
  <section class="connect">
    {@render body()}

    <p class="caveat">
      {mobileShell
        ? 'Nothing is copied to this phone. Your computer has to be on and reachable.'
        : 'Nothing is copied to this computer. Your other computer has to be on and reachable.'}
    </p>
  </section>
{/if}

<style>
  .connect {
    display: flex;
    flex-direction: column;
    gap: 0.9rem;
    max-width: 30rem;
  }

  /* In Settings the section's card gives the edges, and the column is as wide
     as its neighbours'. */
  .connect.in-settings {
    max-width: none;
    gap: var(--sp-3);
    min-width: 0;
  }

  /* The card is Settings' own, so the computers in it are rows told apart by
     a line, not boxes, and what is typed to join one is under its own. */
  .connect.in-settings .nearby,
  .connect.in-settings .known {
    gap: 0;
  }
  .connect.in-settings .known li + li,
  .connect.in-settings .nearby .row + .row {
    border-top: 1px solid var(--border);
  }
  .connect.in-settings .row {
    border: 0;
    border-radius: 0;
    background: none;
    padding-inline: 0;
  }
  .connect.in-settings .row:hover:not(:disabled) {
    border-radius: var(--radius-sm);
    background: var(--bg-hover);
    box-shadow: 0 0 0 6px var(--bg-hover);
  }
  .connect.in-settings .row.picked .name {
    color: var(--accent);
  }
  .connect.in-settings :is(.way, form) {
    padding-top: var(--sp-3);
    border-top: 1px solid var(--border);
  }

  .lead,
  .caveat {
    margin: 0;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    line-height: 1.55;
  }

  .caveat {
    border-top: 1px solid var(--border);
    padding-top: 0.75rem;
  }

  .known {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
  }

  .known li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.35rem;
  }

  /* Under the row it is about. */
  .lending {
    flex-basis: 100%;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
    padding-bottom: var(--sp-2);
    font-size: var(--text-sm);
  }

  .row {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 0.6rem;
    padding: 0.55rem 0.7rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg-raised);
    text-align: left;
    cursor: pointer;
  }

  .row:hover:not(:disabled) {
    background: var(--bg-hover);
  }

  .what {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }

  .name {
    font-weight: 500;
  }

  .host {
    color: var(--fg-muted);
    font-size: var(--text-xs);
  }

  .nearby {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
  }

  .row.picked {
    border-color: var(--accent);
  }

  .badges {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }

  .forget {
    padding: 0.4rem 0.6rem;
    border: none;
    background: none;
    color: var(--fg-muted);
    font-size: var(--text-xs);
    cursor: pointer;
  }

  .forget:hover:not(:disabled) {
    color: var(--danger);
  }

  /* Not `.field`: that is app.css's text box (a height, a border, a fill),
     and on this label it drew a box round the caption with the input
     spilling out of it and over the Connect button. */
  .linkfield {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    font-size: var(--text-sm);
  }

  .linkfield input {
    padding: 0.5rem 0.6rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg-raised);
    color: inherit;
    font-size: var(--text-sm);
  }

  .way {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }

  .way h3 {
    margin: 0;
    font-size: var(--text-md, 1rem);
    font-weight: 600;
  }

  .ways {
    margin: 0;
    color: var(--fg-muted);
    font-size: var(--text-xs);
  }

  .linkish {
    padding: 0;
    border: none;
    background: none;
    color: var(--accent);
    font: inherit;
    cursor: pointer;
    text-decoration: underline;
  }

  .primary {
    align-self: flex-start;
    height: var(--ctl-lg);
    padding: 0 var(--sp-4);
    border: none;
    border-radius: var(--radius-pill);
    background: var(--accent);
    color: var(--fg-on-accent);
    font-weight: 500;
    cursor: pointer;
  }

  .scan {
    display: inline-flex;
    align-items: center;
    align-self: flex-start;
    gap: 0.45rem;
    height: var(--ctl-lg);
    padding: 0 var(--sp-4);
    border: none;
    border-radius: var(--radius-pill);
    background: var(--bg-active);
    color: var(--fg);
    font: inherit;
    font-weight: 500;
    cursor: pointer;
  }

  .scan:disabled {
    opacity: 0.5;
    cursor: default;
  }

  .problem {
    margin: 0;
    color: var(--danger);
    font-size: var(--text-sm);
  }

  .primary:disabled {
    background: var(--bg-hover);
    color: var(--fg-faint);
    cursor: default;
  }

  /* A phone: fields at the size that keeps iOS from zooming into them (a
     rule here beats the shared one), and every press a finger wide. The
     button spans the card, the way a form's one action does on a phone. */
  :global([data-phone]) .connect {
    max-width: none;
  }
  :global([data-phone]) .forgot {
    min-height: 44px;
  }
  :global([data-phone]) .linkfield input {
    min-height: 48px;
    font-size: max(var(--text-md), 1em);
  }
  :global([data-phone]) .primary,
  :global([data-phone]) .scan {
    align-self: stretch;
    justify-content: center;
    min-height: 48px;
  }
  :global([data-phone]) .row {
    min-height: 56px;
  }
  :global([data-phone]) .forget {
    min-width: 64px;
    min-height: 48px;
    font-size: var(--text-sm);
  }
  :global([data-phone]) .host {
    overflow-wrap: normal;
  }
  :global([data-phone]) .addr {
    white-space: nowrap;
  }
  :global([data-phone]) .badges {
    margin-top: 2px;
  }
</style>

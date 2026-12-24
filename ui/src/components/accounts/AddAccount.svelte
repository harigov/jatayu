<script lang="ts">
  // Adding a mailbox in Settings: the address, then whatever its provider
  // needs, then what Jatayu may do with it. The first run asks the same
  // questions in its own frame, so both read them from `Mailbox`.
  import { accounts } from '../../lib/accounts/accounts.svelte'
  import { providersLabel, staysHere } from '../../lib/accounts/accounts'
  import { Mailbox, WHO } from '../../lib/accounts/mailbox.svelte'
  import { models } from '../../lib/models/models.svelte'
  import type { MailProvider } from '../../lib/types'
  import { focusOnMount } from '../../lib/ui/focus'
  import AddCalendar from '../calendar/AddCalendar.svelte'
  import SettingsSection from '../settings/SettingsSection.svelte'
  import SwitchRow from '../settings/SwitchRow.svelte'
  import Sheet from '../ui/Sheet.svelte'
  import AppPassword from './AppPassword.svelte'
  import MailConsent from './MailConsent.svelte'
  import MailServers from './MailServers.svelte'
  import OAuthSetupGuide from './OAuthSetupGuide.svelte'
  import PasteSignInAddress from './PasteSignInAddress.svelte'
  import SignInLink from './SignInLink.svelte'

  let { onclose }: { onclose: () => void } = $props()

  const box = new Mailbox({ mail: true, calendar: true })
  let who = $state<MailProvider>('google')
  /** Google's calendar, by its private address: the step an app password leaves. */
  let addingCalendar = $state(false)

  const address = $derived(box.address.trim())
  const maker = $derived(box.provider === 'microsoft' ? 'Microsoft' : 'Google')
  /** There is something to allow: a mailbox, and somebody to send it to. */
  const asks = $derived(box.stage === 'connected' && box.services.mail && box.canAllow)

  const TITLES: Record<Mailbox['stage'], string> = $derived({
    address: 'Add account',
    who: 'Who runs this mailbox?',
    password: `Connect ${address}`,
    servers: `Connect ${address}`,
    microsoft: `Connect ${address}`,
    calendar: `Add ${address}’s calendar`,
    signIn: `Connect ${address}`,
    waiting: `Connect ${address}`,
    connected: asks ? 'Let Jatayu work with this mail?' : `${address} is connected`,
  })

  /** Leaving halfway leaves nothing behind. */
  function close() {
    void box.giveUp()
    onclose()
  }

  /** The question about AI is answered; a calendar still to add comes next,
   *  whichever way it was. */
  async function answered(allow: boolean) {
    if (allow && !(await box.allow())) return
    if (!box.calendarLeft) return finish()
    void accounts.refresh()
    addingCalendar = true
  }

  function finish() {
    void box.bringCalendars()
    void accounts.refresh()
    onclose()
  }

  const next = $derived.by<{ label: string; run: () => unknown; ready: boolean } | null>(() => {
    switch (box.stage) {
      case 'address':
        return { label: 'Continue', run: () => box.next(), ready: address !== '' }
      case 'who':
        return { label: 'Continue', run: () => box.choose(who), ready: true }
      case 'password':
      case 'servers':
        return {
          label: box.busy ? 'Signing in…' : 'Connect',
          run: () => box.connect(),
          ready: box.password.trim() !== '',
        }
      case 'calendar':
        return { label: 'Continue', run: () => (addingCalendar = true), ready: true }
      case 'microsoft':
        return { label: 'Continue', run: () => (box.stage = 'signIn'), ready: true }
      case 'signIn':
        return {
          label: `Sign in with ${maker}`,
          run: () => box.signInThere(),
          ready: box.oneTap || box.clientId.trim() !== '',
        }
      case 'waiting':
        return null
      case 'connected':
        return asks
          ? { label: 'Allow', run: () => answered(true), ready: true }
          : { label: 'Done', run: finish, ready: true }
    }
  })
  function go() {
    if (next?.ready && !box.busy) void next.run()
  }

  const canGoBack = $derived(!box.busy && !['address', 'waiting', 'connected'].includes(box.stage))
</script>

{#if addingCalendar}
  <AddCalendar {onclose} />
{:else}
  <Sheet
    title={TITLES[box.stage]}
    size="medium"
    onclose={box.stage === 'connected' ? finish : close}
    locked={box.busy || box.stage === 'waiting'}
    onsubmit={go}
  >
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="add"
      onkeydown={(e) => {
        // A step here is a question with a line to answer on, so Enter alone
        // goes on, as it does in setup.
        if (e.key !== 'Enter' || e.repeat || e.isComposing) return
        if (e.ctrlKey || e.metaKey || !(e.target instanceof HTMLInputElement)) return
        e.preventDefault()
        go()
      }}
    >
      {#if box.stage === 'address'}
        <label class="field-label" for="acct-address">Email address</label>
        <input
          id="acct-address"
          class="field"
          type="email"
          autocomplete="email"
          autocapitalize="none"
          spellcheck="false"
          placeholder="you@example.com"
          bind:value={box.address}
          use:focusOnMount
        />
        <label class="field-label second" for="acct-name">Your name</label>
        <input
          id="acct-name"
          class="field"
          autocomplete="name"
          placeholder="What people see on mail you send"
          bind:value={box.name}
        />
        <p class="hint">
          Works with Gmail, iCloud, Yahoo, Fastmail, and anything else with IMAP. Outlook takes some
          setting up.
        </p>
        <SettingsSection title="Bring">
          <SwitchRow
            label="Mail"
            checked={box.services.mail}
            onchange={(on: boolean) => (box.services.mail = on)}
          />
          <SwitchRow
            label="Calendar"
            checked={box.services.calendar}
            onchange={(on: boolean) => (box.services.calendar = on)}
          />
        </SettingsSection>
      {:else if box.stage === 'who'}
        <div class="who" role="radiogroup" aria-label="Who runs this mailbox">
          {#each WHO as w (w.provider)}
            <label>
              <input type="radio" name="who" value={w.provider} bind:group={who} />
              <span>{w.name}</span>
            </label>
          {/each}
        </div>
        <p class="hint">Not sure? It’s usually where you go to read your mail in a browser.</p>
      {:else if box.stage === 'password'}
        <p class="lead">
          {box.guide?.maker} makes a separate password for apps like Jatayu. You can remove it there at
          any time.
        </p>
        <AppPassword {box} />
        {#if box.provider === 'google'}
          <p class="hint other">
            {#if box.services.calendar}
              This brings your mail. Its calendar is one more step, after this. Signing in with
              Google brings both, but takes about ten minutes to set up.
            {:else}
              You can also sign in with Google, which takes about ten minutes to set up.
            {/if}
          </p>
          <button type="button" class="btn btn-outline" onclick={() => (box.stage = 'signIn')}
            >Sign in with Google instead</button
          >
        {/if}
      {:else if box.stage === 'servers'}
        <p class="lead">
          Use the password you read this mail with. The servers are our best guess; your provider’s
          help pages have the right ones.
        </p>
        <MailServers {box} />
      {:else if box.stage === 'microsoft'}
        <p class="lead">
          Microsoft asks for Jatayu to be registered with them once before it can read your mail.
          It’s free and takes about ten minutes. The next page has the steps.
        </p>
      {:else if box.stage === 'calendar'}
        <p class="lead">
          A password doesn’t open this calendar. It has a private address of its own that does.
        </p>
      {:else if box.stage === 'signIn'}
        {#if box.oneTap}
          <p class="lead">
            Your browser opens {maker}’s own sign-in. Come back here when it’s done.
          </p>
        {:else}
          <p class="lead">
            Follow these steps once, paste what {maker} gives you, then sign in. It takes about ten minutes.
          </p>
          <OAuthSetupGuide
            provider={box.provider === 'microsoft' ? 'microsoft' : 'google'}
            calendar={box.services.calendar}
          />
          <div class="pair">
            <div>
              <label class="field-label" for="acct-client-id">Client ID</label>
              <input
                id="acct-client-id"
                class="field"
                spellcheck="false"
                autocomplete="off"
                bind:value={box.clientId}
              />
            </div>
            {#if box.preset?.needsClientSecret}
              <div>
                <label class="field-label" for="acct-client-secret">Client secret</label>
                <input
                  id="acct-client-secret"
                  class="field"
                  type="password"
                  autocomplete="off"
                  bind:value={box.clientSecret}
                />
              </div>
            {/if}
          </div>
        {/if}
      {:else if box.stage === 'waiting'}
        <p class="lead">
          {#if box.opened}
            Finish signing in in your browser. If nothing opened, use this link.
          {:else}
            Open this link and finish signing in there.
          {/if}
        </p>
        {#if box.signIn}
          <SignInLink url={box.signIn.url} />
          {#if box.signIn.canPaste}<PasteSignInAddress />{/if}
        {/if}
      {:else if asks}
        <p class="lead">{address} is connected, and messages are arriving.</p>
        <MailConsent sentTo={providersLabel(models.settings)} stays={staysHere(models.settings)} />
      {:else}
        <p class="lead">
          {box.services.mail ? 'Messages are' : 'Your events are'} arriving in the background.
          {#if box.calendarLeft}Its calendar is one more step.{/if}
        </p>
      {/if}
      {#if box.error}<p class="error" role="alert">{box.error}</p>{/if}
    </div>

    {#snippet footer()}
      {#if canGoBack}<button class="btn" onclick={() => box.back()}>Back</button>{/if}
      <span class="spacer"></span>
      {#if box.stage === 'waiting'}
        <button class="btn" onclick={() => box.stopWaiting()}>Stop waiting</button>
      {:else if asks}
        <button class="btn" disabled={box.busy} onclick={() => void answered(false)}
          >Don’t allow</button
        >
      {:else if box.stage !== 'connected'}
        <button class="btn" disabled={box.busy} onclick={close}>Cancel</button>
      {:else if box.calendarLeft}
        <button class="btn" onclick={() => (addingCalendar = true)}>Add its calendar</button>
      {/if}
      {#if next}
        <button
          class="btn btn-primary"
          disabled={box.busy || !next.ready}
          onclick={() => void next.run()}>{next.label}</button
        >
      {/if}
    {/snippet}
  </Sheet>
{/if}

<style>
  .lead {
    margin: 0 0 var(--sp-5);
    color: var(--fg-muted);
    line-height: var(--leading-snug);
  }
  .second {
    margin-top: var(--sp-4);
  }
  .hint {
    margin: var(--sp-3) 0 0;
  }
  .other {
    margin: var(--sp-5) 0 var(--sp-3);
  }
  .add :global(.set-section) {
    margin-top: var(--sp-5);
  }
  /* The sheet is narrower than a page, where a switch would drop under its
     name. */
  .add :global(.set-row) {
    flex-wrap: nowrap;
  }
  .who {
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
  }
  .who label {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    min-height: 44px;
    padding: var(--sp-2) var(--sp-4);
    cursor: pointer;
  }
  .who label + label {
    border-top: 1px solid var(--border);
  }
  .pair {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(200px, 1fr));
    gap: var(--sp-3);
    margin-top: var(--sp-4);
  }
  .error {
    margin: var(--sp-4) 0 0;
  }
</style>

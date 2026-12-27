<script lang="ts">
  // Mail and calendar: an address, the password its provider makes for apps,
  // and one question about what Jatayu may do with it (`mailbox.svelte.ts`).
  // Then what is connected, with room for another.
  //
  // Google's calendar is asked for by its private address, since an app
  // password opens only the mail; so are Outlook's and anybody else's. A
  // phone already has them all, so there it offers those first
  // (`phone-calendars.svelte.ts`). A phone offers its contacts here too, and
  // only those when neither mail nor the calendar was chosen.
  import { accounts } from '../../lib/accounts/accounts.svelte'
  import { Mailbox, WHO } from '../../lib/accounts/mailbox.svelte'
  import { calendar } from '../../lib/calendar/calendar.svelte'
  import { DEFAULT_COLORS } from '../../lib/colors'
  import { plural } from '../../lib/format'
  import { models } from '../../lib/models/models.svelte'
  import { WANT_OUTLOOK } from '../../lib/onboarding/more'
  import { onboarding, type StepProps } from '../../lib/onboarding/onboarding.svelte'
  import { PhoneCalendarPicker } from '../../lib/phone/phone-calendars.svelte'
  import { handheld } from '../../lib/platform'
  import type { MailProvider } from '../../lib/types'
  import { focusOnMount } from '../../lib/ui/focus'
  import AppPassword from '../accounts/AppPassword.svelte'
  import AddCalendar from '../calendar/AddCalendar.svelte'
  import PhoneCalendarList from '../calendar/PhoneCalendarList.svelte'
  import PhoneContactsRow from '../library/PhoneContactsRow.svelte'
  import MailConsent from '../accounts/MailConsent.svelte'
  import MailServers from '../accounts/MailServers.svelte'
  import PasteSignInAddress from '../accounts/PasteSignInAddress.svelte'
  import SignInLink from '../accounts/SignInLink.svelte'
  import Icon from '../ui/Icon.svelte'
  import Stage from './Stage.svelte'

  let { done, skip, onback, at, of }: StepProps = $props()

  const mail = onboarding.wantsMail
  const wantsCalendar = onboarding.wantsCalendar
  const services = { mail, calendar: wantsCalendar }
  const contacts = onboarding.offersContacts
  /** Neither mail nor the calendar: the screen is about contacts. */
  const contactsOnly = contacts && !mail && !wantsCalendar
  const MARK = mail
    ? ({ app: 'mail', tint: 'var(--app-mail)' } as const)
    : wantsCalendar
      ? ({ app: 'calendar', tint: 'var(--app-calendar)' } as const)
      : ({ app: 'book', tint: 'var(--app-library)' } as const)

  void accounts.load()
  let box = $state(new Mailbox(services))
  /** Adding one, or looking at what is connected. */
  let asked = $state<boolean | null>(null)
  const adding = $derived(asked ?? !accounts.list.some((a) => a.id !== box.id))
  let who = $state<MailProvider>('google')
  /** Pasting a calendar's address. */
  let feeding = $state(false)
  /** The same for one that isn't Google's, which has a few ways in. */
  let sheet = $state(false)
  let feed = $state('')
  let feedBusy = $state(false)
  let feedError = $state<string | null>(null)

  /** Google calendars already here by their address, now or before. */
  void calendar.start()
  const feeds = $derived(calendar.calendars.filter((c) => c.provider === 'google').length)

  /** The calendars already on this phone. */
  const onPhone = new PhoneCalendarPicker()
  const device = handheld()
  if (wantsCalendar) void onPhone.load()
  let picking = $state(false)

  const list = $derived(accounts.list.filter((a) => a.id !== box.id || box.stage === 'connected'))
  const ends = $derived({ onback: () => box.back(), at, of, error: box.error })
  const sentTo = $derived(models.sentTo)
  const local = $derived(models.staysHere)
  /** A calendar of theirs that only its address can bring. */
  const owed = $derived(
    wantsCalendar &&
      feeds === 0 &&
      !onPhone.available &&
      list.some((a) => a.provider === 'google' && !a.services.calendar),
  )

  function another() {
    box = new Mailbox(services)
    asked = true
  }
  async function connected(allow: boolean) {
    if (allow && !(await box.allow())) return
    void box.bringCalendars()
    asked = false
  }
  const connect = () => signedIn(box.connect())
  const signInThere = () => signedIn(box.signInThere())
  async function signedIn(trying: Promise<void>) {
    await trying
    // With no provider yet there is nobody to send it to, so nothing to ask.
    // The AI screen asks, once there is.
    if (box.stage === 'connected' && !(mail && box.canAllow)) await connected(false)
  }
  /** Home keeps it, as a row of its own (`more.ts`). */
  async function outlookLater() {
    await onboarding.tookUp(WANT_OUTLOOK)
    if (list.length > 0) cancel()
    else await done()
  }
  function cancel() {
    void box.giveUp()
    asked = false
  }

  /** iOS asks once, here, where the person has just said what for. */
  function pickOnPhone() {
    picking = true
    void onPhone.allow()
  }
  async function addFromPhone() {
    if (!(await onPhone.save())) return
    picking = false
    // Mail is still to add; a calendar alone is all that was asked for.
    asked = mail && list.length === 0 ? null : false
  }

  async function addFeed() {
    if (feedBusy || !feed.trim()) return
    feedBusy = true
    feedError = await calendar.subscribe(
      '',
      feed.trim(),
      DEFAULT_COLORS[feeds % DEFAULT_COLORS.length]!,
    )
    feedBusy = false
    if (feedError) return
    feed = ''
    feeding = false
    asked = false
  }
</script>

{#snippet fromPhone()}
  <p class="more">
    {#if onPhone.chosen > 0}
      {plural(onPhone.chosen, 'calendar')} from this {device} added.
      <button type="button" class="btn btn-ghost btn-sm" onclick={pickOnPhone}>Change</button>
    {:else}
      <button type="button" class="btn btn-outline" onclick={pickOnPhone}
        ><Icon name="calendar" size={14} />Use the calendars on this {device}</button
      >
    {/if}
  </p>
{/snippet}

{#snippet people()}
  {#if contacts}
    <div class="people"><PhoneContactsRow /></div>
  {/if}
{/snippet}

{#if contactsOnly}
  <Stage
    mark={MARK}
    title="Add your contacts"
    line="Birthdays, who to catch up with, and addresses when you write."
    {onback}
    {at}
    {of}
    next={{ label: 'Continue', run: done }}
  >
    <PhoneContactsRow bare />
  </Stage>
{:else if picking}
  <Stage
    mark={{ app: 'calendar', tint: 'var(--app-calendar)' }}
    title="Use the calendars on this {device}"
    line="Jatayu shows the events on the calendars you check and keeps them current. It never changes them."
    onback={() => (picking = false)}
    {at}
    {of}
    error={onPhone.error}
    next={onPhone.status?.access === 'granted'
      ? {
          label: onPhone.busy
            ? 'Adding…'
            : onPhone.checked.length > 0
              ? `Add ${plural(onPhone.checked.length, 'calendar')}`
              : 'Add calendars',
          run: addFromPhone,
          busy: onPhone.busy,
          disabled: onPhone.checked.length === 0 && onPhone.chosen === 0,
        }
      : onPhone.status?.access === 'ask'
        ? { label: 'Choose calendars', run: () => onPhone.allow(), busy: onPhone.busy }
        : null}
  >
    <PhoneCalendarList picker={onPhone} />
  </Stage>
{:else if feeding}
  <Stage
    mark={{ app: 'calendar', tint: 'var(--app-calendar)' }}
    title="Add your Google calendar"
    line="Google gives each calendar a private address. With it, Jatayu shows your events, but can’t change them or answer invitations."
    onback={() => (feeding = false)}
    {at}
    {of}
    error={feedError}
    next={{
      label: feedBusy ? 'Adding…' : 'Add calendar',
      run: addFeed,
      busy: feedBusy,
      disabled: !feed.trim(),
    }}
  >
    <ol class="how">
      <li>
        <a
          class="btn btn-outline btn-sm"
          href="https://calendar.google.com/calendar/r/settings"
          target="_blank"
          rel="noreferrer noopener">Open Google Calendar’s settings</a
        >
      </li>
      <li>On the left, under “Settings for my calendars”, choose your calendar.</li>
      <li>
        Scroll to “Integrate calendar” and copy the <b>Secret address in iCal format</b>.
      </li>
      <li>
        <label for="fr-feed">Paste it here.</label>
        <input
          id="fr-feed"
          class="field"
          data-first
          spellcheck="false"
          autocomplete="off"
          placeholder="https://calendar.google.com/calendar/ical/…"
          bind:value={feed}
          use:focusOnMount
        />
      </li>
    </ol>
    {#snippet under()}
      Anyone with this address can see the calendar, so it’s encrypted with everything else. To
      change events from here too, open Help and read Calendar.
    {/snippet}
  </Stage>
{:else if !adding}
  <Stage
    mark={MARK}
    title={list.length === 0
      ? 'Your calendar is connected'
      : list.length === 1
        ? 'Your account is connected'
        : 'Your accounts are connected'}
    line={mail
      ? 'Messages arrive in the background while you carry on.'
      : 'Your events arrive in the background while you carry on.'}
    {onback}
    {at}
    {of}
    next={{ label: 'Continue', run: done }}
  >
    <ul class="list">
      {#each list as a (a.id)}
        <li>
          <Icon name={a.services.mail ? 'mail' : 'calendar'} size={16} />
          <span class="what">{a.address}</span>
          <span class="state">{a.signedIn ? 'Connected' : 'Needs signing in'}</span>
        </li>
      {/each}
      {#if feeds > 0}
        <li>
          <Icon name="calendar" size={16} />
          <span class="what">Google Calendar</span>
          <span class="state">Connected</span>
        </li>
      {/if}
      {#if onPhone.available && (onPhone.chosen > 0 || !list.some((a) => a.services.calendar))}
        <li>
          <Icon name="calendar" size={16} />
          <span class="what">Calendars on this {device}</span>
          {#if onPhone.chosen > 0}<span class="state">{onPhone.chosen} added</span>{/if}
          <button type="button" class="btn btn-outline btn-sm" onclick={pickOnPhone}
            >{onPhone.chosen > 0 ? 'Change' : 'Add'}</button
          >
        </li>
      {/if}
      {#if owed}
        <li>
          <Icon name="calendar" size={16} />
          <span class="what">Google Calendar<small>Takes one more step</small></span>
          <button type="button" class="btn btn-outline btn-sm" onclick={() => (feeding = true)}
            >Add</button
          >
        </li>
      {/if}
    </ul>
    <p class="more">
      <button type="button" class="btn" onclick={another}
        ><Icon name="plus" size={14} />Add another account</button
      >
    </p>
    {@render people()}
  </Stage>
{:else if box.stage === 'address'}
  <Stage
    mark={MARK}
    title={mail && wantsCalendar
      ? 'Add your mail and calendar'
      : mail
        ? 'Add your mail'
        : 'Add your calendar'}
    line={mail
      ? 'Works with Gmail, iCloud, Yahoo, Fastmail, and anything else with IMAP.'
      : 'Works with Google, iCloud, Fastmail, Outlook, and any calendar with an address to share.'}
    onback={list.length > 0 ? cancel : onback}
    {at}
    {of}
    error={box.error}
    next={{ label: 'Continue', run: () => box.next(), disabled: !box.address.trim() }}
    later={list.length > 0 ? null : { label: 'Not now', run: skip }}
  >
    {#if !mail && onPhone.available}
      {@render fromPhone()}
      <p class="or">Or add an account</p>
    {/if}
    <label class="field-label" for="fr-address">Email address</label>
    <input
      id="fr-address"
      class="field"
      data-first
      type="email"
      autocomplete="email"
      enterkeyhint="next"
      spellcheck="false"
      autocapitalize="none"
      placeholder="you@example.com"
      bind:value={box.address}
      use:focusOnMount
    />
    {#if mail}
      <label class="field-label second" for="fr-sender">Your name</label>
      <input
        id="fr-sender"
        class="field"
        autocomplete="name"
        placeholder="What people see on mail you send"
        bind:value={box.name}
      />
    {/if}
    {#if mail && onPhone.available}{@render fromPhone()}{/if}
    {#if !mail && !onPhone.available}
      <p class="more">
        <button type="button" class="btn" onclick={() => (feeding = true)}
          >Use Google Calendar without an account</button
        >
      </p>
    {/if}
    {@render people()}
  </Stage>
{:else if box.stage === 'who'}
  <Stage
    mark={MARK}
    title="Who runs this mailbox?"
    line={box.address.trim()}
    {...ends}
    next={{ label: 'Continue', run: () => box.choose(who) }}
  >
    <div class="list" role="radiogroup" aria-label="Who runs this mailbox">
      {#each WHO as w (w.provider)}
        <label class="who">
          <input type="radio" name="who" value={w.provider} bind:group={who} />
          <span>{w.name}</span>
        </label>
      {/each}
    </div>
    {#snippet under()}Not sure? It’s usually where you go to read your mail in a browser.{/snippet}
  </Stage>
{:else if box.stage === 'password'}
  <Stage
    mark={MARK}
    title="Connect {box.address.trim()}"
    line="{box.guide
      ?.maker} makes a separate password for apps like Jatayu. It takes a minute, and you can remove it there at any time."
    {...ends}
    next={{
      label: box.busy ? 'Signing in…' : 'Connect',
      run: connect,
      busy: box.busy,
      disabled: !box.password.trim(),
    }}
  >
    <AppPassword {box} />
  </Stage>
{:else if box.stage === 'servers'}
  <Stage
    mark={MARK}
    title="Connect {box.address.trim()}"
    line="Use the password you read this mail with. The servers are our best guess; your provider’s help pages have the right ones."
    {...ends}
    next={{
      label: box.busy ? 'Signing in…' : 'Connect',
      run: connect,
      busy: box.busy,
      disabled: !box.password.trim(),
    }}
  >
    <MailServers {box} />
  </Stage>
{:else if box.stage === 'calendar'}
  <Stage
    mark={MARK}
    title="Add {box.address.trim()}’s calendar"
    line="A password doesn’t open this calendar. It has a private address of its own that does."
    {...ends}
    next={{
      label: 'Continue',
      run: () => (box.provider === 'google' ? (feeding = true) : (sheet = true)),
    }}
  />
{:else if box.stage === 'signIn' || box.stage === 'waiting'}
  <Stage
    mark={MARK}
    title="Connect {box.address.trim()}"
    line={box.stage === 'waiting'
      ? 'Finish signing in in your browser. If nothing opened, use this link.'
      : 'Your browser opens the sign-in page. Come back here when it’s done.'}
    {...ends}
    next={box.stage === 'waiting'
      ? null
      : { label: 'Sign in', run: () => signInThere(), busy: box.busy }}
  >
    {#if box.signIn}
      <SignInLink url={box.signIn.url} />
      {#if box.signIn.canPaste}<PasteSignInAddress url={box.signIn.url} />{/if}
    {/if}
  </Stage>
{:else if box.stage === 'microsoft'}
  <Stage
    mark={MARK}
    title="Outlook takes a little longer"
    line="Microsoft needs a one-time setup that takes about ten minutes. It’s on your list on Home for when you have the time."
    {...ends}
    next={{ label: 'Do it later', run: outlookLater }}
  >
    <p class="more">
      <button type="button" class="btn" onclick={() => (box = new Mailbox(services))}
        >Add a different address</button
      >
    </p>
  </Stage>
{:else}
  <Stage
    mark={MARK}
    title="Let Jatayu work with this mail?"
    line="{box.address.trim()} is connected, and messages are arriving."
    {at}
    {of}
    error={box.error}
    next={{ label: 'Allow', run: () => connected(true), busy: box.busy }}
    later={{ label: 'Don’t allow', run: () => connected(false) }}
  >
    <MailConsent {sentTo} stays={local} />
  </Stage>
{/if}

{#if sheet}
  <AddCalendar
    onclose={() => {
      sheet = false
      if (calendar.calendars.length > 0) asked = false
    }}
  />
{/if}

<style>
  .list,
  .how {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .list {
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--card);
  }
  .list li,
  .who {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    min-height: 44px;
    padding: var(--sp-2) var(--sp-4);
  }
  .list li + li,
  .who + .who {
    border-top: 1px solid var(--border);
  }
  .who {
    cursor: pointer;
  }
  .what {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  small {
    display: block;
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .state {
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .second {
    margin-top: var(--sp-4);
  }
  .people {
    margin-top: var(--sp-4);
  }
  .more {
    margin: var(--sp-4) 0 0;
    text-align: center;
  }
  .or {
    margin: var(--sp-5) 0 var(--sp-3);
    color: var(--fg-muted);
    font-size: var(--text-sm);
    text-align: center;
  }
  .how {
    display: grid;
    gap: var(--sp-4);
    counter-reset: step;
    line-height: var(--leading-snug);
  }
  .how li {
    position: relative;
    padding-left: 34px;
    counter-increment: step;
  }
  .how li::before {
    content: counter(step);
    position: absolute;
    left: 0;
    width: 22px;
    height: 22px;
    border-radius: var(--radius-pill);
    background: var(--bg-sunken);
    color: var(--fg-muted);
    font-size: var(--text-sm);
    line-height: 22px;
    text-align: center;
  }
  .how .field {
    margin-top: var(--sp-2);
  }
</style>

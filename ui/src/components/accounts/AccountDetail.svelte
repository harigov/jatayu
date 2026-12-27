<script lang="ts">
  // One account, in full: its display name, its identities, which services
  // it provides, its servers and calendars, an attachment cap, signing in
  // again, and what agents may do with it -- everything Settings → Accounts
  // lets you change after the add-account sheet has done its one job of
  // creating the record.
  //
  // Split into tabs -- General, Mail, Servers, Calendars, Agents -- each
  // shown only when it has something to say for this account. Stacked one
  // under another, these grew into a column taller than the window, with
  // Save somewhere in the middle of the scroll and sections that saved on
  // their own underneath it, so nobody could tell which of them Save
  // covered. The sheet is a header, a scrolling body and a footer: the
  // address, the status and the tabs stay put, the tab's own content
  // scrolls, and Save -- with Remove at the other end -- is always at the
  // foot, whichever tab is showing. Its height is fixed rather than fitted
  // to the tab, so switching tabs does not make the dialog jump.
  //
  // Two save rhythms, and they are different on purpose. The draft fields --
  // name, identities, services, servers, the cap -- wait for an explicit
  // Save, the same as About You: a half-typed signature must never be
  // written mid-keystroke. Save is greyed out until one of them differs from
  // what is saved, so it says whether there is anything to save at all. The
  // interval, the notification rule and the permission grid apply each
  // choice the moment it is made, the same as MCP's own "let it delete
  // things" -- "ticking one switch in Settings → Accounts is one call," per
  // `set_agent_access`'s own doc, not a form waiting to be submitted.
  //
  // What the mail assistant does -- categorising, drafting ahead, summaries,
  // writing help -- used to be four switches here, one set per account. They
  // are one set for every account under Settings → AI features now; the
  // Agents tab only points there, since each still waits for this account's
  // own "I understand" box before it reads any of its mail.

  import { agent } from '../../lib/assistant/agent.svelte'
  import { models } from '../../lib/models/models.svelte'
  import { api } from '../../lib/api'
  import { app } from '../../lib/state.svelte'
  import {
    accounts,
    beginAccountSignIn,
    type OAuthSignInHandle,
  } from '../../lib/accounts/accounts.svelte'
  import { humanBytes } from '../../lib/format'
  import {
    MAIL_NOTIFY_CHOICES,
    PROVIDER_LABELS,
    SYNC_INTERVALS,
    mailNotifyForChoice,
    mailNotifyOf,
    statusLabel,
    withChosen,
  } from '../../lib/accounts/accounts'
  import { CATEGORY_TABS } from '../../lib/mail/mail'
  import { sorting } from '../../lib/mail/sorting.svelte'
  import { errorMessage } from '../../lib/errors'
  import { focusOnMount } from '../../lib/ui/focus'
  import { householdProvider } from '../../lib/accounts/oauth-catch'
  import { panels } from '../../lib/ui/panels.svelte'
  import { phone } from '../../lib/phone/phone.svelte'
  import type {
    Account,
    AccountId,
    AgentCallerKind,
    AgentMailAccess,
    Endpoint,
    Identity,
    MailCategory,
    MailNotify,
    RemoteCalendarInfo,
    SortCategory,
  } from '../../lib/types'
  import AddCalendar from '../calendar/AddCalendar.svelte'
  import AgentAccessGrid from './AgentAccessGrid.svelte'
  import ConfirmDialog from '../ui/ConfirmDialog.svelte'
  import Icon from '../ui/Icon.svelte'
  import SignatureField from './SignatureField.svelte'
  import Sheet from '../ui/Sheet.svelte'
  import SignInLink from './SignInLink.svelte'
  import PasteSignInAddress from './PasteSignInAddress.svelte'
  import RemoteNote from '../settings/parts/RemoteNote.svelte'
  import SubTabs from '../ui/SubTabs.svelte'
  import ActionRow from '../settings/ActionRow.svelte'
  import ChoiceRow from '../settings/ChoiceRow.svelte'
  import SettingRow from '../settings/SettingRow.svelte'
  import SettingsSection from '../settings/SettingsSection.svelte'
  import SwitchRow from '../settings/SwitchRow.svelte'
  import TextRow from '../settings/TextRow.svelte'
  import Loading from '../ui/Loading.svelte'
  import { shownTab } from '../../lib/ui/subtabs'

  let { id, onclose }: { id: AccountId; onclose: () => void } = $props()

  void accounts.load()
  void agent.loadSettings()

  const original = $derived(accounts.account(id))
  const providerName = $derived(models.sentTo)
  /** What a tick is stored as, and compared with: every configured model's
   *  endpoint, in the server's own spelling -- see `ModelSettingsView`.
   *  `providerName` is only what the sentence beside the checkbox says. */
  const providerAck = $derived(models.acknowledgement)
  /** Why a tick cannot be taken yet -- see `AgentAccessGrid`. */
  const ackUnavailable = $derived(
    providerAck
      ? null
      : models.error
        ? `Couldn’t check the AI settings: ${models.error}`
        : 'Checking AI settings…',
  )

  // ── Calendars ────────────────────────────────────────────────────────
  //
  // Only meaningful once calendar is actually on for the *saved* record --
  // `draft.services.calendar` is what a half-finished edit says, and
  // ticking it here does nothing until Save is pressed and a sync has
  // somewhere to read from.

  let addingCalendar = $state(false)
  /** Whether this way of signing in reaches a calendar at all: `has_calendars`
   *  in `account.rs`. A password opens Google's and Microsoft's mail only. */
  const hasCalendar = $derived(
    original?.auth.type === 'oAuth' ||
      !(original?.provider === 'google' || original?.provider === 'microsoft'),
  )

  /** An OAuth account signed in before calendar scopes existed needs a
   *  fresh consent before any of this can work at all. */
  const calendarScopesMissing = $derived.by(() => {
    if (!original || original.auth.type !== 'oAuth') return false
    const needed = accounts.preset(original.provider)?.oauth?.calendarScopes ?? []
    if (needed.length === 0) return false
    const have = new Set(original.auth.scopes)
    return needed.some((s) => !have.has(s))
  })

  let remoteCalendars = $state<RemoteCalendarInfo[] | null>(null)
  let remoteLoading = $state(false)
  let remoteError = $state<string | null>(null)
  let subscribingRemoteId = $state<string | null>(null)

  async function loadRemoteCalendars() {
    if (!original) return
    remoteLoading = true
    remoteError = null
    try {
      remoteCalendars = await api.listAccountCalendars(original.id)
    } catch (e) {
      remoteError = errorMessage(e)
    } finally {
      remoteLoading = false
    }
  }

  // Loaded once calendar is confirmed on and the account can actually reach
  // it -- not on every keystroke of the draft above.
  $effect(() => {
    if (
      original?.services.calendar &&
      !calendarScopesMissing &&
      remoteCalendars === null &&
      !remoteLoading
    ) {
      void loadRemoteCalendars()
    }
  })

  async function toggleRemoteCalendar(r: RemoteCalendarInfo) {
    if (!original || subscribingRemoteId || r.subscribed) return
    subscribingRemoteId = r.remoteId
    remoteError = null
    try {
      await api.subscribeAccountCalendar(original.id, r.remoteId)
      const found = remoteCalendars?.find((x) => x.remoteId === r.remoteId)
      if (found) found.subscribed = true
    } catch (e) {
      remoteError = errorMessage(e)
    } finally {
      subscribingRemoteId = null
    }
  }

  interface Draft {
    displayName: string
    signatureHtml: string
    identities: Identity[]
    services: { mail: boolean; calendar: boolean }
    capEnabled: boolean
    capMb: number
    imap: Endpoint
    smtp: Endpoint
    /** The sign-in name of a password account; `null` for OAuth. */
    username: string | null
  }

  /** The form as `account` would fill it -- what the sheet opens with, and
   *  what `dirty` holds the form up against. */
  function draftOf(account: Account): Draft {
    return {
      displayName: account.displayName,
      signatureHtml: account.signatureHtml ?? '',
      identities: account.identities.map((i) => ({ ...i })),
      services: { ...account.services },
      capEnabled: account.attachmentCapBytes != null,
      capMb: account.attachmentCapBytes ? Math.round(account.attachmentCapBytes / 1_048_576) : 25,
      imap: { ...account.imap },
      smtp: { ...account.smtp },
      username: account.auth.type === 'password' ? account.auth.username : null,
    }
  }

  let draft = $state<Draft | null>(null)
  // Populated once, the moment the account is first known -- a later change
  // to the underlying record (another window's edit) does not silently
  // discard whatever is half-typed here.
  $effect(() => {
    if (!draft && original) draft = draftOf(original)
  })

  /** Does the form say anything the saved record does not? What Save is
   *  greyed out on. `draftOf` builds both sides the same way, field for
   *  field and in the same order, so the two strings differ only where an
   *  edit does. */
  const dirty = $derived(
    !!draft &&
      !!original &&
      JSON.stringify($state.snapshot(draft)) !== JSON.stringify(draftOf(original)),
  )

  let saving = $state(false)
  let notice = $state<string | null>(null)
  let pendingRemove = $state(false)

  async function save() {
    if (!draft || !original) return
    saving = true
    notice = null
    /** The form as it was sent, to tell whether anything was typed while
     *  the save and the reload were under way. */
    const sent = JSON.stringify($state.snapshot(draft))
    try {
      // `$state.snapshot`: `...original` spreads a reactive record straight
      // from the store's list, and its nested fields (`imap`, `auth`,
      // `status`, the access grids) are Svelte proxies. See
      // `AddAccount.svelte`'s matching note -- unsnapshotted, this account
      // would save fine and then fail the next `list_accounts` silently.
      const account: Account = $state.snapshot({
        ...original,
        displayName: draft.displayName.trim() || original.address,
        signatureHtml: draft.signatureHtml,
        identities: draft.identities
          .map((i) => ({ ...i, name: i.name.trim(), address: i.address.trim() }))
          .filter((i) => i.address),
        services: { ...draft.services },
        attachmentCapBytes: draft.capEnabled ? draft.capMb * 1_048_576 : null,
        imap: { ...draft.imap, port: Number(draft.imap.port) },
        smtp: { ...draft.smtp, port: Number(draft.smtp.port) },
        auth:
          original.auth.type === 'password' && draft.username !== null
            ? { type: 'password', username: draft.username.trim() || original.address }
            : original.auth,
      })
      await api.saveAccount(account)
      await accounts.refresh()
      // Drawn afresh from what was just written, trims and all: the form
      // that was saved is the record now, and Save greys out again rather
      // than still seeing a trailing space as an edit.
      // Unless it was edited again in the meantime -- an IMAP reconnect can
      // make this slow -- in which case those keystrokes are kept, and Save
      // stays lit for them.
      const saved = accounts.account(id)
      if (saved && JSON.stringify($state.snapshot(draft)) === sent) draft = draftOf(saved)
      notice = 'Saved.'
      sendCheck = null
    } catch (e) {
      notice = errorMessage(e)
    } finally {
      saving = false
    }
  }

  // ── Servers ──────────────────────────────────────────────────────────
  //
  // Saved with the rest of the form. Changing them restarts the account's
  // sync, clears an error the old ones caused, and tries any send waiting to
  // be retried again at once (`save_account` in `accounts.rs`).

  /** Does the form say something other than what is saved? Check sending
   *  reads the saved settings, so it waits for Save. */
  const serversEdited = $derived.by(() => {
    if (!draft || !original) return false
    const same = (a: Endpoint, b: Endpoint) =>
      a.host.trim() === b.host.trim() && Number(a.port) === b.port && a.security === b.security
    const username = original.auth.type === 'password' ? original.auth.username : null
    return (
      !same(draft.imap, original.imap) ||
      !same(draft.smtp, original.smtp) ||
      (draft.username ?? null) !== username
    )
  })

  let checkingSend = $state(false)
  /** What Check sending found: the server's own words when it refused. */
  let sendCheck = $state<{ ok: boolean; text: string } | null>(null)

  async function checkSending() {
    if (!original) return
    checkingSend = true
    sendCheck = null
    try {
      await api.checkSending(original.id)
      sendCheck = { ok: true, text: `${original.smtp.host} accepted the sign-in.` }
    } catch (e) {
      sendCheck = { ok: false, text: errorMessage(e) }
    } finally {
      checkingSend = false
    }
  }

  function addIdentity() {
    if (!draft || !original) return
    draft.identities = [
      ...draft.identities,
      { name: '', address: original.address, signatureHtml: '' },
    ]
  }

  function removeIdentity(index: number) {
    if (!draft) return
    draft.identities = draft.identities.filter((_, i) => i !== index)
  }

  // ── How often every folder is re-checked ─────────────────────────────
  //
  // Applied the moment it is picked, the same as the agent-access grid: one
  // setting, one call -- and the backend runs a pass straight away on
  // saving, so a shorter interval is felt at once rather than after the old
  // one runs out.

  let syncSaving = $state(false)

  /** The saved interval, `null` for the default -- `1` included, which is
   *  the default spelled out. */
  const syncMinutes = $derived.by((): number | null => {
    const minutes = original?.syncMinutes
    return minutes != null && minutes > 1 ? minutes : null
  })
  /** The choice's own value: `SYNC_INTERVALS`' minutes as a string, `''`
   *  for the default. */
  const syncChoice = $derived(syncMinutes === null ? '' : String(syncMinutes))
  /** An interval saved by something other than this select -- the backend
   *  takes anything from 1 to 1440 -- is still shown, as itself, rather than
   *  the select silently reading as a choice that was never made. */
  const syncOther = $derived(
    syncMinutes !== null && !SYNC_INTERVALS.some((i) => i.minutes === syncMinutes)
      ? syncMinutes
      : null,
  )

  async function setSyncMinutes(value: string) {
    if (!original) return
    const parsed = Number(value)
    const minutes = value && parsed > 1 ? parsed : null
    syncSaving = true
    try {
      await api.saveAccount($state.snapshot({ ...original, syncMinutes: minutes }))
      await accounts.refresh()
    } catch (e) {
      notice = errorMessage(e)
    } finally {
      syncSaving = false
    }
  }

  // ── Which new mail raises a notification ─────────────────────────────
  //
  // Applied the moment it is picked, like the interval above.

  let notifySaving = $state(false)
  const notifyRule = $derived<MailNotify>(original ? mailNotifyOf(original) : { type: 'important' })
  const notifyHint = $derived(
    MAIL_NOTIFY_CHOICES.find((c) => c.type === notifyRule.type)?.hint ?? '',
  )
  /** A category of somebody's own is only ever filed under by a decision
   *  model, so with none on there is nothing to tick -- unless one was ticked
   *  while there was, which stays in view rather than staying in force unseen. */
  const ownCategories = $derived.by((): SortCategory[] => {
    const categories = sorting.sorting?.categories ?? []
    if (sorting.view?.decisionModel) return categories
    const rule = notifyRule
    return rule.type === 'categories' ? categories.filter((c) => rule.sorted.includes(c.id)) : []
  })

  $effect(() => {
    if (notifyRule.type === 'categories') void sorting.load()
  })

  /** The ticks somebody just left, for if they come back this visit. */
  let lastNotifyPick = $state<Extract<MailNotify, { type: 'categories' }> | null>(null)
  /** Bumped to draw the controls afresh from what is stored: a select or a box
   *  a failed save left showing the choice would say something untrue, and
   *  nothing changed for Svelte to redraw them over. */
  let notifyRedraw = $state(0)

  async function setMailNotify(mailNotify: MailNotify) {
    if (!original) return
    notifySaving = true
    try {
      if (notifyRule.type === 'categories') lastNotifyPick = notifyRule
      await api.saveAccount($state.snapshot({ ...original, mailNotify }))
      await accounts.refresh()
    } catch (e) {
      notice = errorMessage(e)
      notifyRedraw++
    } finally {
      notifySaving = false
    }
  }

  function toggleNotifyTab(tab: MailCategory, chosen: boolean) {
    if (notifyRule.type !== 'categories') return
    void setMailNotify({ ...notifyRule, tabs: withChosen(notifyRule.tabs, tab, chosen) })
  }

  function toggleNotifySorted(id: string, chosen: boolean) {
    if (notifyRule.type !== 'categories') return
    void setMailNotify({ ...notifyRule, sorted: withChosen(notifyRule.sorted, id, chosen) })
  }

  // ── Signing in again ─────────────────────────────────────────────────

  type SignInPhase = 'idle' | 'clientSecret' | 'waiting' | 'error' | 'cancelled' | 'success'
  let signInPhase = $state<SignInPhase>('idle')
  let signInError = $state<string | null>(null)
  let clientSecretInput = $state('')
  let passwordInput = $state('')
  let signIn = $state<OAuthSignInHandle | null>(null)
  let openedInBrowser = $state(true)
  /**
   * Scopes asked for on top of the account's own -- the preset's calendar
   * scopes, whenever calendar is switched on for the saved record. See the
   * plan's "scopes are asked for when a service is switched on, not all at
   * once." Both "Sign in again" and the calendar section's own button ask
   * for them: the calendar app's "sign in again to change events here"
   * sends people to whichever button they see first, and one that quietly
   * re-asked only for the account's old read-only grant left every
   * calendar exactly as locked as before.
   */
  let extraScopes = $state<string[]>([])

  // A household that holds this provider's registration signs an account in
  // without a client id or secret of its own: the server fills them in.
  let household = $state<{
    google: boolean
    microsoft: boolean
    clientIds: Record<string, string | undefined>
  }>({
    google: false,
    microsoft: false,
    clientIds: {},
  })
  void api
    .householdRegistrations()
    .then(
      (r) =>
        (household = {
          google: !!r.google,
          microsoft: !!r.microsoft,
          clientIds: { google: r.googleClientId, microsoft: r.microsoftClientId },
        }),
    )
    .catch(() => {})

  function needsSecret(wanted: boolean | undefined): boolean {
    if (!wanted) return false
    if (original?.auth.type !== 'oAuth') return true
    const which = householdProvider(original.auth.authUrl)
    if (original.auth.clientId) {
      // The household's own id: the server fills in its secret.
      return !(which !== null && original.auth.clientId === household.clientIds[which])
    }
    return !(which !== null && household[which])
  }

  function calendarScopesToAsk(): string[] {
    if (!original?.services.calendar) return []
    return accounts.preset(original.provider)?.oauth?.calendarScopes ?? []
  }

  async function runOAuthSignIn() {
    if (!original || original.auth.type !== 'oAuth') return
    signInPhase = 'waiting'
    signInError = null
    try {
      signIn = await beginAccountSignIn(original.id, {
        authUrl: original.auth.authUrl,
        tokenUrl: original.auth.tokenUrl,
        clientId: original.auth.clientId,
        clientSecret: clientSecretInput.trim() || undefined,
        // A copy, not the reactive array itself -- see the note on `save()`.
        scopes: [...new Set([...original.auth.scopes, ...extraScopes])],
        loginHint: original.address,
      })
    } catch (e) {
      signInError = errorMessage(e)
      signInPhase = 'error'
      return
    }
    openedInBrowser = await signIn.open()
    try {
      await signIn.finished
      await accounts.refresh()
      signInPhase = 'success'
    } catch (e) {
      // See `AddAccount.svelte`'s note: `signInPhase` can move to
      // `'cancelled'` from `cancelSignIn` while this await is in flight.
      if ((signInPhase as SignInPhase) !== 'cancelled') {
        signInError = errorMessage(e)
        signInPhase = 'error'
      }
    }
  }

  const SECURITY: { value: Endpoint['security']; label: string }[] = [
    { value: 'tls', label: 'TLS' },
    { value: 'startTls', label: 'STARTTLS' },
  ]

  function startSignIn() {
    if (!original) return
    extraScopes = calendarScopesToAsk()
    if (original.auth.type === 'oAuth') {
      const preset = accounts.preset(original.provider)
      clientSecretInput = ''
      signInPhase = needsSecret(preset?.needsClientSecret) ? 'clientSecret' : 'waiting'
      if (signInPhase === 'waiting') void runOAuthSignIn()
    } else {
      passwordInput = ''
      signInPhase = 'waiting'
    }
  }

  /** "Sign in again to allow calendar access": the same flow, with the
   *  preset's calendar scopes added to whatever the account already has. */
  function signInForCalendarAccess() {
    if (!original || original.auth.type !== 'oAuth') return
    // The flow -- a client secret to type, a link to open if no browser
    // came up, Cancel -- is drawn under Signing in, on General.
    sub = 'general'
    const preset = accounts.preset(original.provider)
    extraScopes = preset?.oauth?.calendarScopes ?? []
    clientSecretInput = ''
    signInPhase = needsSecret(preset?.needsClientSecret) ? 'clientSecret' : 'waiting'
    if (signInPhase === 'waiting') void runOAuthSignIn()
  }

  function cancelSignIn() {
    signIn?.cancel()
    signInPhase = 'cancelled'
  }

  async function submitPassword() {
    if (!original || !passwordInput.trim()) return
    signInError = null
    try {
      await api.saveAccountPassword(original.id, passwordInput)
      // See `AddAccount.svelte`'s note: `save_account_password` alone does
      // not move the status to `Ok`, so this does the matching write --
      // snapshotted for the same reason as `save()` above.
      await api.saveAccount($state.snapshot({ ...original, status: { type: 'ok' } }))
      await accounts.refresh()
      signInPhase = 'success'
    } catch (e) {
      signInError = errorMessage(e)
      signInPhase = 'error'
    }
  }

  // ── Tabs ─────────────────────────────────────────────────────────────

  type Sub = 'general' | 'mail' | 'servers' | 'calendars' | 'agents'

  /** Only the tabs with something to say for this account. Mail and
   *  Calendars follow the *saved* services, for the reason the calendar
   *  section above gives; Servers follows the draft, as its fields always
   *  have, since they are typed in before Save switches mail on. */
  const subTabs = $derived.by(() => {
    const tabs: { id: Sub; label: string }[] = [{ id: 'general', label: 'General' }]
    if (original?.services.mail) tabs.push({ id: 'mail', label: 'Mail' })
    if (original?.auth.type === 'password' && draft?.services.mail)
      tabs.push({ id: 'servers', label: 'Servers' })
    if (original?.services.calendar) tabs.push({ id: 'calendars', label: 'Calendars' })
    tabs.push({ id: 'agents', label: 'AI access' })
    return tabs
  })

  let sub = $state<Sub>('general')
  /** The tab actually showing: the one picked, unless it has gone -- Mail
   *  unticked and saved -- in which case General, rather than a strip with
   *  nothing selected over an empty body. */
  const shownSub = $derived(shownTab(subTabs, sub))

  // ── Removing ─────────────────────────────────────────────────────────

  async function confirmRemove() {
    pendingRemove = false
    if (!original) return
    const ok = await accounts.remove(original.id)
    if (ok) onclose()
  }
</script>

{#snippet foot()}
  <!-- Its short name on a phone, so the three buttons share one line. -->
  <button
    class="btn btn-ghost-danger"
    aria-label="Remove account"
    onclick={() => (pendingRemove = true)}>{phone.on ? 'Remove…' : 'Remove account…'}</button
  >
  <!-- The footer's spacer as well: see `.notice`. -->
  <span class="notice" role="status">{notice ?? ''}</span>
  <button class="btn" onclick={onclose}>Cancel</button>
  <button class="btn btn-primary" disabled={saving || !dirty} onclick={save}>
    {saving ? 'Saving…' : 'Save changes'}
  </button>
{/snippet}

<Sheet
  title={original?.address ?? 'Account'}
  label="Account"
  size="medium"
  sheetClass="account-sheet"
  {onclose}
  locked={signInPhase === 'waiting'}
  onsubmit={() => {
    if (dirty && !saving) void save()
  }}
  footer={original && draft ? foot : undefined}
>
  {#if !original || !draft}
    <div class="body"><Loading label="Loading account…" /></div>
  {:else}
    {@const st = statusLabel(original.status)}
    <div class="head">
      <p class="sub">
        {accounts.preset(original.provider)?.label ?? PROVIDER_LABELS[original.provider]}
      </p>
      <p class="status tone-{st.tone}">
        <span class="dot"></span>
        {st.label}{#if st.detail}<span>. {st.detail}</span>{/if}
      </p>
      <SubTabs
        tabs={subTabs}
        bind:value={() => shownSub, (v: Sub) => (sub = v)}
        label="Account sections"
      />
    </div>

    <div class="body">
      {#if shownSub === 'general'}
        <!-- First on the tab the sheet opens on: an account whose status
             above says it needs signing in should not have its button hidden
             behind another tab. -->
        <SettingsSection title="Signing in">
          {#if signInPhase === 'idle'}
            <ActionRow
              label={original.auth.type === 'oAuth' ? 'Sign in with the provider' : 'Password'}
              button="Sign in again"
              onclick={startSignIn}
            />
          {:else if signInPhase === 'clientSecret'}
            <div class="set-pad flow">
              <p>Enter the client secret again to continue. It can’t be shown once saved.</p>
              <input
                class="field"
                type="password"
                aria-label="Client secret"
                placeholder="Client secret"
                bind:value={clientSecretInput}
                use:focusOnMount
              />
              <div class="set-buttons end">
                <button class="btn" onclick={() => (signInPhase = 'idle')}>Cancel</button>
                <button class="btn btn-outline" onclick={() => void runOAuthSignIn()}>
                  Continue
                </button>
              </div>
            </div>
          {:else if signInPhase === 'waiting' && original.auth.type === 'password'}
            <div class="set-pad flow">
              <input
                class="field"
                type="password"
                aria-label="Password"
                placeholder="Password"
                bind:value={passwordInput}
                autocomplete="new-password"
                use:focusOnMount
              />
              <div class="set-buttons end">
                <button class="btn" onclick={() => (signInPhase = 'idle')}>Cancel</button>
                <button
                  class="btn btn-outline"
                  disabled={!passwordInput.trim()}
                  onclick={submitPassword}
                >
                  Save password
                </button>
              </div>
            </div>
          {:else if signInPhase === 'waiting'}
            <div class="set-pad flow">
              <p>
                {#if openedInBrowser}
                  Finish signing in in the browser window that just opened. If none did, open this
                  link:
                {:else if signIn}
                  Open this link in your browser to finish signing in:
                {/if}
              </p>
              {#if signIn}
                <SignInLink url={signIn.url} />
                {#if signIn.canPaste}
                  <PasteSignInAddress url={signIn.url} />
                {/if}
              {/if}
              <div class="set-buttons end">
                <button class="btn" onclick={cancelSignIn}>Cancel</button>
              </div>
            </div>
          {:else if signInPhase === 'success'}
            <div class="set-pad flow">
              {#if original.services.calendar && calendarScopesMissing}
                <p class="error">
                  Signed in, but without permission to change calendars. Sign in again and check the
                  calendar boxes too.
                </p>
                <div>
                  <button class="btn btn-outline" onclick={startSignIn}>Sign in again</button>
                </div>
              {:else}
                <p>Signed in.</p>
              {/if}
            </div>
          {:else if signInPhase === 'cancelled'}
            <ActionRow label="Canceled." button="Try again" onclick={startSignIn} />
          {:else if signInPhase === 'error'}
            <div class="set-pad flow">
              <p class="error" role="alert">{signInError}</p>
              <div><button class="btn btn-outline" onclick={startSignIn}>Try again</button></div>
            </div>
          {/if}
        </SettingsSection>

        <SettingsSection title="Account">
          <TextRow
            label="Display name"
            value={draft.displayName}
            oninput={(v: string) => draft && (draft.displayName = v)}
          />
        </SettingsSection>

        <SettingsSection title="Services" note="Save changes to see their tabs.">
          <SwitchRow
            label="Mail"
            checked={draft.services.mail}
            onchange={(on: boolean) => draft && (draft.services.mail = on)}
          />
          {#if hasCalendar}
            <SwitchRow
              label="Calendar"
              checked={draft.services.calendar}
              onchange={(on: boolean) => draft && (draft.services.calendar = on)}
            />
          {:else}
            <SettingRow
              label="Calendar"
              hint="A password brings only the mail. The calendar has a private address of its own."
            >
              <button class="btn btn-outline btn-sm" onclick={() => (addingCalendar = true)}
                >Add calendar</button
              >
            </SettingRow>
          {/if}
        </SettingsSection>
      {:else if shownSub === 'mail'}
        <SettingsSection title="New mail">
          <ChoiceRow
            label="Check for new mail"
            hint="Inbox mail usually arrives at once. Every folder is also checked this often."
            value={syncChoice}
            disabled={syncSaving}
            options={[
              ...SYNC_INTERVALS.map((i) => ({
                value: i.minutes === null ? '' : String(i.minutes),
                label: i.label,
              })),
              ...(syncOther
                ? [{ value: String(syncOther), label: `Every ${syncOther} minutes` }]
                : []),
            ]}
            onchange={(v: string) => void setSyncMinutes(v)}
          />
          {#key notifyRedraw}
            <ChoiceRow
              label="Notify me about"
              hint={notifyHint}
              value={notifyRule.type}
              disabled={notifySaving}
              options={MAIL_NOTIFY_CHOICES.map((c) => ({ value: c.type, label: c.label }))}
              onchange={(type: MailNotify['type']) =>
                void setMailNotify(mailNotifyForChoice(type, notifyRule, lastNotifyPick))}
            />
            {#if notifyRule.type === 'categories'}
              {@const rule = notifyRule}
              <div class="set-ticks" role="group" aria-label="Categories to notify about">
                {#each CATEGORY_TABS as tab (tab.key)}
                  <label>
                    <input
                      type="checkbox"
                      checked={rule.tabs.includes(tab.key)}
                      disabled={notifySaving}
                      onchange={(e) => toggleNotifyTab(tab.key, e.currentTarget.checked)}
                    />
                    {tab.label}
                  </label>
                {/each}
                {#each ownCategories as category (category.id)}
                  <label>
                    <input
                      type="checkbox"
                      checked={rule.sorted.includes(category.id)}
                      disabled={notifySaving}
                      onchange={(e) => toggleNotifySorted(category.id, e.currentTarget.checked)}
                    />
                    {category.name}
                  </label>
                {/each}
              </div>
            {/if}
          {/key}
        </SettingsSection>

        <SettingsSection
          title="Signature"
          info="Added to new messages, replies and forwards from this account. You can edit it in any one message."
        >
          <div class="set-pad">
            <SignatureField label="Signature" bind:value={draft.signatureHtml} />
          </div>
        </SettingsSection>

        <SettingsSection
          title="Other addresses"
          note="Other addresses you can send from, chosen in From."
          info="An address with no signature of its own uses the account’s."
        >
          {#each draft.identities as identity, i (i)}
            <div class="set-pad flow">
              <div class="identity">
                <input
                  class="field"
                  aria-label="Name"
                  placeholder="Name"
                  bind:value={identity.name}
                />
                <input
                  class="field"
                  aria-label="Address"
                  placeholder="Address"
                  bind:value={identity.address}
                />
                <button
                  class="btn btn-sm btn-ghost-danger"
                  aria-label="Remove this address"
                  onclick={() => removeIdentity(i)}>Remove</button
                >
              </div>
              <SignatureField
                label="This address’s signature"
                placeholder="Signature"
                bind:value={identity.signatureHtml}
              />
            </div>
          {/each}
          <div class="set-pad">
            <button class="btn btn-outline" onclick={addIdentity}>
              <Icon name="plus" size={13} /> Add address
            </button>
          </div>
        </SettingsSection>

        <SettingsSection title="Attachments">
          <SwitchRow
            label="Limit attachment size"
            hint="Bigger files stay with your provider and aren’t downloaded."
            checked={draft.capEnabled}
            onchange={(on: boolean) => draft && (draft.capEnabled = on)}
          />
          {#if draft.capEnabled}
            <SettingRow
              child
              label="Largest kept"
              for="detail-cap"
              hint={humanBytes(draft.capMb * 1_048_576)}
            >
              <input
                id="detail-cap"
                class="field set-number"
                type="number"
                min="1"
                bind:value={draft.capMb}
              />
              <span class="set-unit">MB</span>
            </SettingRow>
          {/if}
        </SettingsSection>
      {:else if shownSub === 'servers'}
        {#if !app.mayChangeDestinations}
          <div class="servers-note">
            <RemoteNote say={app.destinationNote('Server settings')} />
          </div>
        {/if}
        {#each [{ key: 'imap', label: 'Incoming (IMAP)' }, { key: 'smtp', label: 'Outgoing (SMTP)' }] as const as server (server.key)}
          <SettingsSection title={server.label}>
            <TextRow
              label="{server.label} server"
              disabled={!app.mayChangeDestinations}
              value={draft[server.key].host}
              oninput={(v: string) => draft && (draft[server.key].host = v)}
            />
            <SettingRow label="Port" for="detail-{server.key}-port">
              <input
                id="detail-{server.key}-port"
                class="field set-number"
                type="number"
                min="1"
                max="65535"
                disabled={!app.mayChangeDestinations}
                bind:value={draft[server.key].port}
              />
            </SettingRow>
            <ChoiceRow
              label="Security"
              disabled={!app.mayChangeDestinations}
              value={draft[server.key].security}
              options={SECURITY}
              onchange={(v: Endpoint['security']) => draft && (draft[server.key].security = v)}
            />
          </SettingsSection>
        {/each}
        <SettingsSection
          title="Connection"
          note="Most servers use 465 with TLS and 587 with STARTTLS."
          info="Saving reconnects and retries unsent messages."
        >
          {#if draft.username !== null}
            <TextRow
              label="Sign in as"
              autocomplete="username"
              value={draft.username}
              oninput={(v: string) => draft && (draft.username = v)}
            />
          {/if}
          <ActionRow
            label="Check sending"
            hint={serversEdited ? 'Save first. This checks the saved settings.' : null}
            button={checkingSend ? 'Checking…' : 'Check sending'}
            busy={checkingSend}
            disabled={serversEdited}
            onclick={checkSending}
          />
          {#if sendCheck}
            <p class="set-pad" class:set-problem={!sendCheck.ok} role="status">{sendCheck.text}</p>
          {/if}
        </SettingsSection>
      {:else if shownSub === 'calendars'}
        <SettingsSection title="Calendars">
          {#if calendarScopesMissing}
            <ActionRow
              label="Calendar access not yet allowed"
              button="Sign in again to allow calendar access"
              onclick={signInForCalendarAccess}
            />
          {:else if remoteLoading}
            <div class="set-pad"><Loading label="Loading calendars…" /></div>
          {:else if remoteError}
            <p class="set-pad set-problem" role="alert">{remoteError}</p>
          {:else if remoteCalendars && remoteCalendars.length === 0}
            <p class="set-pad set-empty">This account has no calendars.</p>
          {:else if remoteCalendars}
            <ul class="set-list" aria-label="Calendars">
              {#each remoteCalendars as r (r.remoteId)}
                <li>
                  <span class="remotedot" style="--c: {r.color ?? '#64748b'}" aria-hidden="true"
                  ></span>
                  <span class="set-item">{r.name}</span>
                  {#if r.subscribed}
                    <span class="set-unit">Added</span>
                  {:else}
                    <button
                      class="btn btn-sm btn-outline"
                      disabled={subscribingRemoteId === r.remoteId}
                      onclick={() => toggleRemoteCalendar(r)}
                    >
                      {subscribingRemoteId === r.remoteId ? 'Adding…' : 'Add'}
                    </button>
                  {/if}
                </li>
              {/each}
            </ul>
          {/if}
        </SettingsSection>
      {:else}
        <SettingsSection title="What AI may do">
          <div class="set-pad">
            <AgentAccessGrid
              assistantAccess={original.assistantAccess}
              mcpAccess={original.mcpAccess}
              {providerName}
              acknowledged={models.covers(original.assistantProviderAcknowledged)}
              {ackUnavailable}
              onchange={(caller: AgentCallerKind, access: AgentMailAccess) =>
                void accounts.setAccess(original.id, caller, access)}
              onacknowledge={(ack: boolean) =>
                (!ack || providerAck) &&
                void api
                  .saveAccount(
                    $state.snapshot({
                      ...original,
                      assistantProviderAcknowledged: ack ? providerAck : null,
                    }),
                  )
                  .then(() => accounts.refresh())
                  .catch((e) => {
                    notice = errorMessage(e)
                    void accounts.refresh()
                  })}
            />
          </div>
          <!-- Leaving closes the sheet, so not with edits unsaved: they would
               go without a word. -->
          <ActionRow
            label="AI features"
            hint={dirty
              ? 'Save or undo your changes first.'
              : 'Turned on there for all accounts. Each still needs “I understand” above.'}
            info="Sorting, drafts, summaries and writing help. Unless sorting runs on this computer, check “I understand” first."
            button="Open AI features"
            disabled={dirty}
            onclick={() => {
              panels.openSettings('ai')
              onclose()
            }}
          />
        </SettingsSection>
      {/if}
    </div>
  {/if}
</Sheet>

{#if pendingRemove && original}
  <ConfirmDialog
    title={'Remove ' + original.address + '?'}
    detail="The copy of its mail in your vault is deleted. Nothing changes at your email provider."
    confirmLabel="Remove account"
    onconfirm={confirmRemove}
    oncancel={() => (pendingRemove = false)}
  />
{/if}

{#if addingCalendar}<AddCalendar onclose={() => (addingCalendar = false)} />{/if}

<style>
  .servers-note {
    margin-bottom: var(--sp-5);
  }
  /* A fixed height rather than one fitted to the tab: switching from a short
     tab to a long one would otherwise grow the dialog under the pointer, and
     the footer with it. The address, the status and the tabs stay put and
     only the tab's own content scrolls, so the sheet's middle is a column
     whose scroller is `.body`. */
  :global(.sheet.account-sheet) {
    height: min(640px, calc(100dvh - var(--sp-10)));
  }
  :global([data-phone] .sheet.account-sheet) {
    height: 100dvh;
  }
  :global(.sheet.account-sheet > .sheet-body) {
    display: flex;
    flex-direction: column;
    overflow: hidden;
    padding: 0;
  }
  :global(.sheet.account-sheet > .sheet-head > h2) {
    overflow-wrap: anywhere;
  }

  .head {
    flex: none;
    padding: 0 var(--sp-5);
  }
  /* The shared strip's own gap is sized for a page; under a dialog's
     header it pushes the first field half a screen down. */
  .head :global(.subtabs) {
    margin-bottom: var(--sp-3);
  }

  /* Out to the sheet's edges, so the scrollbar sits at the rim rather than
     beside the fields. */
  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: var(--sp-1) var(--sp-5) var(--sp-5);
  }
  :global([data-phone]) .head,
  :global([data-phone]) .body {
    padding-inline: var(--sp-4);
  }

  .sub {
    margin: 0 0 var(--sp-2);
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }

  .status {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0 0 var(--sp-3);
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  .status .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--fg-faint);
  }
  .status.tone-warn .dot {
    background: var(--warning);
  }
  .status.tone-error .dot {
    background: var(--danger);
  }
  .status.tone-ok .dot {
    background: var(--success);
  }

  /* The sheet is narrower than a page, where a switch or a button would drop
     under its name. */
  .body :global(.set-row:has(.switch)) {
    flex-wrap: nowrap;
  }

  /* What a row is not: a sentence, a field and its buttons, stacked. */
  .flow {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .identity {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
    align-items: center;
  }
  .identity .field {
    flex: 1 1 10rem;
    min-width: 0;
  }
  .remotedot {
    width: 10px;
    height: 10px;
    flex: none;
    border-radius: 3px;
    background: var(--c);
  }

  /* The footer's spacer as well: an error from any part of the sheet lands
     here, between Remove and Save, where it is seen whichever tab is up. */
  .notice {
    flex: 1;
    min-width: 0;
    font-size: var(--text-sm);
    color: var(--fg-muted);
    overflow-wrap: anywhere;
  }
</style>

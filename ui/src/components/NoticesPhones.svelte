<!--
  Settings → Notices → How you're reached → Your phone: where notifications
  end up. In the phone app, the switch for this phone's own notifications;
  in the web app on a phone's home screen (or any browser), the button that
  subscribes it; everywhere, the list of phones and browsers that get them
  and whether each is reached, and the Apple push key the iPhone app is
  reached with. See `lib/push.svelte.ts`, `lib/phone-notify.svelte.ts` and
  `docs/plans/phone-notifications.md`.

  The key is a credential of the person's own: its text is read in the page,
  handed to the computer to hold, and dropped from the page at once.
-->
<script lang="ts">
  import { onMount } from 'svelte'
  import { isWeb } from '../lib/api'
  import { relativeTime } from '../lib/format'
  import { isIOS } from '../lib/platform'
  import { phoneNotify } from '../lib/phone-notify.svelte'
  import {
    cleanAppleId,
    isAppleId,
    keyIdFromFileName,
    keyLine,
    kindLabel,
    looksLikeKey,
    notReachedWhy,
    previewChoices,
    previewShown,
    stateLine,
    switchedOn,
    wantsKey,
  } from '../lib/phone-notify-text'
  import { push } from '../lib/push.svelte'
  import type { PushPhone, PushPreview } from '../lib/types'

  onMount(() => {
    void push.load()
    void phoneNotify.load()
  })

  const phoneName = isIOS() ? 'iPhone' : 'phone'
  const hasKey = $derived(push.appleKey === undefined ? null : push.appleKey !== null)
  const status = $derived(phoneNotify.status)
  const reached = $derived(push.phones.some((p) => p.kind === 'app' && p.reachable))
  const keySection = $derived(wantsKey(push.phones, status, push.appleKey != null))

  /** Which row is this phone or browser. */
  const thisId = $derived(status?.phone ?? push.thisId)

  /**
   * Whether a row can be removed. This phone's own entry is put back the
   * next time the app opens while its switch is on, so here the switch is
   * the way.
   */
  function removable(phone: PushPhone): boolean {
    return !(phone.id === status?.phone && status !== null && switchedOn(status))
  }

  // ── The Apple push key form ──
  let replacing = $state(false)
  let keyText = $state('')
  let keyId = $state('')
  let teamId = $state('')
  let fileName = $state('')
  let formError = $state<string | null>(null)

  const showForm = $derived(push.appleKey === null || replacing)
  const canSave = $derived(
    !push.savingKey && looksLikeKey(keyText) && isAppleId(keyId) && isAppleId(teamId),
  )

  async function chooseFile(e: Event & { currentTarget: HTMLInputElement }) {
    const file = e.currentTarget.files?.[0]
    e.currentTarget.value = ''
    if (!file) return
    formError = null
    try {
      const text = await file.text()
      if (!looksLikeKey(text)) {
        formError = 'That file does not look like an Apple key (a .p8 file).'
        return
      }
      keyText = text
      fileName = file.name
      keyId = keyIdFromFileName(file.name) || keyId
    } catch {
      formError = 'That file could not be read.'
    }
  }

  async function saveKey() {
    if (!canSave) return
    formError = null
    const saved = await push.saveKey(keyText, cleanAppleId(keyId), cleanAppleId(teamId))
    if (!saved) return
    // The key's text is the computer's now; none of it stays here.
    keyText = ''
    keyId = ''
    teamId = ''
    fileName = ''
    replacing = false
  }

  function cancelReplace() {
    keyText = ''
    keyId = ''
    teamId = ''
    fileName = ''
    formError = null
    push.keyError = null
    replacing = false
  }
</script>

<section>
  <h3 class="eyebrow">Your phone</h3>
  <p class="hint">
    Jatayu sends notifications to your phone — the app, or the web app on its Home Screen — and
    rings it when it needs to talk. What reaches this computer reaches your phone too while you are
    away from the desk.
  </p>

  {#if phoneNotify.here}
    {#if status}
      <label class="check-row" class:disabled={phoneNotify.busy || !status.supported}>
        <input
          type="checkbox"
          checked={switchedOn(status)}
          disabled={phoneNotify.busy || !status.supported}
          onchange={(e) => void phoneNotify.set(e.currentTarget.checked)}
        />
        <span>
          <b>Notifications on this {phoneName}</b>
          <small>{stateLine(status, isIOS(), hasKey)}</small>
        </span>
      </label>
    {/if}
    {#if status && status.supported && status.on}
      <label class="field-label" for="phone-preview">What notifications show</label>
      <select
        id="phone-preview"
        class="field"
        disabled={phoneNotify.busy}
        value={previewShown(status.preview, status.push)}
        onchange={(e) => void phoneNotify.setPreview(e.currentTarget.value as PushPreview)}
      >
        {#each previewChoices(status.push) as choice (choice.value)}
          <option value={choice.value}>{choice.label}</option>
        {/each}
      </select>
      {#if status.push}
        <p class="hint">Private ones are about mail, health, money and your accounts.</p>
        <label class="check-row" class:disabled={phoneNotify.busy}>
          <input
            type="checkbox"
            checked={status.reminders}
            disabled={phoneNotify.busy}
            onchange={(e) => void phoneNotify.setReminders(e.currentTarget.checked)}
          />
          <span>
            <b>Reminders and events even when your computer is off</b>
            <small>
              This {phoneName} keeps the next three days. Open Jatayu here now and then: what changes
              on your computer reaches it then.
            </small>
          </span>
        </label>
      {/if}
    {/if}
    {#if phoneNotify.error}<p class="error" role="alert">{phoneNotify.error}</p>{/if}
  {:else if isWeb}
    {#if push.needsHomeScreen}
      <p class="note">
        On an iPhone or iPad, notifications work only in the app added to the Home Screen: tap
        Share, then <b>Add to Home Screen</b>, and open Jatayu from there.
      </p>
    {:else if !push.supported}
      <p class="note">This browser cannot take notifications from the web app.</p>
    {:else if push.on}
      <div class="row">
        <span class="state">Notifications are on for this device.</span>
        <button
          class="btn btn-sm"
          disabled={push.busy}
          onclick={() => void push.test(push.thisId ?? undefined)}>Send a test</button
        >
        <button
          class="btn btn-sm btn-outline"
          disabled={push.busy}
          onclick={() => void push.disable()}>Turn off</button
        >
      </div>
    {:else}
      <div class="row">
        <button class="btn btn-primary" disabled={push.busy} onclick={() => void push.enable()}
          >{push.busy ? 'Turning on…' : 'Turn on notifications for this device'}</button
        >
      </div>
    {/if}
  {/if}

  {#if push.error}<p class="error" role="alert">{push.error}</p>{/if}
  {#if push.sent}<p class="said" role="status">{push.sent}</p>{/if}

  {#if push.phones.length > 0}
    <ul class="phones">
      {#each push.phones as phone (phone.id)}
        {@const why = notReachedWhy(phone, hasKey)}
        <li>
          <span class="name">
            {phone.label}
            {#if phone.id === thisId}<small>(this one)</small>{/if}
          </span>
          <small class="kind">{kindLabel(phone)}</small>
          <small class="when" class:warn={why !== null}>
            {#if why}{why}{:else}{phone.lastOk
                ? `last reached ${relativeTime(phone.lastOk)}`
                : 'not reached yet'}{/if}
          </small>
          {#if phone.kind === 'web' && phone.preview}
            <select
              class="field preview"
              aria-label="What notifications show on {phone.label}"
              value={phone.preview}
              onchange={(e) => void push.setPreview(phone.id, e.currentTarget.value as PushPreview)}
            >
              {#each previewChoices(true) as choice (choice.value)}
                <option value={choice.value}>{choice.label}</option>
              {/each}
            </select>
          {/if}
          <button class="btn btn-sm btn-outline" onclick={() => void push.test(phone.id)}
            >Send a test</button
          >
          {#if removable(phone)}
            <button
              class="btn btn-sm btn-outline"
              title={phone.kind === 'app'
                ? 'It comes back when Jatayu opens on that phone, unless notifications are turned off there'
                : undefined}
              onclick={() => void push.remove(phone.id)}>Remove</button
            >
          {/if}
        </li>
      {/each}
    </ul>
    {#if reached}
      <p class="hint">
        Notices, questions and results go to your phone first. When it can’t be reached they wait in
        the app, and go by email if an account is chosen below.
      </p>
    {/if}
  {:else if !isWeb && !phoneNotify.here}
    <p class="hint">
      No phone has them yet. Turn them on in the Jatayu app on your phone, or open Jatayu in your
      phone’s browser over your tailnet, add it to the Home Screen, and turn them on in this same
      place there.
    </p>
  {/if}

  {#if keySection && push.appleKey !== undefined}
    <h3 class="eyebrow key-head">Apple push key</h3>
    {#if push.appleKey && !replacing}
      <div class="row">
        <span class="state">{keyLine(push.appleKey)}</span>
        <button class="btn btn-sm btn-outline" onclick={() => (replacing = true)}>Replace</button>
        <button class="btn btn-sm btn-outline" onclick={() => void push.clearKey()}>Remove</button>
      </div>
    {/if}
    {#if showForm}
      <p class="hint">
        Apple delivers the notifications to the iPhone app, and asks for a key of your own to do it.
        Make one at developer.apple.com → Certificates, Identifiers &amp; Profiles → Keys → +, tick <b
          >Apple Push Notifications service</b
        >, and download the .p8 file. Your Team ID is under Membership details on the same site.
      </p>
      <div class="form">
        <label class="field-label" for="apple-key-file">The .p8 file</label>
        <div class="row">
          <input
            id="apple-key-file"
            type="file"
            accept=".p8,application/octet-stream,text/plain"
            onchange={(e) => void chooseFile(e)}
          />
          {#if fileName}<small class="muted">{fileName}</small>{/if}
        </div>
        <label class="field-label" for="apple-key-text">Or paste its text</label>
        <textarea
          id="apple-key-text"
          class="field"
          rows="4"
          autocomplete="off"
          autocapitalize="off"
          spellcheck="false"
          placeholder="-----BEGIN PRIVATE KEY-----"
          bind:value={keyText}
        ></textarea>
        <label class="field-label" for="apple-key-id">Key ID</label>
        <input
          id="apple-key-id"
          class="field"
          autocomplete="off"
          autocapitalize="characters"
          spellcheck="false"
          maxlength="10"
          placeholder="ABCDE12345"
          bind:value={keyId}
        />
        <label class="field-label" for="apple-team-id">Team ID</label>
        <input
          id="apple-team-id"
          class="field"
          autocomplete="off"
          autocapitalize="characters"
          spellcheck="false"
          maxlength="10"
          placeholder="ABCDE12345"
          bind:value={teamId}
        />
        {#if formError ?? push.keyError}
          <p class="error" role="alert">{formError ?? push.keyError}</p>
        {/if}
        <div class="row actions">
          {#if replacing}
            <button class="btn btn-outline" onclick={cancelReplace}>Cancel</button>
          {/if}
          <button class="btn btn-primary" disabled={!canSave} onclick={() => void saveKey()}
            >{push.savingKey ? 'Saving…' : 'Save'}</button
          >
        </div>
      </div>
    {/if}
    <p class="hint">
      Sent with your own key, a notification’s title and words can be read by Apple. Choose what
      they show on the phone itself.
    </p>
  {/if}
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
  }
  .state {
    margin-right: auto;
  }
  .note,
  .said {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  .error {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--danger);
  }
  .phones {
    display: grid;
    gap: var(--sp-2);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .phones li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
  }
  .name {
    font-weight: 560;
  }
  .when {
    margin-right: auto;
    color: var(--fg-muted);
  }
  .preview {
    width: auto;
    max-width: 100%;
  }
  .actions {
    justify-content: flex-end;
  }
  .kind {
    color: var(--fg-subtle);
  }
  .when.warn {
    color: color-mix(in oklab, var(--warning) 70%, var(--fg));
  }
  .key-head {
    margin-top: var(--sp-3);
  }
  .form {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    min-width: 0;
  }
  .form input[type='file'] {
    max-width: 100%;
    min-width: 0;
  }
  .muted {
    color: var(--fg-muted);
    overflow-wrap: anywhere;
  }
</style>

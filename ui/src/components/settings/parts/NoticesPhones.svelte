<!--
  Settings → Notifications → Your phones: where notifications
  end up. In the phone app, the switch for this phone's own notifications;
  in the web app on a phone's home screen (or any browser), the button that
  subscribes it; everywhere, the list of phones and browsers that get them
  and whether each is reached, and the Apple push key the iPhone app is
  reached with. See `lib/phone/push.svelte.ts`, `lib/phone/phone-notify.svelte.ts` and
  `docs/plans/phone-notifications.md`.

  The key is a credential of the person's own: its text is read in the page,
  handed to the computer to hold, and dropped from the page at once.
-->
<script lang="ts">
  import { onMount } from 'svelte'
  import { isWeb } from '../../../lib/api'
  import { relativeTime } from '../../../lib/format'
  import { isIOS } from '../../../lib/platform'
  import { phoneNotify } from '../../../lib/phone/phone-notify.svelte'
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
  } from '../../../lib/phone/phone-notify-text'
  import { push } from '../../../lib/phone/push.svelte'
  import type { PushPhone, PushPreview } from '../../../lib/types'
  import Advanced from '../Advanced.svelte'
  import Choice from '../Choice.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import SettingRow from '../SettingRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'

  onMount(() => {
    void push.load()
    void phoneNotify.load()
  })

  const phoneName = isIOS() ? 'iPhone' : 'phone'
  const hasKey = $derived(push.appleKey === undefined ? null : push.appleKey !== null)
  const status = $derived(phoneNotify.status)
  const reached = $derived(push.phones.some((p) => p.kind === 'app' && p.reachable))
  const keySection = $derived(wantsKey(push.phones, status, push.appleKey != null))
  /** An iPhone app is waiting for the key, so the form is not folded away. */
  const keyNeeded = $derived(
    push.appleKey === null && push.phones.some((p) => p.kind === 'app' && !p.reachable),
  )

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

  // A menu keeps showing what was picked, so after a refused change the choice
  // is drawn again from what is stored.
  let redraw = $state(0)

  async function setThisPreview(preview: PushPreview) {
    await phoneNotify.setPreview(preview)
    if (phoneNotify.error) redraw += 1
  }

  async function setPreview(id: string, preview: PushPreview) {
    await push.setPreview(id, preview)
    if (push.error) redraw += 1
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

<SettingsSection
  title="Your phones"
  note={reached
    ? 'Notices, questions and results go to your phone first.'
    : 'Jatayu sends notifications to your phone, and rings it when it needs to talk.'}
  info="The app, or the web app on its Home Screen. What reaches this computer reaches it too while you are away. Unreachable, things wait in the app, and go by email if an account is chosen under Sources."
>
  {#if phoneNotify.here}
    {#if status}
      <SwitchRow
        label="Notifications on this {phoneName}"
        hint={stateLine(status, isIOS(), hasKey)}
        checked={switchedOn(status)}
        disabled={phoneNotify.busy || !status.supported}
        onchange={(on: boolean) => phoneNotify.set(on)}
      />
    {/if}
    {#if status && status.supported && status.on}
      {#key redraw}
        <ChoiceRow
          child
          label="What notifications show"
          hint={status.push
            ? 'Private ones are about mail, health, money and your accounts.'
            : null}
          value={previewShown(status.preview, status.push)}
          options={previewChoices(status.push)}
          disabled={phoneNotify.busy}
          onchange={setThisPreview}
        />
      {/key}
      {#if status.push}
        <SwitchRow
          child
          label="Reminders and events even when your computer is off"
          hint="This {phoneName} keeps the next three days. Open Jatayu here now and then."
          info="What changes on your computer reaches this {phoneName} when you next open Jatayu on it."
          checked={status.reminders}
          disabled={phoneNotify.busy}
          onchange={(on: boolean) => phoneNotify.setReminders(on)}
        />
      {/if}
    {/if}
    {#if phoneNotify.error}<p class="set-pad set-problem" role="alert">{phoneNotify.error}</p>{/if}
  {:else if isWeb}
    {#if push.needsHomeScreen}
      <p class="set-pad">
        On an iPhone or iPad, notifications work only in the app added to the Home Screen: tap
        Share, then <b>Add to Home Screen</b>, and open Jatayu from there.
      </p>
    {:else if !push.supported}
      <p class="set-pad">This browser cannot take notifications from the web app.</p>
    {:else if push.on}
      <SettingRow label="Notifications are on for this device.">
        <button
          class="btn btn-sm btn-outline"
          disabled={push.busy}
          onclick={() => void push.test(push.thisId ?? undefined)}>Send a test</button
        >
        <button class="btn btn-sm" disabled={push.busy} onclick={() => void push.disable()}
          >Turn off</button
        >
      </SettingRow>
    {:else}
      <div class="set-pad">
        <button class="btn btn-primary" disabled={push.busy} onclick={() => void push.enable()}
          >{push.busy ? 'Turning on…' : 'Turn on notifications for this device'}</button
        >
      </div>
    {/if}
  {/if}

  {#if push.error}<p class="set-pad set-problem" role="alert">{push.error}</p>{/if}
  {#if push.sent}<p class="set-pad" role="status">{push.sent}</p>{/if}

  {#if push.phones.length > 0}
    <ul class="set-list" aria-label="Phones and browsers">
      {#each push.phones as phone (phone.id)}
        {@const why = notReachedWhy(phone, hasKey)}
        <li class="phone">
          <span class="set-item">
            <b>{phone.label}</b>
            {#if phone.id === thisId}<small>(this one)</small>{/if}
            <small class="kind">{kindLabel(phone)}</small>
            <small class="when" class:warn={why !== null}>
              {#if why}{why}{:else}{phone.lastOk
                  ? `last reached ${relativeTime(phone.lastOk)}`
                  : 'not reached yet'}{/if}
            </small>
          </span>
          <span class="set-buttons">
            {#if phone.kind === 'web' && phone.preview}
              {#key redraw}
                <Choice
                  label="What notifications show on {phone.label}"
                  value={phone.preview}
                  options={previewChoices(true)}
                  onchange={(preview: PushPreview) => setPreview(phone.id, preview)}
                />
              {/key}
            {/if}
            <button class="btn btn-sm btn-outline" onclick={() => void push.test(phone.id)}
              >Send a test</button
            >
            {#if removable(phone)}
              <button
                class="btn btn-sm btn-ghost-danger"
                title={phone.kind === 'app'
                  ? 'It comes back when Jatayu opens on that phone, unless notifications are turned off there'
                  : undefined}
                onclick={() => void push.remove(phone.id)}>Remove</button
              >
            {/if}
          </span>
        </li>
      {/each}
    </ul>
  {:else if !isWeb && !phoneNotify.here}
    <p class="set-pad">
      No phone has them yet. Turn them on in the Jatayu app on your phone, or open Jatayu in your
      phone’s browser over your tailnet, add it to the Home Screen, and turn them on in this same
      place there.
    </p>
  {/if}

  {#if keySection && push.appleKey !== undefined}
    <Advanced label="Apple push key" open={keyNeeded}>
      {#if push.appleKey && !replacing}
        <SettingRow label={keyLine(push.appleKey)}>
          <button class="btn btn-sm btn-outline" onclick={() => (replacing = true)}>Replace</button>
          <button class="btn btn-sm btn-ghost-danger" onclick={() => void push.clearKey()}
            >Remove</button
          >
        </SettingRow>
      {/if}
      <p class="set-pad">
        Sent with your own key, a notification’s title and words can be read by Apple. Choose what
        they show on the phone itself.
      </p>
      {#if showForm}
        <SettingRow
          label="Your own key"
          hint="Apple asks for one to deliver notifications to the iPhone app."
          info="At developer.apple.com: Certificates, Identifiers & Profiles, Keys, +. Tick Apple Push Notifications service and download the .p8 file. Your Team ID is under Membership details."
        />
        <div class="set-pad form">
          <label class="field-label" for="apple-key-file">The .p8 file</label>
          <input
            id="apple-key-file"
            type="file"
            accept=".p8,application/octet-stream,text/plain"
            onchange={(e) => void chooseFile(e)}
          />
          {#if fileName}<small class="muted">{fileName}</small>{/if}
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
            <p class="set-problem" role="alert">{formError ?? push.keyError}</p>
          {/if}
          <span class="set-buttons end">
            {#if replacing}
              <button class="btn" onclick={cancelReplace}>Cancel</button>
            {/if}
            <button class="btn btn-primary" disabled={!canSave} onclick={() => void saveKey()}
              >{push.savingKey ? 'Saving…' : 'Save'}</button
            >
          </span>
        </div>
      {/if}
    </Advanced>
  {/if}
</SettingsSection>

<style>
  .phone {
    flex-wrap: wrap;
  }
  .phone .set-item {
    flex-basis: 12rem;
  }
  .kind {
    color: var(--fg-subtle);
    margin-left: var(--sp-2);
  }
  .when {
    display: block;
    color: var(--fg-muted);
  }
  .when.warn {
    color: color-mix(in oklab, var(--warning) 70%, var(--fg));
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

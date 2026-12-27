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
  import { handheld, isIOS } from '../../../lib/platform'
  import { phoneNotify } from '../../../lib/phone/phone-notify.svelte'
  import {
    cleanAppleId,
    isApp,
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

  const phoneName = handheld()
  const hasKey = $derived(push.appleKey === undefined ? null : push.appleKey !== null)
  const status = $derived(phoneNotify.status)
  const reached = $derived(push.phones.some((p) => isApp(p) && p.reachable))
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
        formError = 'That file doesn’t look like an Apple key. Choose the .p8 file.'
        return
      }
      keyText = text
      fileName = file.name
      keyId = keyIdFromFileName(file.name) || keyId
    } catch {
      formError = 'That file couldn’t be read. Choose it again.'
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
    ? 'Notifications and questions go to your phone first.'
    : 'Jatayu sends notifications to your phone, and rings it when it needs to talk.'}
  info="Use the phone app, or the web app added to its Home Screen. If it can’t be reached, Jatayu can email you (see Sources)."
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
          hint="Private means mail, health, money and your accounts."
          value={previewShown(status.preview)}
          options={previewChoices()}
          disabled={phoneNotify.busy}
          onchange={setThisPreview}
        />
      {/key}
      {#if status.push || status.own}
        <SwitchRow
          child
          label={status.own
            ? 'Reminders while Jatayu is closed'
            : 'Reminders and events even when your computer is off'}
          hint={status.own
            ? `This ${phoneName} keeps the next three days.`
            : `This ${phoneName} keeps the next three days. Open Jatayu now and then to refresh them.`}
          info={status.own
            ? undefined
            : `What changes on your computer reaches this ${phoneName} when you next open Jatayu on it.`}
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
      <p class="set-pad">This browser can’t show notifications. Try another browser.</p>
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
        <button class="btn btn-outline" disabled={push.busy} onclick={() => void push.enable()}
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
                  options={previewChoices()}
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
                title={isApp(phone)
                  ? 'Comes back if Jatayu opens there with notifications on'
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
      No phone gets notifications yet. Open Jatayu on your phone and turn them on here.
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
        With your own key, Apple can read a notification’s text. Choose what they show on the phone.
      </p>
      {#if showForm}
        <SettingRow
          label="Your own key"
          hint="Apple asks for one to deliver notifications to the iPhone app."
          info="At developer.apple.com: Certificates, Identifiers & Profiles, Keys, +. Check Apple Push Notifications service and download the .p8 file. Your Team ID is under Membership details."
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
            <button class="btn btn-outline" disabled={!canSave} onclick={() => void saveKey()}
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

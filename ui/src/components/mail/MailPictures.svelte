<script lang="ts">
  // Settings → Mail → Pictures: whose remote pictures load without asking.
  //
  // The standing allow-list `allow_remote_images {sender|domain}` writes to,
  // read back here so a person can see, and undo, what they let load
  // without having to remember which message it was on. Vault-wide, like
  // the command itself -- not a per-account list, since a sender is a
  // sender whichever inbox it turned up in.

  import { errorMessage } from '../../lib/errors'
  import * as mailApi from '../../lib/mail/mail-api'
  import { app } from '../../lib/state.svelte'
  import type { RemoteImageAllowances } from '../../lib/types'
  import Loading from '../ui/Loading.svelte'
  import SettingsSection from '../settings/SettingsSection.svelte'
  import SwitchRow from '../settings/SwitchRow.svelte'

  let remoteImages = $state<RemoteImageAllowances | null>(null)
  let remoteImagesError = $state<string | null>(null)

  async function loadRemoteImages() {
    try {
      remoteImages = await mailApi.listRemoteImageAllowances()
    } catch (e) {
      remoteImagesError = errorMessage(e)
    }
  }
  $effect(() => {
    if (app.canShow('mail')) void loadRemoteImages()
  })

  async function revokeSender(sender: string) {
    try {
      await mailApi.revokeRemoteImageAllowance({ sender })
      await loadRemoteImages()
    } catch (e) {
      remoteImagesError = errorMessage(e)
    }
  }
  async function setAutomatic(on: boolean) {
    try {
      await mailApi.setAutomaticRemoteImages(on)
    } catch (e) {
      remoteImagesError = errorMessage(e)
    }
    await loadRemoteImages()
  }
  async function revokeDomain(domain: string) {
    try {
      await mailApi.revokeRemoteImageAllowance({ domain })
      await loadRemoteImages()
    } catch (e) {
      remoteImagesError = errorMessage(e)
    }
  }

  const allowed = $derived(
    remoteImages
      ? [
          ...remoteImages.companies.map((name) => ({ kind: 'Company', name })),
          ...remoteImages.senders.map((name) => ({ kind: 'Sender', name })),
          ...remoteImages.domains.map((name) => ({ kind: 'Domain', name })),
        ]
      : [],
  )
</script>

{#if app.canShow('mail')}
  <SettingsSection
    title="Pictures in mail"
    info="Whose pictures load without asking, in every account. Removing one hides them again, unless its company is listed too. A removed company isn’t recognized again."
  >
    {#if remoteImages}
      <SwitchRow
        label="Show pictures from established companies"
        hint="Pictures from well-known companies load by themselves. The sender can tell that you opened the mail."
        info="Your AI provider never gets the address, the subject or the message."
        checked={remoteImages.automatic}
        onchange={setAutomatic}
      />
      <p class="set-pad">
        Jatayu asks your AI provider about each company once, sending only its domain.
      </p>
    {/if}
    {#if remoteImagesError}
      <p class="set-pad set-problem" role="alert">{remoteImagesError}</p>
    {:else if !remoteImages}
      <div class="set-pad"><Loading /></div>
    {:else if allowed.length === 0}
      <p class="set-pad set-empty">Nothing has been allowed yet.</p>
    {:else}
      <ul class="set-list" aria-label="Allowed to load pictures">
        {#each allowed as a (`${a.kind}:${a.name}`)}
          <li>
            <span class="set-item">{a.name}<small class="set-kind">{a.kind}</small></span>
            <button
              type="button"
              class="btn btn-sm btn-ghost-danger"
              aria-label="Remove {a.name}"
              onclick={() =>
                void (a.kind === 'Sender' ? revokeSender(a.name) : revokeDomain(a.name))}
              >Remove</button
            >
          </li>
        {/each}
      </ul>
    {/if}
  </SettingsSection>
{/if}

<style>
  .set-kind {
    display: block;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
</style>

<script lang="ts">
  // Where this computer's own models run: in Jatayu, which can then answer
  // other programs with them, or on a model server. It is about the computer
  // and not the vault, so it saves at once and is no part of the page's Save.
  // See `docs/plans/model-server.md`.
  import { api } from '../../../lib/api'
  import { errorMessage } from '../../../lib/errors'
  import { models } from '../../../lib/models/models.svelte'
  import type { ModelPlace } from '../../../lib/types'
  import { notify } from '../../../lib/ui/notify.svelte'
  import ActionRow from '../ActionRow.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import FactRow from '../FactRow.svelte'
  import SecretRow from '../SecretRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'
  import TextRow from '../TextRow.svelte'

  let place = $state<ModelPlace | null>(null)
  let busy = $state(false)
  let error = $state<string | null>(null)
  /** A model server was picked and is not in use yet: its address is asked for. */
  let choosing = $state(false)
  let url = $state('')
  let key = $state('')
  let copied = $state<'address' | 'key' | null>(null)

  const on = $derived(choosing || place?.server ? 'server' : 'jatayu')
  const problem = $derived(error ?? place?.problem ?? null)

  async function load() {
    try {
      place = await api.modelPlace()
    } catch {
      // No shell to ask: the card stays out.
    }
  }
  void load()

  /** Whether it was done; if not, `error` says why. */
  async function run(work: () => Promise<ModelPlace>): Promise<boolean> {
    busy = true
    error = null
    try {
      place = await work()
      return true
    } catch (e) {
      error = errorMessage(e)
      return false
    } finally {
      busy = false
    }
  }

  async function use(address: string | null) {
    if (!(await run(() => api.useModelServer(address, key.trim() || null)))) return
    choosing = false
    url = key = ''
    // What is downloaded there is not what is downloaded here.
    await models.movedPlace()
  }

  function pick(where: 'jatayu' | 'server') {
    error = null
    choosing = where === 'server' && !place?.server
    if (where === 'jatayu' && place?.server) void use(null)
  }

  async function copy(what: 'address' | 'key', text: string) {
    try {
      await navigator.clipboard.writeText(text)
      copied = what
      setTimeout(() => (copied = null), 2000)
    } catch {
      notify.error('Couldn’t copy it. Select the text and copy it yourself.')
    }
  }
</script>

{#if place}
  <SettingsSection
    title="Where models run"
    info="The sorting, speech, voice and image models you download. A model server is another computer, or a container on this one, that runs them for Jatayu. Models from an AI provider are not affected."
  >
    <ChoiceRow
      label="Downloaded models run"
      hint={on === 'server'
        ? 'What is heard, said, sorted or drawn is sent to it, without encryption on plain http.'
        : 'On this computer, so nothing leaves it.'}
      value={on}
      options={[
        { value: 'jatayu', label: 'In Jatayu' },
        { value: 'server', label: 'On a model server' },
      ]}
      disabled={busy}
      onchange={pick}
    />

    {#if on === 'server' && place.server && !choosing}
      <FactRow label="Model server" child><code>{place.server}</code></FactRow>
    {:else if on === 'server'}
      <form
        onsubmit={(e) => {
          e.preventDefault()
          if (url.trim() && !busy) void use(url)
        }}
      >
        <TextRow
          label="Address"
          type="url"
          value={url}
          placeholder="http://studio.local:7396"
          disabled={busy}
          oninput={(v: string) => (url = v)}
        />
        <SecretRow
          label="Key"
          hint="On that computer, “jatayu-model-server key” shows it."
          value={key}
          disabled={busy}
          oninput={(v: string) => (key = v)}
        />
        <div class="set-pad">
          <button class="btn btn-outline" type="submit" disabled={busy || !url.trim()}>
            {#if busy}<span class="spinner"></span>{/if}
            Use this server
          </button>
        </div>
      </form>
    {:else}
      <SwitchRow
        label="Let other programs use them"
        hint="Only programs on this computer, and only with the key."
        info="Any program that can use OpenAI’s API for speech, voice, pictures or decisions. One that asks for a model you don’t have gets the one Jatayu uses. It works while Jatayu is running, also when your vault is locked."
        checked={place.shared}
        disabled={busy}
        onchange={(share: boolean) => run(() => api.shareModels(share))}
      />
      {#if place.askAt && place.key}
        {@const { askAt, key: secret } = place}
        <FactRow label="Address" child>
          <span class="told">
            <code>{askAt}</code>
            <button class="btn btn-sm btn-outline" onclick={() => void copy('address', askAt)}>
              {copied === 'address' ? 'Copied' : 'Copy'}
            </button>
          </span>
        </FactRow>
        <FactRow label="Key" child>
          <span class="told">
            <code>{secret.slice(0, 13)}…</code>
            <button
              class="btn btn-sm btn-outline"
              aria-label="Copy key"
              onclick={() => void copy('key', secret)}
            >
              {copied === 'key' ? 'Copied' : 'Copy'}
            </button>
          </span>
        </FactRow>
        <ActionRow
          label="New key"
          hint="The one you have stops working at once."
          button="Make a new key"
          {busy}
          child
          onclick={() => run(api.newModelsKey)}
        />
      {/if}
    {/if}

    {#if problem}<p class="set-pad set-problem" role="alert">{problem}</p>{/if}
  </SettingsSection>
{/if}

<style>
  code {
    overflow-wrap: anywhere;
    user-select: text;
  }
  .told {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
  }
</style>

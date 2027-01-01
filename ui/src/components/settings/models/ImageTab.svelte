<script lang="ts">
  import { imageEndpointOf, imageProviderLabel } from '../../../lib/accounts/accounts'
  import { HOME_NETWORK_NOTE, isHomeHttp, needsNoKey } from '../../../lib/models/address'
  import { humanBytes } from '../../../lib/format'
  import { app } from '../../../lib/state.svelte'
  import { namesAt, sharedNote, type ModelsDraft } from '../../../lib/models/models-draft.svelte'
  import { models } from '../../../lib/models/models.svelte'
  import type { ImageGeneratorConfig, LocalImageModel } from '../../../lib/types'
  import { GOOGLE_IMAGE_MODELS, OPENAI_IMAGE_MODELS } from '../../../lib/types'
  import Advanced from '../Advanced.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import SettingRow from '../SettingRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'
  import TextRow from '../TextRow.svelte'
  import CardKey from './CardKey.svelte'
  import Download from './Download.svelte'
  import DownloadFailed from './DownloadFailed.svelte'
  import NameRow from './NameRow.svelte'
  import { serverBadge } from './ServerBadge.svelte'

  let { form }: { form: ModelsDraft } = $props()
  // The pane draws a tab only once there is a draft.
  const draft = $derived(form.draft!)
  const makingImage = $derived(form.makingImage)
  const imageTried = $derived(form.imageTried)
  const imageUrl = $derived(form.imageUrl)
  const imagePrompt = $derived(form.imagePrompt)

  type ImageChoice = 'openAi' | 'google' | 'compatible' | LocalImageModel

  const IMAGE_CHOICES: { kind: ImageChoice; label: string }[] = [
    { kind: 'openAi', label: 'OpenAI' },
    { kind: 'google', label: 'Google' },
    { kind: 'compatible', label: 'Compatible server' },
    { kind: 'flux2KleinQ4', label: 'FLUX.2 Klein' },
    { kind: 'zImageTurboQ4', label: 'Z-Image Turbo' },
  ]

  const runsHere = $derived(app.can('localModels'))

  /** A local model already chosen stays in the list, so that it can be seen. */
  const choices = $derived(
    IMAGE_CHOICES.filter(
      (c) =>
        runsHere ||
        c.kind === 'openAi' ||
        c.kind === 'google' ||
        c.kind === 'compatible' ||
        (!!draft.image && imageChoiceOn(draft.image.generator, c.kind)),
    ),
  )

  function toggleImage(on: boolean) {
    if (!draft) return
    draft.image = !on
      ? null
      : {
          generator: runsHere
            ? { type: 'local', model: 'flux2KleinQ4' }
            : { type: 'openAi', model: OPENAI_IMAGE_MODELS[0] },
        }
  }

  function chooseImage(kind: ImageChoice) {
    if (!draft?.image) return
    if (imageChoiceOn(draft.image.generator, kind)) return
    draft.image.generator =
      kind === 'openAi'
        ? { type: 'openAi', model: OPENAI_IMAGE_MODELS[0] }
        : kind === 'google'
          ? { type: 'google', model: GOOGLE_IMAGE_MODELS[0] }
          : kind === 'compatible'
            ? { type: 'compatible', baseUrl: '', model: '' }
            : { type: 'local', model: kind }
  }

  function imageChoiceOn(g: ImageGeneratorConfig, kind: ImageChoice): boolean {
    if (kind === 'openAi' || kind === 'google' || kind === 'compatible') return g.type === kind
    return g.type === 'local' && g.model === kind
  }

  const savedImageEndpoint = $derived(
    models.settings?.image ? imageEndpointOf(models.settings.image.generator) : null,
  )

  const imageUnsaved = $derived(
    JSON.stringify(draft?.image ?? null) !== JSON.stringify(models.settings?.image ?? null),
  )

  const device = $derived(app.vaultPlaceShort)
</script>

<SettingsSection
  title="Image"
  info="Makes pictures when you ask Jatayu for one."
  aside={models.serverOwns('image') ? serverBadge : undefined}
>
  <SwitchRow
    label="Use an image model"
    disabled={!form.canMove}
    hint={draft.image ? null : 'Off: Jatayu can’t make pictures.'}
    checked={draft.image != null}
    onchange={(on: boolean) => toggleImage(on)}
  />
  {#if draft.image}
    {@const image = draft.image}
    {@const g = image.generator}
    {@const endpoint = imageEndpointOf(g)}
    {@const keyed = endpoint != null && models.hasKeyAt(endpoint)}
    {@const shared = form.cardsAt(endpoint, 'Image')}
    {@const needsKey =
      g.type !== 'local' && (g.type !== 'compatible' || (!!endpoint && !needsNoKey(endpoint)))}
    {@const home = g.type === 'compatible' && isHomeHttp(endpoint)}
    <ChoiceRow
      label="Image model"
      hint={g.type === 'local' && !runsHere
        ? null
        : g.type === 'local'
          ? models.onModelServer
            ? 'Your description is sent to your model server and nowhere else.'
            : `Runs on ${device}, so your description isn’t sent anywhere.`
          : needsKey
            ? `Your description is sent to ${imageProviderLabel(g, device)}, which sends back the picture.`
            : home
              ? HOME_NETWORK_NOTE
              : endpoint
                ? `Your description stays on ${device}, because the server runs on it.`
                : null}
      value={g.type === 'local' ? g.model : g.type}
      options={choices.map((c) => ({ value: c.kind, label: c.label }))}
      disabled={!form.canMove}
      onchange={(v: ImageChoice) => chooseImage(v)}
    />

    {#if g.type === 'local' && !runsHere}
      <p class="set-pad">
        This model can’t run on {models.runsOn(app.vaultPlaceShort)}. Choose another.
      </p>
    {:else if g.type === 'local'}
      {#each models.imageModels.filter((m) => m.id === 'sdCli' || m.id === g.model) as m (m.id)}
        <div>
          <SettingRow label={m.name} hint={`${m.description} · ${humanBytes(m.bytes)}`}>
            <Download
              {form}
              info={m}
              cancel={() => models.cancelImage(m.id)}
              remove={() => models.deleteImage(m.id)}
              get={() => models.downloadImage(m.id)}
            />
          </SettingRow>
          <DownloadFailed error={m.error} />
        </div>
      {/each}
      <p class="set-pad">Download both first. Each picture can take a few minutes.</p>
    {:else}
      {#if g.type === 'openAi'}
        <ChoiceRow
          label="Model name"
          value={g.model}
          options={OPENAI_IMAGE_MODELS.map((name) => ({ value: name, label: name }))}
          onchange={(v: string) => (g.model = v)}
        />
      {:else}
        <NameRow
          id="model-image"
          value={g.model}
          placeholder={g.type === 'google' ? GOOGLE_IMAGE_MODELS[0] : 'Model name'}
          names={namesAt('image', endpoint, g.type === 'google' ? GOOGLE_IMAGE_MODELS : [])}
          set={(v: string) => (g.model = v)}
        />
      {/if}
      <CardKey
        {form}
        card="image"
        address={endpoint}
        hint={!keyed && shared.length ? `One key serves Image and ${shared.join(' and ')}.` : null}
        stored={keyed}
        storedNote={sharedNote(imageProviderLabel(g, device), shared)}
        removable={savedImageEndpoint === endpoint}
      />
    {/if}

    <SettingRow
      label="Try it out"
      for="image-prompt"
      hint="Describe a picture. Uses your saved settings."
      stack
    >
      <div class="set-inline">
        <input id="image-prompt" class="field" bind:value={form.imagePrompt} spellcheck="true" />
        <button
          class="btn btn-outline"
          disabled={makingImage || !models.settings?.image || imageUnsaved || !imagePrompt.trim()}
          onclick={() => void form.tryImage()}
        >
          {makingImage ? 'Making…' : 'Try it'}
        </button>
      </div>
    </SettingRow>
    {#if imageTried}
      <p class="set-pad" role="status">{imageTried}</p>
    {:else if imageUnsaved}
      <p class="set-pad" role="status">Save first, then try it.</p>
    {/if}
    {#if imageUrl}
      <div class="set-pad"><img class="picture" src={imageUrl} alt={imagePrompt} /></div>
    {/if}
    {#if g.type === 'compatible'}
      <Advanced open>
        <TextRow
          label="Server address"
          hint="A server that works like OpenAI’s image service."
          info="OpenRouter works here: its address is https://openrouter.ai/api/v1."
          value={g.baseUrl}
          disabled={!form.canMove}
          placeholder="https://openrouter.ai/api/v1"
          oninput={(v: string) => (g.baseUrl = v.trim())}
        />
      </Advanced>
    {/if}
  {/if}
</SettingsSection>

<style>
  /* A picture at its own size up to the card's width: OpenAI's are 1024
     pixels across, wider than the card. */
  .picture {
    display: block;
    max-width: 100%;
    height: auto;
    border-radius: var(--radius);
  }
</style>

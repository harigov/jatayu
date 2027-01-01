<script lang="ts">
  // Settings → Models: which model each size of work runs on, and where.
  //
  // Application settings rather than the assistant's -- the assistant is one
  // of three things here that ask a model, and its own tab is about who it is
  // and how it behaves. A tab for each kind of model, because one column of
  // eight cards was taller than any window and the Save ended up a long
  // scroll from the card being changed. Language holds three sizes and the
  // Voice mode card, each opening with what it is used for, because that is what
  // decides which model belongs in it; then the decision model, speech, the
  // voice and the image model, one tab each -- platform choices too, made
  // here once rather than inside the first feature that needed them. The
  // draft is the pane's, so moving between tabs keeps what was typed, and
  // the one Save at the foot saves every tab.
  //
  // Which features use a model is not here any more. The small model's quick
  // asks used to be a column of switches inside its card; they are under
  // Settings → AI features now, with the mail and writing switches, because
  // "what may ask a model" is a different decision from "which model answers"
  // and the second page was burying the first.
  //
  // Each tab is a component in `../models`; what they type into is one
  // `ModelsDraft` (`lib/models/models-draft.svelte.ts`), made here.
  //
  // A key belongs to an endpoint, not to a card: two cards at one address
  // share one key, and the card says so. Moving a card to another address
  // does not take its key along -- which is the point, since the other
  // address belongs to somebody else. Within a card the order is the order
  // the decisions get made: where, which model, then the credential. Pasting
  // a key before choosing an endpoint is how people end up sending an OpenAI
  // key to somebody else's gateway.

  import { onDestroy } from 'svelte'
  import { agent } from '../../../lib/assistant/agent.svelte'
  import { ModelsDraft } from '../../../lib/models/models-draft.svelte'
  import { models } from '../../../lib/models/models.svelte'
  import { settingsParts } from '../../../lib/settings/settings-map'
  import { modelPlaceShown } from '../../../lib/settings/settings-shown'
  import { takesPart } from '../../../lib/settings/settings-part.svelte'
  import { app } from '../../../lib/state.svelte'
  import ConfirmDialog from '../../ui/ConfirmDialog.svelte'
  import Loading from '../../ui/Loading.svelte'
  import SubTabs from '../../ui/SubTabs.svelte'
  import DecisionTab from '../models/DecisionTab.svelte'
  import ImageTab from '../models/ImageTab.svelte'
  import LanguageTab from '../models/LanguageTab.svelte'
  import SpeechTab from '../models/SpeechTab.svelte'
  import VoiceTab from '../models/VoiceTab.svelte'
  import ModelPlaceCard from '../parts/ModelPlaceCard.svelte'
  import RemoteNote from '../parts/RemoteNote.svelte'
  import UsageCard from '../parts/UsageCard.svelte'
  import SaveBar from '../SaveBar.svelte'

  const form = new ModelsDraft()
  onDestroy(() => form.destroy())

  type Sub = 'language' | 'decision' | 'speech' | 'voice' | 'image'
  const SUBS = settingsParts('models') as { id: Sub; label: string }[]
  let sub = $state<Sub>('language')
  takesPart(
    SUBS.map((s) => s.id),
    (id) => (sub = id),
  )

  $effect(() => {
    if (form.routerKeyed) void form.loadAccount()
    else form.account = null
  })

  // A moment after the last change, so typing an address does not ask every
  // half-typed one; and again when a key is stored, which `models.view`'s
  // `keyed` carries.
  $effect(() => {
    if (!form.draft) return
    const wanted = form.listsWanted($state.snapshot(form.draft))
    void models.view?.keyed
    const timer = setTimeout(() => {
      for (const [kind, endpoint] of wanted) void models.ensureChoices(kind, endpoint)
    }, 400)
    return () => clearTimeout(timer)
  })

  // The pronunciations on the Voice tab are the assistant's settings.
  void agent.loadSettings()
</script>

{#if !models.supported}
  <p class="hint">
    This vault’s storage can’t run Assistant. Use a vault stored in SQLite or Postgres.
  </p>
{:else if !form.draft && models.error}
  <p class="hint">Can’t load your model settings. {models.error}</p>
{:else if !form.draft}
  <Loading centred />
{:else}
  {#if !form.canMove}
    <div class="above">
      <RemoteNote say={app.destinationNote('Providers, addresses and keys')} />
    </div>
  {/if}

  <SubTabs tabs={SUBS} bind:value={sub} label="Kinds of model" />

  <!-- Their month so far against what the administrator allows: counts only. -->
  {#if app.onSharedServer}
    <div class="above">
      <p class="hint">
        Models you don’t choose here come from your server’s administrator, who also manages
        downloads on the server.
      </p>
      <UsageCard />
    </div>
  {/if}

  {#if sub === 'language'}
    <LanguageTab {form} />
  {/if}

  {#if sub === 'decision'}
    <DecisionTab {form} />
  {/if}

  {#if sub === 'speech'}
    <SpeechTab {form} />
  {/if}

  {#if sub === 'voice'}
    <VoiceTab {form} onspeech={() => (sub = 'speech')} />
  {/if}

  {#if sub === 'image'}
    <ImageTab {form} />
  {/if}

  <!-- Where the downloaded ones run, whichever of them this tab is about. A
       window onto another computer's vault uses the models there. -->
  {#if sub !== 'language' && modelPlaceShown()}
    <ModelPlaceCard />
  {/if}

  <p class="hint foot">
    API keys are encrypted in your vault. A key no model uses is removed when you save.
  </p>

  {#if form.confirmEverywhere}
    <ConfirmDialog
      title="Use OpenRouter for text and pictures?"
      detail="Deep, Everyday, Fast and Image switch to OpenRouter and save now. What you ask them goes to OpenRouter and is billed there. Voice mode, Speech, Voice and Sorting don’t change. Unsaved changes are lost."
      confirmLabel="Use OpenRouter"
      danger={false}
      onconfirm={() => {
        form.confirmEverywhere = false
        void form.routerEverywhere()
      }}
      oncancel={() => (form.confirmEverywhere = false)}
    />
  {/if}

  <SaveBar
    dirty={form.dirty}
    saving={form.saving}
    notice={form.notice}
    problem={form.problem}
    onsave={() => form.save()}
  />
{/if}

<style>
  .above {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    margin-bottom: var(--sp-6);
  }
  .above p {
    margin: 0;
  }
  .foot {
    margin: var(--sp-6) 0 0;
  }
</style>

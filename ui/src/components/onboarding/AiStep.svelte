<script lang="ts">
  // Who does the thinking. One choice, then whatever that choice needs -- a
  // sign-in, a key, or Ollama running -- then what it is now connected to.
  //
  // Which model does which work is never asked: `connect.ts` picks a good one
  // for each, and Settings → Models has them all.
  import { onMount } from 'svelte'
  import { api } from '../../lib/api'
  import { app } from '../../lib/state.svelte'
  import { accounts } from '../../lib/accounts/accounts.svelte'
  import { allowed } from '../../lib/accounts/new-account'
  import { models } from '../../lib/models/models.svelte'
  import type { Account, ModelSettings } from '../../lib/types'
  import { errorMessage } from '../../lib/errors'
  import {
    connectKey,
    connectOllama,
    connectRouter,
    connectRouterKey,
    labelOf,
    leftForThisComputer,
    runOnThisComputer,
    settingsNow,
    useServersModels,
    type OllamaProblem,
    type OnThisComputer,
  } from '../../lib/models/connect'
  import {
    OPENROUTER_CREDITS_URL,
    canConnectOpenRouter,
    stopOpenRouterSignIn,
  } from '../../lib/models/openrouter'
  import { PROVIDERS, type ProviderId } from '../../lib/models/providers'
  import { onboarding, type StepProps } from '../../lib/onboarding/onboarding.svelte'
  import { focusOnMount } from '../../lib/ui/focus'
  import { aboutBytes } from '../../lib/onboarding/first-run'
  import MailConsent from '../accounts/MailConsent.svelte'
  import OpenRouterSignIn from '../models/OpenRouterSignIn.svelte'
  import Stage from './Stage.svelte'

  let { done, skip, onback, at, of }: StepProps = $props()

  type Showing = 'choose' | 'key' | 'ollama' | 'connected' | 'mail'
  let showing = $state<Showing>('choose')
  let provider = $state<ProviderId>('openrouter')
  let key = $state('')
  let busy = $state(false)
  let error = $state<string | null>(null)
  let missing = $state<OllamaProblem | null>(null)
  /** Whether this app can catch OpenRouter's sign-in; a browser can't. */
  let oneTap = $state(false)
  /** Sign-in has been pressed, so the other ways to connect are offered. */
  let tried = $state(false)
  /** What is left in the OpenRouter account, when it says. */
  let credit = $state<number | null>(null)
  let local = $state<OnThisComputer | null>(null)
  let download = $state(false)

  // The models answer on the computer that holds the vault, which a phone or a
  // second computer looking at it is not.
  const here = $derived(app.vaultPlace)
  const canRunHere = $derived(app.can('localModels'))
  const invited = onboarding.invited

  const WAYS = $derived<{ id: ProviderId; name: string; about: string }[]>([
    {
      id: 'openrouter',
      name: 'OpenRouter',
      about: 'One account for every model. You pay for what you use, from a few dollars of credit.',
    },
    {
      id: 'openai',
      name: 'OpenAI',
      about: 'With an API key. A ChatGPT subscription doesn’t include one.',
    },
    { id: 'google', name: 'Google', about: 'With an API key from Google AI Studio.' },
    {
      id: 'anthropic',
      name: 'Anthropic',
      about: 'With an API key. A Claude subscription doesn’t include one.',
    },
    ...(canRunHere
      ? [
          {
            id: 'local' as const,
            name: `On ${app.vaultPlaceShort}`,
            about: 'Free, and nothing leaves it. Slower, and needs a free app called Ollama.',
          },
        ]
      : []),
  ])
  const keyUrl = $derived(PROVIDERS.find((p) => p.id === provider)?.keyUrl ?? null)
  const name = $derived(labelOf(provider))

  /** What was set before this screen, which every choice on it builds on, so
   *  that a second replaces the first (`settingsNow`). */
  let before: ModelSettings | null = null

  onMount(() => {
    void settingsNow()
      .then((s) => (before = s))
      .catch(() => {})
    void canConnectOpenRouter()
      .then((can) => (oneTap = can))
      .catch(() => {})
    // Left while waiting: nothing should connect behind the next screen.
    return () => void stopOpenRouterSignIn()
  })

  async function work(what: () => Promise<unknown>) {
    if (busy) return
    busy = true
    error = null
    try {
      await what()
    } catch (e) {
      error = errorMessage(e)
    } finally {
      busy = false
    }
  }

  function choose() {
    if (provider === 'local') return void work(tryOllama)
    if (provider === 'openrouter' && oneTap) {
      tried = true
      return void work(async () => {
        await connectRouter(before)
        await connected()
      })
    }
    key = ''
    showing = 'key'
  }

  async function tryOllama() {
    missing = await connectOllama()
    if (missing) showing = 'ollama'
    else await connected()
  }

  async function connected() {
    credit = null
    if (provider === 'openrouter') {
      const a = await api.openrouterAccount().catch(() => null)
      if (a?.totalCredits != null) credit = Math.max(0, a.totalCredits - (a.totalUsage ?? 0))
    }
    local = canRunHere ? await leftForThisComputer().catch(() => null) : null
    key = ''
    showing = 'connected'
  }

  function checkCredit() {
    void work(async () => {
      const a = await api.openrouterAccount()
      if (a.totalCredits != null) credit = Math.max(0, a.totalCredits - (a.totalUsage ?? 0))
    })
  }

  /** Mail that arrived before there was anybody to ask about it. */
  const waiting = $derived(
    accounts.list.filter(
      (a) => a.services.mail && a.signedIn && !models.covers(a.assistantProviderAcknowledged),
    ),
  )

  function onward() {
    void work(async () => {
      if (local && download) await runOnThisComputer(local.slots)
      await onToMail()
    })
  }

  async function onToMail() {
    await accounts.load()
    if (models.acknowledgement && waiting.length > 0) showing = 'mail'
    else await done()
  }

  function allow() {
    void work(async () => {
      const ack = models.acknowledgement
      if (ack)
        for (const a of $state.snapshot(waiting) as Account[])
          await api.saveAccount(allowed(a, ack))
      await accounts.refresh()
      await done()
    })
  }

  function again() {
    error = null
    tried = false
    showing = 'choose'
  }
</script>

<!-- Back from adding credit in the browser: look again by itself. -->
<svelte:window
  onfocus={() => showing === 'connected' && credit !== null && credit < 0.01 && checkCredit()}
/>

{#if invited && showing !== 'mail'}
  <Stage
    mark={{ app: 'sparkle', tint: 'var(--app-assistant)' }}
    title="Jatayu is ready to think with you"
    line="The person who runs your server has set up its AI, so there’s nothing to connect. You can use your own later, in Settings → Models."
    {onback}
    {at}
    {of}
    {error}
    next={{
      label: 'Continue',
      busy,
      run: () =>
        work(async () => {
          await useServersModels()
          await onToMail()
        }),
    }}
  />
{:else if !app.mayChangeDestinations && showing === 'choose'}
  <Stage
    mark={{ app: 'sparkle', tint: 'var(--app-assistant)' }}
    title="Connect an AI provider on your computer"
    line={app.destinationNote('AI providers')}
    {onback}
    {at}
    {of}
    next={{ label: 'Continue', run: () => void done() }}
  />
{:else if showing === 'choose'}
  <Stage
    mark={{ app: 'sparkle', tint: 'var(--app-assistant)' }}
    title="Connect an AI provider"
    line="Jatayu writes, sorts and answers with an AI model from the provider you choose. What you ask, and what it looks up in your apps to answer, is sent to them."
    {onback}
    {at}
    {of}
    {error}
    next={{
      label: busy && provider === 'openrouter' ? 'Waiting…' : 'Continue',
      run: choose,
      busy,
    }}
    later={{ label: 'Not now', run: skip }}
  >
    <div class="ways" role="radiogroup" aria-label="AI provider">
      {#each WAYS as w (w.id)}
        <label class="way" class:on={provider === w.id}>
          <input type="radio" name="provider" value={w.id} bind:group={provider} disabled={busy} />
          <span class="what">
            <b
              >{w.name}{#if w.id === 'openrouter'}<em>Recommended</em>{/if}</b
            >
            <small>{w.about}</small>
          </span>
        </label>
      {/each}
    </div>
    {#if tried && provider === 'openrouter'}
      <OpenRouterSignIn
        {busy}
        keyNote="It’s encrypted with everything else, and only ever sent to OpenRouter."
        onsignin={(finish: () => Promise<unknown>) =>
          work(async () => {
            await connectRouter(before, finish)
            await connected()
          })}
        onkey={(typed: string) =>
          work(async () => {
            await connectRouterKey(typed, before)
            await connected()
          })}
      />
    {/if}
    {#snippet under()}
      It asks you before it reads your mail. Without a provider, your apps all work, and you can
      connect one later from Home.
    {/snippet}
  </Stage>
{:else if showing === 'key'}
  <Stage
    mark={{ app: 'sparkle', tint: 'var(--app-assistant)' }}
    title="Connect {name}"
    line="Make a key on {name}’s site, then paste it here. It’s encrypted with everything else, and only ever sent to {name}."
    onback={again}
    {at}
    {of}
    {error}
    next={{
      label: busy ? 'Checking…' : 'Connect',
      busy,
      disabled: !key.trim(),
      run: () =>
        work(async () => {
          await connectKey(provider, key.trim(), before)
          await connected()
        }),
    }}
  >
    {#if keyUrl}
      <p class="open">
        <a class="btn btn-outline" href={keyUrl} target="_blank" rel="noreferrer noopener">
          Get a key from {name}
        </a>
      </p>
    {/if}
    <label class="field-label" for="fr-key">API key</label>
    <input
      id="fr-key"
      class="field"
      type="password"
      data-first
      autocomplete="off"
      spellcheck="false"
      bind:value={key}
      use:focusOnMount
    />
  </Stage>
{:else if showing === 'ollama'}
  <Stage
    mark={{ app: 'sparkle', tint: 'var(--app-assistant)' }}
    title={missing === 'noModels' ? 'Ollama needs a model' : 'Get Ollama running'}
    line={missing === 'noModels'
      ? `Ollama is running on ${here}, with no models yet. Get one, then try again.`
      : `Ollama is a free app that runs AI models on ${here}. Install it, open it, get a model, then try again.`}
    onback={again}
    {at}
    {of}
    {error}
    next={{ label: busy ? 'Looking…' : 'Try again', busy, run: () => work(tryOllama) }}
  >
    <p class="open">
      <a
        class="btn btn-outline"
        href={missing === 'noModels' ? 'https://ollama.com/search' : 'https://ollama.com/download'}
        target="_blank"
        rel="noreferrer noopener"
      >
        {missing === 'noModels' ? 'Browse models' : 'Download Ollama'}
      </a>
    </p>
  </Stage>
{:else if showing === 'mail'}
  <Stage
    mark={{ app: 'mail', tint: 'var(--app-mail)' }}
    title="Let Jatayu work with your mail?"
    line={waiting.map((a) => a.address).join(', ')}
    onback={invited ? null : () => (showing = 'connected')}
    {at}
    {of}
    {error}
    next={{ label: 'Allow', run: allow, busy }}
    later={{ label: 'Don’t allow', run: () => work(async () => done()) }}
  >
    <MailConsent sentTo={models.sentTo} stays={models.staysHere} />
  </Stage>
{:else}
  <Stage
    mark={{ app: 'check', tint: 'var(--success)' }}
    title="Connected to {name}"
    line={provider === 'local'
      ? `Jatayu answers from ${here}, with the first model Ollama lists. Change it in Settings → Models.`
      : 'Jatayu picked a good model for each kind of work. Change them in Settings → Models.'}
    onback={again}
    {at}
    {of}
    {error}
    next={{ label: 'Continue', run: onward, busy }}
  >
    {#if credit !== null && credit < 0.01}
      <div class="note">
        <p>
          <b>Your OpenRouter balance is $0.</b> Add a few dollars of credit so Jatayu can start.
        </p>
        <p class="pair">
          <a
            class="btn btn-outline"
            href={OPENROUTER_CREDITS_URL}
            target="_blank"
            rel="noreferrer noopener">Add credit</a
          >
          <button type="button" class="btn" disabled={busy} onclick={checkCredit}
            >Check again</button
          >
        </p>
      </div>
    {/if}
    {#if local}
      <label class="check-row">
        <input type="checkbox" bind:checked={download} />
        <span>
          <b
            >{local.slots.length > 1
              ? 'Talk to Jatayu, and hear it answer'
              : local.slots[0] === 'speech'
                ? 'Talk to Jatayu'
                : 'Hear Jatayu answer'}</b
          >
          <small>
            {name} doesn’t offer speech, so {here} does that part.
            {#if local.bytes > 0}It’s about a {aboutBytes(local.bytes)} download, in the background.{/if}
          </small>
        </span>
      </label>
    {/if}
  </Stage>
{/if}

<style>
  .ways {
    display: grid;
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--card);
    overflow: hidden;
  }
  .way {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-3);
    padding: var(--sp-3) var(--sp-4);
    cursor: pointer;
  }
  .way + .way {
    border-top: 1px solid var(--border);
  }
  .way.on {
    background: var(--bg-selected);
  }
  .way input {
    margin-top: 3px;
  }
  .what {
    flex: 1;
    min-width: 0;
  }
  b {
    font-weight: 600;
  }
  em {
    margin-left: var(--sp-2);
    color: var(--accent);
    font-size: var(--text-sm);
    font-style: normal;
    font-weight: 500;
  }
  small {
    display: block;
    margin-top: 2px;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    line-height: var(--leading-snug);
  }
  .open {
    margin: 0 0 var(--sp-5);
    text-align: center;
  }
  .note {
    margin-bottom: var(--sp-5);
    text-align: center;
  }
  .note p {
    margin: 0 0 var(--sp-3);
  }
  .pair {
    display: flex;
    justify-content: center;
    gap: var(--sp-2);
  }
</style>

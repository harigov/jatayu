<script lang="ts">
  // Connecting a fetched connector (FreeStyle Libre is the first): the sign-in
  // its own description draws, and what the service fetches with.
  //
  // Everything on screen -- the lead, the steps, the fields, the question
  // over the choices, the small print -- is the connector's `signIn` form, so
  // a connector this app has never heard of draws as well as the first one
  // does. Its text is plain, with `**bold**` the only markup, drawn here as
  // `<b>` and never as HTML.
  //
  // The values are held in this component's own state and nowhere else: not
  // the store, not a log. The service keeps what it needs sealed in the
  // vault; a password field is never filled for the person, and closing this
  // forgets every field. An account with several things to connect (Libre:
  // several followed people) answers with their names and stores nothing; the
  // choice is made here and the same sign-in is sent again with it.
  //
  // Given a source, it is that source signing in again (a changed password,
  // an invitation that was withdrawn), and its readings stay where they are.

  import { onDestroy } from 'svelte'
  import { health } from '../lib/health.svelte'
  import { boldParts } from '../lib/health'
  import { focusOnMount } from '../lib/focus'
  import type { ConnectChoice, ConnectorInfo, HealthSource, SignInFields } from '../lib/types'

  interface Props {
    /** The connector being signed in to. */
    info: ConnectorInfo
    /** The source signing in again; absent for a new connection. */
    source?: HealthSource | null
    onclose: () => void
  }
  let { info, source = null, onclose }: Props = $props()

  const id = $props.id()

  const form = $derived(info.signIn)

  let values = $state<SignInFields>({})
  let working = $state(false)
  /** What there is to choose between, once the service said there are several. */
  let choices = $state<ConnectChoice[]>([])
  let chosen = $state('')

  const needsChoice = $derived(choices.length > 0)
  // A password is whatever was typed, spaces included; the rest need something.
  const filled = $derived(
    (form?.fields ?? []).every((f) => {
      const v = values[f.key] ?? ''
      return f.kind === 'password' ? v !== '' : v.trim() !== ''
    }),
  )

  function forget() {
    values = {}
    choices = []
    chosen = ''
  }

  function close() {
    forget()
    health.connectError = ''
    onclose()
  }

  // The error is shared by every sign-in form, so one that goes away without
  // `close()` (another card's form replacing it) takes its error with it.
  onDestroy(() => {
    values = {}
    health.connectError = ''
  })

  function autocompleteFor(kind: string): 'username' | 'current-password' | 'off' {
    return kind === 'email' ? 'username' : kind === 'password' ? 'current-password' : 'off'
  }

  async function submit(e: SubmitEvent) {
    e.preventDefault()
    if (working || !filled) return
    if (needsChoice && !chosen) return
    working = true
    try {
      // A password is sent exactly as typed; the service trims what it should.
      const fields: SignInFields = {}
      for (const f of form?.fields ?? []) {
        const v = values[f.key] ?? ''
        fields[f.key] = f.kind === 'password' ? v : v.trim()
      }
      const answer = await health.connectSource({
        connector: info.id,
        fields,
        choice: needsChoice ? chosen : null,
        sourceId: source?.id ?? null,
      })
      if (!answer) return
      if (answer.source) close()
      else {
        choices = answer.choices
        chosen = answer.choices[0]?.id ?? ''
      }
    } finally {
      working = false
    }
  }
</script>

{#snippet bold(text: string)}
  {#each boldParts(text) as part, i (i)}{#if part.bold}<b>{part.text}</b
      >{:else}{part.text}{/if}{/each}
{/snippet}

{#if form}
  <section class="setup" aria-labelledby="connect-head-{id}">
    <div class="head">
      <span class="eyebrow" id="connect-head-{id}">
        {source ? `Sign in again for ${source.name}` : `Connect ${info.name}`}
      </span>
    </div>

    <p class="lead">{form.lead}</p>

    {#if form.steps.length > 0}
      <details class="how">
        <summary>{form.stepsTitle}</summary>
        <ol>
          {#each form.steps as step, i (i)}
            <li>{@render bold(step)}</li>
          {/each}
        </ol>
      </details>
    {/if}

    <form onsubmit={submit}>
      {#each form.fields as f, i (f.key)}
        <div>
          <label class="field-label" for="connect-{f.key}-{id}">{f.label}</label>
          <input
            id="connect-{f.key}-{id}"
            class="field"
            type={f.kind}
            autocomplete={autocompleteFor(f.kind)}
            maxlength={f.maxLen}
            spellcheck="false"
            value={values[f.key] ?? ''}
            oninput={(e) => {
              values[f.key] = e.currentTarget.value
              // Another account has other things to choose from: the choice
              // was this one's.
              choices = []
              chosen = ''
            }}
            disabled={working}
            required
            use:focusOnMount={i === 0}
          />
        </div>
      {/each}

      {#if needsChoice}
        <fieldset class="who" disabled={working}>
          <legend>{form.choose}</legend>
          {#each choices as c (c.id)}
            <label class="choice">
              <input type="radio" name="connect-choice-{id}" value={c.id} bind:group={chosen} />
              {c.label}
            </label>
          {/each}
        </fieldset>
      {/if}

      <p class="error" role="status">{health.connectError}</p>

      <div class="row">
        <button
          class="btn btn-primary"
          type="submit"
          disabled={working || !filled || (needsChoice && !chosen)}
        >
          {working ? 'Signing in…' : needsChoice ? 'Connect' : source ? 'Sign in' : 'Connect'}
        </button>
        <button class="btn" type="button" disabled={working} onclick={close}>Cancel</button>
      </div>
    </form>

    {#if form.note}
      <p class="hint">{form.note}</p>
    {/if}
  </section>
{/if}

<style>
  .setup {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
    padding: var(--sp-4);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg-sunken);
  }
  .hint,
  .lead {
    margin: 0;
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    color: var(--fg-subtle);
    overflow-wrap: anywhere;
  }
  .lead {
    color: var(--fg-muted);
  }
  .error {
    margin: 0;
  }
  .error:empty {
    display: none;
  }

  .how summary {
    cursor: pointer;
    font-size: var(--text-sm);
    font-weight: 550;
    color: var(--accent);
  }
  .how ol {
    margin: var(--sp-2) 0 0;
    padding-left: 1.4em;
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    color: var(--fg-muted);
  }
  .how b {
    font-weight: 600;
    color: var(--fg);
  }

  form {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  .who {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    margin: 0;
    padding: 0;
    border: 0;
    min-width: 0;
  }
  .who legend {
    padding: 0;
    margin-bottom: var(--sp-2);
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  .choice {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-sm);
    color: var(--fg);
  }
  .row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }

  /* A phone: the disclosure and the radios are a finger tall. */
  :global([data-phone]) .setup {
    padding: var(--sp-3);
  }
  :global([data-phone]) .how summary {
    display: flex;
    align-items: center;
    min-height: 44px;
  }
  :global([data-phone]) .choice {
    min-height: 44px;
  }
  :global([data-phone]) .row .btn {
    flex: 1 1 8em;
  }
</style>

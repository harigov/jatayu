<script lang="ts">
  // "Storage options", for the few who need them: a database of their own, or
  // no password. Nothing changes until Done, so looking is free.
  import type { Storage } from '../../lib/onboarding/first-run'
  import { app } from '../../lib/state.svelte'
  import Sheet from '../ui/Sheet.svelte'

  let {
    value,
    onclose,
    onsave,
  }: { value: Storage; onclose: () => void; onsave: (next: Storage) => void } = $props()

  // Read once, as the sheet opens.
  // svelte-ignore state_referenced_locally
  const before = $state.snapshot(value)
  let backend = $state(before.backend)
  let settings = $state<Record<string, string>>(before.settings)
  let open = $state(before.open)
  let sure = $state(before.open)

  const backends = $derived(app.boot?.backends ?? [])
  const fields = $derived(backends.find((b) => b.id === backend)?.settings ?? [])
  const missing = $derived(fields.find((f) => f.required && !settings[f.key]?.trim()))
  const ready = $derived(!missing && (!open || sure))

  function save() {
    if (!ready) return
    // Only this backend's own fields, and only the ones with something in
    // them: an empty optional one means "use the default".
    const kept: Record<string, string> = {}
    for (const f of fields) {
      const v = settings[f.key]?.trim()
      if (v) kept[f.key] = v
    }
    onsave({ backend, settings: kept, open })
  }
</script>

<Sheet title="Storage options" size="medium" {onclose} onsubmit={save}>
  <h3>Where it’s kept</h3>
  <div class="options" role="radiogroup" aria-label="Where it’s kept">
    {#each backends as b (b.id)}
      <label class="check-row">
        <input type="radio" name="backend" value={b.id} bind:group={backend} />
        <span>
          <b>{b.name}</b>
          <small>{b.description}</small>
        </span>
      </label>
    {/each}
  </div>
  {#each fields as f (backend + f.key)}
    <label class="field-label" for="st-{f.key}"
      >{f.label}{#if !f.required}
        (optional){/if}</label
    >
    <input
      id="st-{f.key}"
      class="field"
      type={f.secret ? 'password' : 'text'}
      placeholder={f.placeholder}
      autocomplete="off"
      spellcheck="false"
      bind:value={settings[f.key]}
    />
  {/each}
  {#if fields.length > 0}
    <p class="hint">
      Everything is encrypted on {app.vaultPlace} before it’s sent, so the database can’t read it. It
      can see how much there is, and which days have something on them.
    </p>
  {:else if app.boot?.defaultPath}
    <p class="hint">In <code>{app.boot.defaultPath}</code></p>
  {/if}

  <h3>Password</h3>
  <label class="check-row">
    <input type="checkbox" bind:checked={open} onchange={() => (sure = false)} />
    <span>
      <b>Don’t use a password</b>
      <small
        >Nothing is encrypted. Any program on {app.vaultPlace}, and any backup, can read it.</small
      >
    </span>
  </label>
  {#if open}
    <label class="check-row sure">
      <input type="checkbox" bind:checked={sure} />
      <span>I understand that anyone who can open {app.vaultPlace} can read everything</span>
    </label>
  {/if}

  {#snippet footer()}
    <span class="spacer"></span>
    <button type="button" class="btn" onclick={onclose}>Cancel</button>
    <button type="button" class="btn btn-primary" disabled={!ready} onclick={save}>Done</button>
  {/snippet}
</Sheet>

<style>
  h3 {
    margin: var(--sp-5) 0 var(--sp-2);
    font-size: var(--text-base);
    font-weight: 600;
  }
  h3:first-child {
    margin-top: 0;
  }
  .options {
    display: grid;
    gap: var(--sp-3);
  }
  .field-label {
    margin-top: var(--sp-4);
  }
  .hint {
    margin: var(--sp-3) 0 0;
  }
  .sure {
    margin-top: var(--sp-3);
  }
  code {
    overflow-wrap: anywhere;
  }
</style>

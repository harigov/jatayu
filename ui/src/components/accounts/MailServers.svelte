<script lang="ts">
  // A mailbox nobody has a guide for: its password, and where its servers are,
  // guessed from the address.
  import type { Mailbox } from '../../lib/accounts/mailbox.svelte'
  import type { Endpoint } from '../../lib/types'
  import { focusOnMount } from '../../lib/ui/focus'
  import Choice from '../settings/Choice.svelte'

  let { box }: { box: Mailbox } = $props()

  const SECURITY: { value: Endpoint['security']; label: string }[] = [
    { value: 'tls', label: 'TLS' },
    { value: 'startTls', label: 'STARTTLS' },
  ]
  const ENDS = [
    { key: 'imap', label: 'Incoming server (IMAP)' },
    { key: 'smtp', label: 'Outgoing server (SMTP)' },
  ] as const
</script>

<label class="field-label" for="box-password">Password</label>
<input
  id="box-password"
  class="field"
  type="password"
  data-first
  autocomplete="off"
  bind:value={box.password}
  use:focusOnMount
/>
{#each ENDS as end (end.key)}
  <div class="server">
    <div class="host">
      <label class="field-label" for="box-{end.key}">{end.label}</label>
      <input
        id="box-{end.key}"
        class="field"
        spellcheck="false"
        autocapitalize="none"
        bind:value={box.servers[end.key].host}
      />
    </div>
    <div>
      <label class="field-label" for="box-{end.key}-port">Port</label>
      <input
        id="box-{end.key}-port"
        class="field port"
        type="number"
        bind:value={box.servers[end.key].port}
      />
    </div>
    <div>
      <span class="field-label">Security</span>
      <Choice
        label="{end.label} security"
        value={box.servers[end.key].security}
        options={SECURITY}
        onchange={(v: Endpoint['security']) => (box.servers[end.key].security = v)}
      />
    </div>
  </div>
{/each}

<style>
  .server {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--sp-3);
    margin-top: var(--sp-4);
  }
  .host {
    flex: 1 1 200px;
    min-width: 0;
  }
  .port {
    width: 84px;
  }
</style>

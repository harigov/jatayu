<script lang="ts">
  import { api } from '../lib/api'

  // Settings → Vault → Security, on a phone: mint the keyboard's narrow token
  // and store its connection where the keyboard process reads it. The token
  // itself never comes back to this page.
  let busy = $state(false)
  let setup = $state<{ host: string; name: string; deviceId: string } | null>(null)
  let problem = $state('')

  async function connect() {
    busy = true
    problem = ''
    try {
      setup = await api.keyboardSetup()
    } catch (e) {
      problem = e instanceof Error ? e.message : String(e)
    } finally {
      busy = false
    }
  }

  async function openSettings() {
    busy = true
    problem = ''
    try {
      await api.keyboardOpenSettings()
    } catch (e) {
      problem = e instanceof Error ? e.message : String(e)
    } finally {
      busy = false
    }
  }

  async function forget() {
    busy = true
    problem = ''
    try {
      await api.keyboardClear()
      setup = null
    } catch (e) {
      problem = e instanceof Error ? e.message : String(e)
    } finally {
      busy = false
    }
  }
</script>

<section>
  <h3 class="eyebrow">Jatayu keyboard</h3>
  <p class="hint">
    Dictate, rewrite and ask the assistant from any text field. The keyboard gets its own narrow
    connection, good only for writing help, and is revoked with this phone.
  </p>
  <div class="row">
    <button class="btn btn-sm" disabled={busy} onclick={() => void connect()}>
      {setup ? 'Reconnect keyboard' : 'Set up keyboard'}
    </button>
    <button class="btn btn-sm" disabled={busy} onclick={() => void openSettings()}>
      Keyboard settings
    </button>
    {#if setup}
      <button class="btn btn-sm btn-outline" disabled={busy} onclick={() => void forget()}>
        Forget
      </button>
    {/if}
  </div>
  {#if setup}<p class="hint">Connected to {setup.name} ({setup.host}).</p>{/if}
  {#if problem}<p class="error" role="alert">{problem}</p>{/if}
  <p class="hint">
    Enable Jatayu in the phone's keyboards, and allow Full Access and the microphone in Jatayu's
    settings. Without Full Access the keyboard still types, but Jatayu's AI is off.
  </p>
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
    margin-bottom: var(--sp-6);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
</style>

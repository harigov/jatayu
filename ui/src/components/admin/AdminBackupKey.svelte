<script lang="ts">
  // Backups → the backup key: the one secret that lets the administrator
  // restore anybody's copy.
  //
  // Making one shows its code once; the server keeps nothing until the code
  // is confirmed by typing its last few characters back, which is how a code
  // nobody wrote down is told from one somebody did. Without the code nobody
  // can restore, so the page says so before anything else.

  import { admin } from '../../lib/admin/admin.svelte'

  let made = $state<{ code: string; tail: number } | null>(null)
  let typed = $state('')

  const info = $derived(admin.backupKey)
  const tailOf = $derived(made ? made.code.slice(-made.tail) : '')
  const matches = $derived(!!made && typed.trim() === tailOf)

  async function make() {
    typed = ''
    made = await admin.newBackupKey()
  }

  async function keep() {
    if (!made || !matches) return
    if (await admin.setBackupKey(made.code, typed.trim())) {
      made = null
      typed = ''
    }
  }
</script>

{#if info}
  <section class="card" aria-labelledby="backup-key">
    <span class="eyebrow" id="backup-key">Backup key</span>
    {#if made}
      <p class="hint">
        Write this down and keep it safe. Without it no backup can be restored, and it’s shown only
        now.
      </p>
      <code class="code" aria-label="The new backup key">{made.code}</code>
      <label class="field-label" for="backup-key-tail">
        Type the last {made.tail} characters to check you have it
      </label>
      <input
        id="backup-key-tail"
        class="field"
        bind:value={typed}
        autocomplete="off"
        spellcheck="false"
      />
      <div class="row">
        <button class="btn btn-sm" onclick={() => ((made = null), (typed = ''))}>Cancel</button>
        <button
          class="btn btn-primary btn-sm"
          disabled={!matches || admin.busy}
          onclick={() => void keep()}
        >
          Use this key
        </button>
      </div>
    {:else if info.set}
      <p>The backup key is set.</p>
      <p class="hint">Keep it where you wrote it down. You need it to restore a backup.</p>
    {:else}
      <p class="hint">
        Backups are encrypted with a key only you have. Make it before the first backup.
      </p>
      <div class="row">
        <button class="btn btn-outline btn-sm" disabled={admin.busy} onclick={() => void make()}>
          Make a backup key
        </button>
      </div>
    {/if}
  </section>
{/if}

<style>
  .card {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding: var(--sp-4);
    border: 1px solid var(--card-line);
    border-top-color: var(--card-edge);
    border-radius: var(--radius-lg);
    background: var(--bg-raised);
    min-width: 0;
  }
  p {
    margin: 0;
  }
  .row {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-2);
  }
  .code {
    display: block;
    padding: var(--sp-3);
    border-radius: var(--radius);
    background: var(--bg-sunken);
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    word-break: break-all;
    user-select: all;
  }
</style>

<script lang="ts">
  // Server → Backups: where each person's copies go and how the last one went.
  //
  // Where they go, how often and how many are kept are the administrator's to
  // say here. A copy of a person's vault is sealed under their own key and
  // then again under one the server holds, so the administrator can restore it
  // but never read it; the table shows dates, a reason a copy failed and
  // whether the person's vault is open -- a vault that has not been opened
  // since the server restarted makes no new copies, and its last one is said
  // to be that old.

  import { admin } from '../../lib/admin/admin.svelte'
  import { backupLabel, everyLabel, placeToEdit, shortDate } from '../../lib/admin/admin'
  import type { BackupChoice } from '../../lib/admin/admin'
  import { relativeTime } from '../../lib/format'
  import { FREQUENCY_CHOICES, MAX_KEEP, clampKeep } from '../../lib/settings/backup'
  import AdminBackupKey from './AdminBackupKey.svelte'
  import Loading from '../ui/Loading.svelte'

  const overview = $derived(admin.backups)

  let to = $state('')
  let everyHours = $state(24)
  let keep = $state(7)
  let endpoint = $state('')
  let accessKeyId = $state('')
  let secretAccessKey = $state('')
  let said = $state<string | null>(null)
  const bucket = $derived(to.trim().startsWith('s3://'))

  // Filled from the first answer only: a later one must not undo typing.
  let filled = false
  $effect(() => {
    if (!overview || filled) return
    filled = true
    to = placeToEdit(overview.destination)
    everyHours = overview.everyHours ?? 24
    keep = overview.keep ?? 7
  })

  async function save() {
    said = null
    const given = (value: string) => (bucket && value.trim() ? value.trim() : undefined)
    const choice: BackupChoice = {
      to: to.trim(),
      everyHours,
      keep: clampKeep(keep),
      endpoint: given(endpoint),
      accessKeyId: given(accessKeyId),
      secretAccessKey: given(secretAccessKey),
    }
    if (!(await admin.saveBackups(choice))) return
    endpoint = ''
    accessKeyId = ''
    secretAccessKey = ''
    said = 'Saved.'
  }
</script>

<div class="backups">
  <AdminBackupKey />

  {#if !overview}
    {#if admin.systemLocked}
      <div class="banner" role="alert">
        The server is locked, so backup settings can’t be shown. On the server, run
        <code>jatayu admin unlock</code>.
      </div>
    {:else}
      <Loading label="Loading backups…" />
    {/if}
  {:else if !overview.configured}
    <p class="hint">Backups aren’t set up. Choose where they go below.</p>
  {:else}
    <div class="facts">
      <div><span>Saved to</span><b>{overview.destination ?? 'Not named'}</b></div>
      <div>
        <span>How often</span><b>{overview.enabled ? everyLabel(overview.everyHours) : 'Off'}</b>
      </div>
      {#if overview.keep}<div><span>Copies kept</span><b>{overview.keep} each</b></div>{/if}
    </div>

    <table>
      <thead>
        <tr>
          <th>Person</th>
          <th>Last copy</th>
          <th>Last tried</th>
          <th>Vault</th>
        </tr>
      </thead>
      <tbody>
        {#each overview.people as p (p.handle)}
          <tr>
            <td>@{p.handle}</td>
            <td>
              {backupLabel(p)}
              {#if p.failingSince && p.lastError}<small class="bad">{p.lastError}</small>{/if}
            </td>
            <td>{p.lastAttempt ? relativeTime(p.lastAttempt) : 'Never'}</td>
            <td>
              {p.open ? 'Unlocked' : 'Locked since restart'}
              {#if !p.open && p.lastSuccess}<small>Last copy {shortDate(p.lastSuccess)}</small>{/if}
            </td>
          </tr>
        {:else}
          <tr><td colspan="4" class="none">Nobody has joined yet.</td></tr>
        {/each}
      </tbody>
    </table>

    <div class="now">
      <button
        class="btn btn-sm btn-outline"
        disabled={admin.busy}
        onclick={() => void admin.runBackups()}
      >
        Back up now
      </button>
    </div>
  {/if}

  {#if overview}
    <section class="card" aria-labelledby="backup-place">
      <span class="eyebrow" id="backup-place">Where backups go</span>
      <p class="hint">
        A copy of everybody’s vault is sent there, encrypted with its owner’s key: you can restore
        it, not read it. A bucket costs what its provider charges. On the server this is
        <code>jatayu admin backup set --to …</code>.
      </p>

      <label class="field-label" for="backup-to">Folder on the server, or bucket</label>
      <input
        id="backup-to"
        class="field"
        placeholder="/backups or s3://bucket/folder"
        autocomplete="off"
        spellcheck="false"
        bind:value={to}
      />
      {#if bucket}
        <label class="field-label" for="backup-endpoint">Service address (R2, B2, MinIO)</label>
        <input
          id="backup-endpoint"
          class="field"
          placeholder="Leave empty to keep it as it is"
          autocomplete="off"
          spellcheck="false"
          bind:value={endpoint}
        />
        <label class="field-label" for="backup-key-id">Access key ID</label>
        <input
          id="backup-key-id"
          class="field"
          placeholder="Leave empty to keep the saved one"
          autocomplete="off"
          spellcheck="false"
          bind:value={accessKeyId}
        />
        <label class="field-label" for="backup-secret">Secret access key</label>
        <input
          id="backup-secret"
          class="field"
          type="password"
          autocomplete="off"
          bind:value={secretAccessKey}
        />
      {/if}

      <label class="field-label" for="backup-every">How often</label>
      <select id="backup-every" class="field" bind:value={everyHours}>
        {#each FREQUENCY_CHOICES as choice (choice.value)}
          <option value={choice.value}>{choice.label}</option>
        {/each}
      </select>
      <label class="field-label" for="backup-copies">Copies kept for each person</label>
      <input
        id="backup-copies"
        class="field"
        type="number"
        min="1"
        max={MAX_KEEP}
        step="1"
        bind:value={keep}
      />

      <div class="row">
        <span class="notice" role="status">{said ?? ''}</span>
        <button
          class="btn btn-outline btn-sm"
          disabled={!to.trim() || admin.busy}
          onclick={() => void save()}
        >
          Save
        </button>
      </div>
    </section>
    {#if admin.error}<p class="error" role="alert">{admin.error}</p>{/if}
  {/if}
</div>

<style>
  .backups {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    min-width: 0;
  }
  p {
    margin: 0;
  }
  .banner {
    padding: var(--sp-3);
    border-radius: var(--radius);
    background: var(--bg-sunken);
    font-size: var(--text-sm);
  }
  .now {
    display: flex;
  }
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
  .row {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: var(--sp-3);
  }
  .row .notice {
    margin-right: auto;
  }
  .facts {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    font-size: var(--text-sm);
  }
  .facts div {
    display: flex;
    gap: var(--sp-3);
  }
  .facts span {
    min-width: 80px;
    color: var(--fg-subtle);
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-size: var(--text-sm);
  }
  th {
    text-align: left;
    padding: var(--sp-2);
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-weight: 500;
  }
  td {
    padding: var(--sp-2);
    border-top: 1px solid var(--border);
    vertical-align: top;
  }
  small {
    display: block;
    color: var(--fg-subtle);
  }
  small.bad {
    color: var(--danger);
  }
  .none {
    color: var(--fg-subtle);
  }
  code {
    padding: 1px 4px;
    border-radius: 4px;
    background: var(--bg-sunken);
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    user-select: text;
  }
</style>

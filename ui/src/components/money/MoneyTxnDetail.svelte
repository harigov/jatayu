<script lang="ts">
  // One transaction, in the rail beside the list.
  //
  // Two halves, drawn as two: what the bank says (the date, the amount, its
  // name for the payee, its raw description line), which every sync can
  // rewrite and nothing here edits; and what the person says (the category,
  // their own name for the payee, a note, whether it counts), which no sync
  // ever touches. The bank's description is shown as it came, as plain text
  // -- a transfer memo is the sender's own words, and is treated as such.
  //
  // Text fields save when they lose focus or Enter is pressed, rather than
  // on every key: each save is a write to the vault, and half a payee name
  // is not a name anybody meant.
  //
  // Delete is offered only for what was imported or typed in -- a bank's
  // line would come straight back with the next sync -- and the store asks
  // before it deletes.

  import { money } from '../../lib/money/money.svelte'
  import { bankCategoryWords, payeeName, readablePayee } from '../../lib/money/money'
  import { dateFormat, longDate } from '../../lib/format'
  import { phone } from '../../lib/phone/phone.svelte'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import { askByVoice } from '../../lib/ui/action-pane.svelte'
  import type { ActionPaneSpec } from '../../lib/ui/action-pane'
  import type { MoneyCategoryId, Txn } from '../../lib/types'
  import DetailShell from '../ui/DetailShell.svelte'
  import Prop from '../ui/Prop.svelte'
  import MoneyAmount from './MoneyAmount.svelte'
  import MoneyCategoryPicker from './MoneyCategoryPicker.svelte'

  const { txn }: { txn: Txn } = $props()

  /** Short enough for the rail to say on one line. */
  const shortDay = dateFormat({ weekday: 'short', day: 'numeric', month: 'short', year: 'numeric' })

  const account = $derived(money.accountById(txn.accountId))
  const category = $derived(money.categoryById(txn.category))
  const payee = $derived(payeeName(txn))
  const bankName = $derived(txn.origin === 'manual' ? txn.payee : readablePayee(txn.payee))
  /** The bank's line as it came, where the name above is not it. */
  const raw = $derived.by(() => {
    const line = txn.description || txn.payee
    return line && line !== payee ? line : ''
  })

  /** Who chose the category, in words. */
  const decidedBy = $derived.by(() => {
    switch (txn.categorizedBy.by) {
      case 'person':
        return 'Chosen by you'
      case 'rule':
        return 'Chosen by a rule'
      case 'bank':
        return txn.bankCategory
          ? `Bank’s category: ${bankCategoryWords(txn.bankCategory)}`
          : 'From the bank'
      default:
        return null
    }
  })

  const origin = $derived.by(() => {
    if (txn.origin === 'import') return 'Imported from a file'
    if (txn.origin === 'manual') return 'Typed in by you'
    const link = account?.linkId ? money.links.find((s) => s.link.id === account.linkId) : null
    return link ? `From ${link.link.name}` : 'From the bank'
  })

  // The date is the name of the page: the amount and the payee are in large
  // type on it.
  inTopBar(() =>
    txn
      ? { title: longDate(txn.date), back: { label: 'Transactions', run: () => money.open(null) } }
      : null,
  )

  // Everything to do with it, in the action pane: straight above it in the
  // rail, floating at a phone's foot. Changing what it says is done in place,
  // below; "Always put … in …" is a sentence under the category.
  const spec = $derived<ActionPaneSpec>({
    back: phone.on ? undefined : { label: 'Close the transaction', run: () => money.open(null) },
    voice: askByVoice(),
    actions: [
      money.canDelete(txn) && {
        id: 'delete',
        label: 'Delete…',
        icon: 'trash',
        danger: true,
        run: () => void money.deleteTxns([txn.id]),
      },
    ],
  })

  function savePayee(value: string) {
    const next = value.trim()
    if (next === txn.payeeOverride) return
    void money.setPayee(txn.id, next)
  }

  function saveNote(value: string) {
    if (value === txn.note) return
    void money.setNote(txn.id, value)
  }

  /** "Always put this payee in this category": the store says what it sorted, under the list. */
  function makeRule() {
    const id = txn.category
    if (id) void money.ruleFromTxn(txn, id)
  }

  /** Enter in a one-line field commits it, the way leaving it does. */
  function commitOnEnter(e: KeyboardEvent & { currentTarget: HTMLInputElement }) {
    if (e.key === 'Enter') {
      e.preventDefault()
      e.currentTarget.blur()
    }
  }
</script>

<aside class="detail" aria-label="Transaction">
  <!-- A phone has the way back in its top bar: `inTopBar`, above. -->
  <DetailShell {spec} label="Actions for this transaction">
    <div class="body scroll">
      <div class="hero" class:excluded={txn.excluded}>
        <MoneyAmount amount={txn.amount} currency={txn.currency} size="xl" struck={txn.excluded} />
        <span class="payee">{payee}</span>
        {#if txn.pending}<span class="pending">Pending</span>{/if}
      </div>

      {#key txn.id}
        <div class="props">
          <!-- A phone's top bar says the date. -->
          {#if !phone.on}
            <Prop label="Date"
              ><span>{shortDay.format(new Date(`${txn.date}T00:00:00`))}</span></Prop
            >
          {/if}
          {#if account}
            <Prop label="Account">
              <span>{account.name}{account.mask ? ` ··${account.mask}` : ''}</span>
            </Prop>
          {/if}
          <Prop label="Category">
            <MoneyCategoryPicker
              quiet
              value={txn.category}
              onchange={(id: MoneyCategoryId | null) => money.categorize([txn.id], id)}
              label="Category"
            />
          </Prop>
          <Prop
            label="Payee"
            for="txn-payee"
            tip="Your name for it. Leave empty to use the bank’s."
          >
            <input
              id="txn-payee"
              class="field-quiet payee-field"
              value={txn.payeeOverride}
              placeholder={bankName || 'No name from the bank'}
              autocomplete="off"
              spellcheck="false"
              onchange={(e) => savePayee(e.currentTarget.value)}
              onkeydown={commitOnEnter}
            />
          </Prop>
          <Prop label="Source"><span>{origin}</span></Prop>
        </div>

        {#if decidedBy || (category && payee) || (txn.payeeOverride && txn.payee)}
          <section>
            {#if decidedBy}
              <p
                class="hint"
                title={txn.categorizedBy.by === 'bank' ? txn.bankCategory : undefined}
              >
                {decidedBy}
              </p>
            {/if}
            {#if category && payee}
              <button class="link" onclick={makeRule}>Always put {payee} in {category.name}</button>
              <p class="hint">Creates a rule for this and future transactions.</p>
            {/if}
            {#if txn.payeeOverride && txn.payee}
              <p class="hint">
                The bank calls it {bankName}.
                <button class="link inline" onclick={() => void money.setPayee(txn.id, '')}>
                  Use that
                </button>
              </p>
            {/if}
          </section>
        {/if}

        <section>
          <label class="field-label" for="txn-note">Note</label>
          <textarea
            id="txn-note"
            class="field note"
            rows="3"
            value={txn.note}
            placeholder="Add a note"
            onchange={(e) => saveNote(e.currentTarget.value)}
          ></textarea>
        </section>

        <section>
          <label class="toggle">
            <input
              type="checkbox"
              checked={txn.excluded}
              onchange={(e) => void money.setExcluded([txn.id], e.currentTarget.checked)}
            />
            <span>
              <b>Leave out of reports and budgets</b>
              <small
                >Use for transfers between your accounts, or anything that isn’t spending.</small
              >
            </span>
          </label>
        </section>
      {/key}

      {#if raw}
        <section>
          <span class="field-label">Bank’s description</span>
          <p class="raw">{raw}</p>
        </section>
      {/if}
    </div>
  </DetailShell>
</aside>

<style>
  /* The rail every app's detail is: `TaskDetail`'s width and surface. */
  .detail {
    width: 340px;
    flex: none;
    display: flex;
    flex-direction: column;
    min-height: 0;
    background: var(--bg-panel);
    border-left: 1px solid var(--border);
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 0 var(--sp-4) var(--sp-8);
    display: flex;
    flex-direction: column;
    gap: var(--sp-5);
  }

  .hero {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .hero.excluded {
    color: var(--fg-subtle);
  }
  .payee {
    font-size: var(--text-md);
    font-weight: 600;
    color: var(--fg);
    overflow-wrap: anywhere;
    user-select: text;
  }
  .field-label {
    margin-bottom: 2px;
  }
  .payee-field {
    width: 100%;
  }

  .pending {
    font-size: var(--text-sm);
    font-weight: 500;
    color: var(--fg-muted);
  }

  section {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    min-width: 0;
  }
  .note {
    font-size: var(--text-sm);
  }
  .hint {
    margin: 2px 0 0;
    font-size: var(--text-xs);
    overflow-wrap: anywhere;
  }

  .link {
    align-self: flex-start;
    margin-top: var(--sp-1);
    color: var(--accent);
    font-size: var(--text-sm);
    font-weight: 500;
    text-align: left;
    overflow-wrap: anywhere;
  }
  .link:hover {
    text-decoration: underline;
  }
  .link.inline {
    margin: 0 0 0 var(--sp-1);
    font-size: inherit;
  }

  .toggle {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-3);
    cursor: pointer;
  }
  .toggle input {
    flex: none;
    margin-top: 3px;
  }
  .toggle span {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .toggle b {
    font-size: var(--text-sm);
    font-weight: 500;
  }
  .toggle small {
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    line-height: var(--leading-snug);
  }

  /* The bank's own line, verbatim: monospaced, because these are often
     fixed-width codes ("POS 1234 SQ *CAFE"), and selectable. */
  .raw {
    margin: 0;
    padding: var(--sp-2);
    border-radius: var(--radius-sm);
    background: var(--bg-sunken);
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    line-height: var(--leading-snug);
    color: var(--fg-muted);
    overflow-wrap: anywhere;
    white-space: pre-wrap;
    user-select: text;
  }

  /* ── A phone ──────────────────────────────────────────────────────────
     A page of its own, the whole width, with fields and links a finger can
     aim at. */
  :global([data-phone]) .detail {
    width: 100%;
    border-left: 0;
  }
  :global([data-phone]) .body {
    padding: var(--sp-2) var(--sp-4) var(--fab-clear);
  }
  :global([data-phone]) .hint,
  :global([data-phone]) .toggle small {
    font-size: var(--text-sm);
  }
  :global([data-phone]) .link {
    display: inline-flex;
    align-items: center;
    min-height: 40px;
  }
  :global([data-phone]) .link.inline {
    display: inline;
    min-height: 0;
  }
  :global([data-phone]) .toggle {
    padding: var(--sp-1) 0;
  }
  :global([data-phone]) .toggle input {
    width: 22px;
    height: 22px;
  }
</style>

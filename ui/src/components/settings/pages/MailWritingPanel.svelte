<script lang="ts">
  // Settings → Mail writing: what the person has to say about how the model
  // writes mail for them, whether it may read their calendar and their notes
  // to do it, and what it has learned from the replies they sent -- shown, so it can be put
  // right or forgotten, rather than kept somewhere they cannot see.
  //
  // Under Mail and for the same reason: it is about the mail, and it
  // is the models that read it. Also here, what every message is checked for
  // when Send is pressed -- answered in `MailCompose.svelte`. The signature is
  // not here, because that is one per account and belongs with the account.
  // See `jatayu_core::mail::writing` and `jatayu_core::mail::learning`.
  //
  // Three tabs, because one column of all of it was taller than the window
  // and put the Save in the middle of the scroll, with the learned notes --
  // saved by their own buttons -- under it. What you say, the calendar and the
  // notes; the checks; and learning, whose switch is part of the draft and whose
  // notes are not. The draft is this component's, so one Save at the foot of
  // any tab saves what was changed on all three.

  import { onDestroy } from 'svelte'
  import { accounts } from '../../../lib/accounts/accounts.svelte'
  import { api } from '../../../lib/api'
  import { isLoopback } from '../../../lib/assistant/agent'
  import { errorMessage, handle, isLocked } from '../../../lib/errors'
  import { relativeTime } from '../../../lib/format'
  import { models } from '../../../lib/models/models.svelte'
  import { notify } from '../../../lib/ui/notify.svelte'
  import { settingsParts } from '../../../lib/settings/settings-map'
  import { takesPart } from '../../../lib/settings/settings-part.svelte'
  import type { MailWriting, VoiceLearningView } from '../../../lib/types'
  import ConfirmDialog from '../../ui/ConfirmDialog.svelte'
  import Icon from '../../ui/Icon.svelte'
  import Loading from '../../ui/Loading.svelte'
  import SubTabs from '../../ui/SubTabs.svelte'
  import LinkRow from '../LinkRow.svelte'
  import SaveBar from '../SaveBar.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'

  /** `MAX_INSTRUCTIONS_CHARS` in `crates/jatayu-core/src/mail/writing.rs`. */
  const MAX_INSTRUCTIONS = 4_000
  /** `MAX_NOTES_CHARS` in `crates/jatayu-core/src/mail/learning.rs`. */
  const MAX_NOTES = 2_000
  /** `MAX_SEND_CHECKS` in `crates/jatayu-core/src/mail/writing.rs`. */
  const MAX_CHECKS = 12
  /** `MAX_SEND_CHECK_CHARS`, the same file's. */
  const MAX_CHECK_CHARS = 200
  /** Offered while there are none, one tap each: what most people want said
   *  of mail before it goes. */
  const SUGGESTED_CHECKS = [
    'The tone is friendly',
    'The grammar and spelling are correct',
    "It says clearly what I'm asking for",
  ]

  /** A check as this pane edits it: `on` always there to bind to, on when
   *  the record leaves it out, as the backend reads one. */
  type EditingCheck = { text: string; on: boolean }

  /** `MailWriting` as this pane edits it: `learn` and the checks always there
   *  to bind to, `learn` on for a record saved before it existed, as the
   *  backend reads one. */
  type Editing = Omit<MailWriting, 'sendChecks'> & { learn: boolean; sendChecks: EditingCheck[] }

  function editable(writing: MailWriting): Editing {
    return {
      ...writing,
      learn: writing.learn !== false,
      sendChecks: (writing.sendChecks ?? []).map((c) => ({ text: c.text, on: c.on !== false })),
    }
  }

  let draft = $state<Editing | null>(null)
  /** Whether learning is on as saved -- what the backend goes by, whatever
   *  the box says before Save. */
  let savedLearn = $state(true)
  let loadError = $state<string | null>(null)
  let notice = $state<string | null>(null)
  let problem = $state<string | null>(null)
  let saving = $state(false)
  const tabs = settingsParts('writing')
  let sub = $state('how')
  takesPart(
    tabs.map((p) => p.id),
    (id) => (sub = id),
  )
  /** The draft as saved, which is what Save waits to differ from. */
  let savedKey = $state('')

  let noticeTimer: ReturnType<typeof setTimeout> | null = null
  onDestroy(() => {
    if (noticeTimer) clearTimeout(noticeTimer)
  })

  // Fresh every time the tab opens, as the sorting pane is: a draft seeded
  // from a cached copy would save over what another window changed.
  void api
    .mailWriting()
    .then((writing) => {
      draft = editable(writing)
      savedLearn = draft.learn
      savedKey = JSON.stringify(draft)
    })
    .catch((e: unknown) => (loadError = errorMessage(e)))
  void accounts.load()
  void models.refresh()

  /** Every model that writes mail runs on this computer, which is when notes and
   *  tasks are used without anybody having said so (`MailWriting::notes_for`). */
  const writesHere = $derived.by(() => {
    const set = models.settings
    if (!set) return false
    return [set.small ?? set.medium, set.medium].every((m) => isLoopback(m.baseUrl))
  })

  // ── What it has learned ──────────────────────────────────────────────

  /** As last read or saved. */
  let learned = $state<VoiceLearningView | null>(null)
  let learnedError = $state<string | null>(null)
  /** The notes as they stand in the box: edited, perhaps, and not saved. */
  let notes = $state('')
  /** Which of the block's three things is under way. */
  let busy = $state<'save' | 'learn' | 'forget' | null>(null)
  /** "Forget what it learned" is asking first. */
  let forgetting = $state(false)

  void api
    .voiceLearning()
    .then(show)
    .catch((e: unknown) => (learnedError = errorMessage(e)))

  function show(view: VoiceLearningView) {
    learned = view
    notes = view.notes
  }

  /** The box says something other than what is saved. */
  const notesEdited = $derived(learned !== null && notes.trim() !== learned.notes.trim())
  /** Learning is on in the box; what the notes may be edited under. */
  const learnOn = $derived(draft?.learn !== false)
  /** And as saved, which is what a pass asked for now is refused without. */
  const canLearn = $derived(learnOn && savedLearn)

  const learnedLine = $derived.by(() => {
    if (!learned || !learned.notes.trim()) {
      return 'Nothing learned yet. It learns on its own once you have sent a few replies.'
    }
    const parts = [`Learned from ${learned.repliesRead.toLocaleString()} of your replies`]
    if (learned.learnedAt) parts.push(relativeTime(learned.learnedAt))
    if (learned.edited) parts.push('edited by you')
    return parts.join(' · ')
  })

  /** A refusal said where it is seen wherever Settings is open, the lock
   *  screen for a vault that locked meanwhile. */
  async function fail(title: string, e: unknown) {
    if (isLocked(e)) await handle(e)
    else notify.error(title, { body: errorMessage(e) })
  }

  async function saveNotes() {
    busy = 'save'
    try {
      show(await api.saveVoiceLearning(notes))
    } catch (e) {
      await fail('The notes could not be saved', e)
    } finally {
      busy = null
    }
  }

  /** A pass now, on the medium model: several seconds, and refused, saying
   *  why, when there is no reply it may read. */
  async function learnNow() {
    busy = 'learn'
    try {
      show(await api.learnFromReplies())
    } catch (e) {
      await fail('Could not learn from your replies', e)
    } finally {
      busy = null
    }
  }

  async function forget() {
    forgetting = false
    busy = 'forget'
    try {
      show(await api.saveVoiceLearning(''))
    } catch (e) {
      await fail('Could not forget what it learned', e)
    } finally {
      busy = null
    }
  }

  /** Nothing here reaches a model until an account has writing help on, and
   *  that is too surprising to leave someone to find out by waiting for it. */
  const nobodyOn = $derived(
    accounts.list.length > 0 && !accounts.list.some((a) => a.mailAi?.writing === true),
  )

  // ── Checks before sending ────────────────────────────────────────────

  /** What is typed in the box under the list, not yet one of them. */
  let newCheck = $state('')
  const checkCount = $derived(draft?.sendChecks.length ?? 0)
  const checkFull = $derived(checkCount >= MAX_CHECKS)

  function addCheck(text: string = newCheck) {
    if (!draft || draft.sendChecks.length >= MAX_CHECKS) return
    // One line, as the backend wants it; a pasted line break is a space.
    const said = text.replace(/\s+/g, ' ').trim()
    if (!said) return
    // The same check twice would be asked twice, and warned about twice.
    const again = draft.sendChecks.some((c) => c.text.trim().toLowerCase() === said.toLowerCase())
    if (!again) draft.sendChecks.push({ text: said, on: true })
    newCheck = ''
  }

  function removeCheck(index: number) {
    draft?.sendChecks.splice(index, 1)
  }

  // A check typed in the box and not added is a change too: Save takes it.
  const dirty = $derived(!!draft && (JSON.stringify(draft) !== savedKey || !!newCheck.trim()))

  async function save() {
    if (!draft) return
    notice = null
    problem = null
    // Typed in the box and not yet added is still meant: Save would lose it.
    addCheck()
    const sendChecks = draft.sendChecks.map((c) => ({ text: c.text.trim(), on: c.on }))
    if (sendChecks.some((c) => !c.text)) {
      problem = 'A check before sending has no words. Write it, or remove it.'
      return
    }
    saving = true
    try {
      draft = editable(await api.saveMailWriting({ ...$state.snapshot(draft), sendChecks }))
      savedLearn = draft.learn
      savedKey = JSON.stringify(draft)
      notice = 'Saved.'
      if (noticeTimer) clearTimeout(noticeTimer)
      noticeTimer = setTimeout(() => {
        noticeTimer = null
        notice = null
      }, 4000)
    } catch (e) {
      problem = errorMessage(e)
    } finally {
      saving = false
    }
  }
</script>

{#if !draft && loadError}
  <p class="set-problem" role="alert">Mail writing could not be read: {loadError}</p>
{:else if !draft}
  <Loading />
{:else}
  <SubTabs {tabs} bind:value={sub} label="Mail writing" />

  {#if nobodyOn}
    <div class="set-card set-notice">
      <LinkRow
        label="Writing help is off on every account"
        hint="None of this is used until it is switched on under AI features."
        tab="ai"
        part="mail"
      />
    </div>
  {/if}

  {#if sub === 'how'}
    <SettingsSection
      title="How you write"
      note="What it cannot work out from your sent mail. This wins where the two disagree."
      info="Used for suggested replies, Write with AI, rewrites, drafts prepared ahead and mail the assistant drafts. It cannot make up facts for you. For something true of one account only, say which address."
    >
      <div class="set-pad">
        <textarea
          class="field"
          aria-label="How you write"
          rows="9"
          maxlength={MAX_INSTRUCTIONS}
          placeholder="Short and direct, no pleasantries. I never say &quot;hope you're well&quot;. First names, always. A bit warmer with customers. I sign off &quot;Thanks&quot; with colleagues and with nothing at all with friends. No meetings before 10 or on Fridays."
          bind:value={draft.instructions}
        ></textarea>
      </div>
    </SettingsSection>

    <SettingsSection title="Your calendar">
      <SwitchRow
        label="Use my calendar to suggest meeting times"
        hint="Sends the next four weeks of your shown calendars to the model: times and titles."
        info="Never descriptions or guest lists. Accounts with writing help off get times only. Events with others or a place are busy; your own blocks can give way. Weekdays 9 to 5 unless you say otherwise. An unreadable calendar means no times."
        checked={draft.useCalendar}
        onchange={(on: boolean) => draft && (draft.useCalendar = on)}
      />
    </SettingsSection>

    <SettingsSection title="Your notes and tasks">
      <SwitchRow
        label="Use my notes and tasks to answer mail"
        hint="Sends the few that match a message to the model that writes your mail."
        info="Found on this computer by the words they share with the mail. At most seven, and none for somebody you have never written to. The model is told never to mention them. Until you choose, only a model on this computer is given any."
        checked={draft.useNotes ?? writesHere}
        onchange={(on: boolean) => draft && (draft.useNotes = on)}
      />
    </SettingsSection>
  {:else if sub === 'checks'}
    <SettingsSection
      title="Checks before sending"
      note="Your sorting or smaller model reads each message on Send. You can still send."
      info="Each check that is on is run when you press Send, and one that does not pass warns you. It needs writing help on for the account you send from."
    >
      {#if draft.sendChecks.length > 0}
        <ul class="set-list" aria-label="Checks before sending">
          {#each draft.sendChecks as check, i (i)}
            <li>
              <input
                class="switch"
                type="checkbox"
                role="switch"
                bind:checked={check.on}
                aria-label="Run check {i + 1} before sending"
                title={check.on ? 'On: runs when you send' : 'Off: kept, but not run'}
              />
              <input
                class="field set-item"
                class:off={!check.on}
                bind:value={check.text}
                maxlength={MAX_CHECK_CHARS}
                aria-label="Check {i + 1}"
              />
              <button
                type="button"
                class="btn btn-sm btn-ghost-danger"
                aria-label="Remove this check"
                onclick={() => removeCheck(i)}>Remove</button
              >
            </li>
          {/each}
        </ul>
      {/if}
      <div class="set-pad">
        <form
          class="set-inline"
          onsubmit={(e) => {
            e.preventDefault()
            addCheck()
          }}
        >
          <input
            class="field"
            bind:value={newCheck}
            maxlength={MAX_CHECK_CHARS}
            placeholder="The tone is friendly"
            aria-label="A new check"
            disabled={checkFull}
          />
          <button class="btn btn-outline" disabled={checkFull || !newCheck.trim()}>Add</button>
        </form>
        {#if checkFull}
          <p class="set-after">That is the most there can be: {MAX_CHECKS}.</p>
        {:else if draft.sendChecks.length === 0}
          <div class="set-buttons set-after">
            {#each SUGGESTED_CHECKS as suggestion (suggestion)}
              <button
                class="btn btn-sm btn-outline suggestion"
                onclick={() => addCheck(suggestion)}
              >
                <Icon name="plus" size={12} />
                {suggestion}
              </button>
            {/each}
          </div>
        {/if}
      </div>
    </SettingsSection>
  {:else}
    <SettingsSection title="Your replies">
      <SwitchRow
        label="Learn from the replies I send"
        hint="Your replies are read by the model and kept as short notes on how you reply."
        info="Now and then each reply, the message it answered and any suggestions are read. Only accounts with writing help on, same model. The notes go with everything it writes; How you write wins."
        checked={draft.learn}
        onchange={(on: boolean) => draft && (draft.learn = on)}
      />
    </SettingsSection>

    <!-- Apart from the switch above: what is in it is saved by its own
         buttons, and the Save at the foot is only for the switch. -->
    <SettingsSection title="What it has learned" note="The notes have their own Save notes button.">
      <div class="set-pad">
        {#if learnedError}
          <p class="set-problem" role="alert">
            What it has learned could not be read: {learnedError}
          </p>
        {:else if !learned}
          <Loading />
        {:else}
          <textarea
            class="field"
            aria-label="What it has learned"
            rows="7"
            maxlength={MAX_NOTES}
            placeholder="Nothing yet."
            disabled={!learnOn || busy !== null}
            bind:value={notes}
          ></textarea>
          <p class="set-after">{learnedLine}</p>
          <div class="set-buttons set-after">
            <button
              class="btn btn-sm btn-outline"
              disabled={!canLearn || notesEdited || busy !== null}
              title={notesEdited ? 'Save or undo your changes to the notes first' : undefined}
              aria-busy={busy === 'learn'}
              onclick={() => void learnNow()}
            >
              {busy === 'learn' ? 'Learning…' : 'Learn now'}
            </button>
            <button
              class="btn btn-sm btn-outline"
              disabled={!learnOn || !notesEdited || busy !== null}
              onclick={() => void saveNotes()}
            >
              {busy === 'save' ? 'Saving…' : 'Save notes'}
            </button>
            <!-- Not held back with learning off: forgetting is what somebody
                 switching it off may well want next. -->
            {#if learned.notes.trim()}
              <button
                class="btn btn-sm btn-ghost-danger forget"
                disabled={busy !== null}
                onclick={() => (forgetting = true)}
              >
                {busy === 'forget' ? 'Forgetting…' : 'Forget what it learned'}
              </button>
            {/if}
          </div>
          {#if !learnOn}
            <p class="set-after">
              Learning is off, so these notes are left as they are and nothing new is learned.
            </p>
          {:else if !savedLearn}
            <p class="set-after">Save to switch learning on, then it can learn.</p>
          {/if}
        {/if}
      </div>
    </SettingsSection>
  {/if}

  <SaveBar {dirty} {saving} {notice} {problem} onsave={save} />
{/if}

{#if forgetting}
  <ConfirmDialog
    title="Forget what it learned?"
    detail="The notes go, and the next time it learns it starts again from your recent replies. What you wrote under How you write stays."
    confirmLabel="Forget"
    onconfirm={() => void forget()}
    oncancel={() => (forgetting = false)}
  />
{/if}

<style>
  textarea {
    resize: vertical;
    line-height: var(--leading-normal);
  }
  /* A check left in the list but not run. */
  .field.off {
    color: var(--fg-subtle);
  }
  .set-after {
    margin-top: var(--sp-2);
  }
  .forget {
    margin-left: auto;
  }
  .suggestion {
    height: auto;
    min-height: 28px;
    white-space: normal;
  }
</style>

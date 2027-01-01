<script lang="ts">
  // The interview: Jatayu asking, one topic to a screen. Nothing here is
  // required -- every screen can be passed over -- and nothing is written; the
  // answers are handed to `onfinish` whole, and what they turn into is the
  // review's business. Prefilled from `answers`, so asking again starts from
  // what was said last time.

  import { phone, stepsOnBack } from '../../lib/phone/phone.svelte'
  import { todayIso } from '../../lib/time'
  import DateField from '../ui/DateField.svelte'
  import TimeField from '../ui/TimeField.svelte'
  import { agent } from '../../lib/assistant/agent.svelte'
  import { lookOf } from '../../lib/assistant/companion'
  import { workingDays } from '../../lib/locale'
  import { HOBBIES, INTERESTS, PUSHES, TONES, WEEKDAYS } from '../../lib/onboarding/interview'
  import type { InterviewAnswers } from '../../lib/types'
  import Companion from '../assistant/Companion.svelte'
  import Segmented from '../ui/Segmented.svelte'

  let {
    answers,
    onfinish,
    oncancel,
    finishLabel = 'Done',
  }: {
    answers: InterviewAnswers
    /** The last screen's button, or the last "Skip": the answers as they stand. */
    onfinish: (answers: InterviewAnswers) => void
    /** Where there is somewhere to go back to (a sheet): a "Cancel" on the first screen. */
    oncancel?: () => void
    finishLabel?: string
  } = $props()

  // The interview's own copy: Back and Next never lose a word.
  // svelte-ignore state_referenced_locally
  const a = $state<InterviewAnswers>(structuredClone($state.snapshot(answers)))

  const look = $derived(lookOf(agent.settings?.companion) ?? lookOf(undefined)!)

  const QUESTIONS = [
    'What should Jatayu call you, and where are you?',
    'How should Jatayu talk to you?',
    'What do you like to read about?',
    'What does your week look like?',
    'Who matters most to you?',
    'What matters most right now?',
    'What do you do when you’re not working?',
    'Anything else Jatayu should know?',
  ]
  let at = $state(0)
  const last = $derived(at === QUESTIONS.length - 1)

  function toggle(list: string[], id: string) {
    const i = list.indexOf(id)
    if (i >= 0) list.splice(i, 1)
    else list.push(id)
  }

  /** Rows nobody filled in are not family. */
  function finish() {
    a.family = a.family.filter((f) => f.name.trim())
    onfinish($state.snapshot(a))
  }

  /** The week is shown with the locale's working days ticked, once, where
   *  none are. */
  let offered = false
  /** Those days, until "Next" takes them: passed over, they are not an answer
   *  and are not written down as one. */
  let unaccepted: InterviewAnswers['workDays'] = []

  function show(n: number) {
    at = n
    if (n !== 3 || offered) return
    offered = true
    if (a.workDays.length) return
    unaccepted = workingDays()
    a.workDays = [...unaccepted]
  }

  function next() {
    if (at === 3) unaccepted = []
    if (last) finish()
    else show(at + 1)
  }

  function skipQuestion() {
    const untouched =
      at === 3 &&
      unaccepted.length > 0 &&
      a.workDays.length === unaccepted.length &&
      unaccepted.every((d) => a.workDays.includes(d))
    if (untouched) {
      a.workDays = []
      offered = false
    }
    show(at + 1)
  }

  /** "Skip this question" forgets nothing already typed on this screen. */
  function back() {
    if (at > 0) at--
    else oncancel?.()
  }

  // A phone's back is the question before, ahead of closing whatever the
  // interview stands in.
  stepsOnBack(() => (phone.on ? at : 0), back)

  /** Three lines, because the answer is one thing to a line. */
  const PRIORITY_EXAMPLE =
    'Finish the budget\nRun a half marathon in spring\nSpend more evenings with the kids'
</script>

<section class="interview">
  <header class="asking">
    <div class="bird" aria-hidden="true">
      <Companion {look} act="ask" width={84} height={74} name="Jatayu" />
    </div>
    <div class="ask">
      <span class="eyebrow">Question {at + 1} of {QUESTIONS.length}</span>
      <h3>{QUESTIONS[at]}</h3>
    </div>
  </header>

  <div class="body">
    {#if at === 0}
      <label class="q">
        <span class="field-label">Your name, as you would like to hear it</span>
        <input class="field" bind:value={a.callMe} placeholder="Alma" maxlength="200" />
      </label>
      <label class="q">
        <span class="field-label">Your city</span>
        <input class="field" bind:value={a.city} placeholder="Lisbon" maxlength="200" />
        <span class="hint">A rough answer is fine. It sets your local weather.</span>
      </label>
    {:else if at === 1}
      <div class="q">
        <span class="field-label" id="q-tone">Choose any that sound like you</span>
        <div class="chips" role="group" aria-labelledby="q-tone">
          {#each TONES as t (t.id)}
            <button
              class="chip"
              class:on={a.tone.includes(t.id)}
              aria-pressed={a.tone.includes(t.id)}
              onclick={() => toggle(a.tone, t.id)}>{t.label}</button
            >
          {/each}
        </div>
      </div>
      <div class="q">
        <span class="field-label" id="q-push">When you put something off, Jatayu should</span>
        <Segmented
          value={a.push}
          options={PUSHES.map((p) => ({ value: p.id, label: p.label }))}
          onchange={(id: string) => (a.push = a.push === id ? '' : id)}
          labelledby="q-push"
        />
        <span class="hint"
          >{PUSHES.find((p) => p.id === a.push)?.hint ?? 'Pick one, or leave it.'}</span
        >
      </div>
      <label class="q">
        <span class="field-label">Anything that annoys you</span>
        <input
          class="field"
          bind:value={a.dislikes}
          placeholder="Exclamation marks, long introductions, emoji"
        />
      </label>
      <label class="q">
        <span class="field-label">The language Jatayu should answer in</span>
        <input class="field" bind:value={a.language} placeholder="English" maxlength="60" />
      </label>
    {:else if at === 2}
      <div class="q">
        <span class="field-label" id="q-interests">Pick what you follow</span>
        <div class="chips" role="group" aria-labelledby="q-interests">
          {#each INTERESTS as c (c.id)}
            <button
              class="chip"
              class:on={a.interests.includes(c.id)}
              aria-pressed={a.interests.includes(c.id)}
              onclick={() => toggle(a.interests, c.id)}>{c.label}</button
            >
          {/each}
        </div>
      </div>
      <label class="q">
        <span class="field-label">Teams, artists, shows you follow</span>
        <textarea
          class="field"
          rows="3"
          bind:value={a.interestsMore}
          placeholder="Arsenal, Nils Frahm, Severance"
        ></textarea>
        <span class="hint">Use commas or new lines. The Feed puts these first.</span>
      </label>
    {:else if at === 3}
      <div class="times">
        <div class="q">
          <span class="field-label">You wake up around</span>
          <TimeField label="You wake up around" bind:value={a.wake} />
        </div>
        <div class="q">
          <span class="field-label">You go to bed around</span>
          <TimeField label="You go to bed around" bind:value={a.sleep} />
        </div>
      </div>
      <div class="q">
        <span class="field-label" id="q-days">You work on</span>
        <div class="chips" role="group" aria-labelledby="q-days">
          {#each WEEKDAYS as d (d.id)}
            <button
              class="chip"
              class:on={a.workDays.includes(d.id)}
              aria-pressed={a.workDays.includes(d.id)}
              aria-label={d.long}
              onclick={() => toggle(a.workDays, d.id)}>{d.label}</button
            >
          {/each}
        </div>
      </div>
      <div class="times">
        <div class="q">
          <span class="field-label">From</span>
          <TimeField label="Work from" bind:value={a.workStart} />
        </div>
        <div class="q">
          <span class="field-label">Until</span>
          <TimeField label="Work until" bind:value={a.workEnd} />
        </div>
      </div>
      <label class="q">
        <span class="field-label">Anything else about your week</span>
        <textarea
          class="field"
          rows="2"
          bind:value={a.scheduleMore}
          placeholder="Fridays I work from home. Sunday evening is for planning."
        ></textarea>
      </label>
    {:else if at === 4}
      <div class="family">
        {#each a.family as f, i (i)}
          <div class="member">
            <input
              class="field m-name"
              bind:value={f.name}
              placeholder="Name"
              aria-label="Name of person {i + 1}"
            />
            <input
              class="field m-rel"
              bind:value={f.relationship}
              placeholder="Partner, daughter, friend"
              aria-label="How you know person {i + 1}"
            />
            <div class="m-birth">
              <span class="m-birth-label">Birthday (optional)</span>
              <DateField
                bind:value={f.birthday}
                max={todayIso()}
                label="Birthday of person {i + 1}"
              />
            </div>
            <button
              class="btn btn-sm m-remove"
              aria-label="Remove person {i + 1}"
              onclick={() => a.family.splice(i, 1)}>Remove</button
            >
          </div>
        {/each}
        <div>
          <button
            class="btn btn-outline btn-sm"
            onclick={() => a.family.push({ name: '', relationship: '', birthday: '' })}
            >Add person</button
          >
        </div>
        <span class="hint">
          Birthdays are optional. Each person goes on your Contacts shelf, so Jatayu can remind you
          to wish them well and to keep in touch.
        </span>
      </div>
      <label class="q">
        <span class="field-label">Anything else Jatayu should know about them</span>
        <textarea class="field" rows="2" bind:value={a.familyMore}></textarea>
      </label>
    {:else if at === 5}
      <label class="q">
        <span class="field-label">One per line</span>
        <textarea class="field" rows="5" bind:value={a.priorities} placeholder={PRIORITY_EXAMPLE}
        ></textarea>
        <span class="hint">
          The first line is this month’s priority. Each line becomes a goal you can change.
        </span>
      </label>
    {:else if at === 6}
      <div class="q">
        <span class="field-label" id="q-hobbies">Pick what you enjoy</span>
        <div class="chips" role="group" aria-labelledby="q-hobbies">
          {#each HOBBIES as h (h.id)}
            <button
              class="chip"
              class:on={a.hobbies.includes(h.id)}
              aria-pressed={a.hobbies.includes(h.id)}
              onclick={() => toggle(a.hobbies, h.id)}>{h.label}</button
            >
          {/each}
        </div>
      </div>
      <label class="q">
        <span class="field-label">Anything else</span>
        <textarea
          class="field"
          rows="2"
          bind:value={a.hobbiesMore}
          placeholder="I restore old bicycles."
        ></textarea>
      </label>
    {:else}
      <label class="q">
        <span class="field-label">In your own words</span>
        <textarea
          class="field"
          rows="5"
          bind:value={a.soulMore}
          placeholder="Tell me when I’m wrong. Don’t flatter me. Keep my mornings quiet."
        ></textarea>
        <span class="hint">It goes into Jatayu’s personality as written.</span>
      </label>
    {/if}
  </div>

  <div class="nav save-row">
    {#if at > 0 || oncancel}
      <button class="btn" onclick={back}>{at > 0 ? 'Back' : 'Cancel'}</button>
    {/if}
    <span class="grow"></span>
    {#if !last}
      <button class="btn skip" onclick={skipQuestion}
        >Skip<span class="long"> this question</span></button
      >
    {/if}
    <button class="btn btn-primary" onclick={next}>{last ? finishLabel : 'Next'}</button>
  </div>
</section>

<style>
  .interview {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
  }
  .asking {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
  }
  .bird {
    flex: none;
    width: 84px;
    height: 74px;
  }
  .ask h3 {
    margin: var(--sp-1) 0 0;
    font-size: var(--text-md);
    font-weight: 600;
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
  }
  .q {
    display: block;
  }
  .q .hint {
    display: block;
    margin-top: var(--sp-1);
  }
  .times {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--sp-3);
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
  .chip {
    min-height: var(--ctl);
    padding: 0 var(--sp-3);
    border-radius: var(--radius-pill);
    font-size: var(--text-sm);
    color: var(--fg-muted);
    background: var(--bg-hover);
    transition:
      background var(--fast) var(--ease),
      color var(--fast) var(--ease);
  }
  .chip:hover {
    color: var(--fg);
  }
  .chip.on {
    background: var(--bg-active);
    color: var(--fg);
    font-weight: 500;
  }
  .family {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .member {
    display: grid;
    grid-template-columns: 1.2fr 1.2fr 1fr auto;
    gap: var(--sp-2);
    align-items: center;
  }
  .grow {
    flex: 1;
  }
  .m-birth {
    display: block;
  }
  .m-birth-label {
    display: none;
  }
  @media (max-width: 560px) {
    .member {
      grid-template-columns: 1fr 1fr;
    }
    .times {
      grid-template-columns: 1fr;
    }
  }

  /* ── Phones ─────────────────────────────────────────────────────────── */
  :global([data-phone]) .chips {
    gap: var(--sp-3) var(--sp-2);
  }
  :global([data-phone]) .chip {
    min-height: 44px;
    padding: 0 var(--sp-4);
    font-size: var(--text-base);
  }
  :global([data-phone]) .body :global(.field) {
    font-size: var(--text-md);
  }
  :global([data-phone]) .times {
    grid-template-columns: 1fr 1fr;
  }
  :global([data-phone]) .times :global(.field) {
    width: 100%;
    min-width: 0;
    min-height: 44px;
  }
  :global([data-phone]) .asking {
    gap: var(--sp-2);
  }
  /* One person is one card: name, how you know them, birthday, remove. */
  :global([data-phone]) .member {
    grid-template-columns: 1fr;
    gap: var(--sp-2);
    padding: var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }
  :global([data-phone]) .member :global(.field) {
    width: 100%;
    min-height: 44px;
  }
  :global([data-phone]) .m-birth-label {
    display: block;
    margin-bottom: var(--sp-1);
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  :global([data-phone]) .m-remove {
    justify-self: end;
    min-height: 44px;
  }
  :global([data-phone]) .family > div > .btn,
  :global([data-phone]) .nav .btn {
    min-height: 44px;
  }
  /* Back / Skip / Next must fit 320 px: the long form of "Skip" goes. */
  :global([data-phone]) .nav {
    flex-wrap: nowrap;
    gap: var(--sp-2);
  }
  :global([data-phone]) .nav .btn {
    padding-inline: var(--sp-3);
    white-space: nowrap;
  }
  :global([data-phone]) .nav .long {
    display: none;
  }
  @media (min-width: 420px) {
    :global([data-phone]) .nav .long {
      display: inline;
    }
  }
</style>

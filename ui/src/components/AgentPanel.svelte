<script lang="ts">
  // Settings → Assistant: whether to use it, who it is, what it may do, when it
  // acts on its own and what it may do on this computer.
  //
  // Which model it runs on is under Models, its web access under Web search,
  // and its memory, skills, routines and briefs are pages of their own.
  //
  // Everything saves as it is changed, one field at a time (`agent.change`),
  // except the soul: a paragraph is written over several minutes and is sent
  // with every message, so a half-written one must not be, and it has its own
  // Save.

  import { onDestroy } from 'svelte'
  import { providerLabel } from '../lib/accounts'
  import { isLoopback } from '../lib/agent'
  import { agent } from '../lib/agent.svelte'
  import { assistant } from '../lib/assistant.svelte'
  import { assistantDay } from '../lib/assistant-day.svelte'
  import { PROPOSAL_KIND_LABELS } from '../lib/dream'
  import { models } from '../lib/models.svelte'
  import { settingsParts } from '../lib/settings-map'
  import { takesPart } from '../lib/settings-part.svelte'
  import { app } from '../lib/state.svelte'
  import { shownTab } from '../lib/subtabs'
  import { PROPOSAL_KINDS } from '../lib/types'
  import type { AgentSettings, ProposalKind, Push } from '../lib/types'
  import InterviewSheet from './interview/InterviewSheet.svelte'
  import type { Applied } from './interview/apply'
  import Loading from './Loading.svelte'
  import SubTabs from './SubTabs.svelte'
  import Advanced from './settings/Advanced.svelte'
  import ChoiceRow from './settings/ChoiceRow.svelte'
  import InfoTip from './settings/InfoTip.svelte'
  import LinkRow from './settings/LinkRow.svelte'
  import NumberRow from './settings/NumberRow.svelte'
  import SettingsSection from './settings/SettingsSection.svelte'
  import SwitchRow from './settings/SwitchRow.svelte'

  // The tab can be opened before the round trip has come back.
  void agent.load()
  void agent.loadMemories()
  void models.load()

  const settings = $derived(agent.settings)

  const tabs = $derived(
    settingsParts('assistant').filter((p) => {
      if (p.id === 'proactive') return app.supportsProposals || settings?.dreaming === true
      if (p.id === 'computer') return app.can('runPrograms')
      return true
    }),
  )
  let picked = $state('who')
  takesPart(
    settingsParts('assistant').map((p) => p.id),
    (id) => (picked = id),
  )
  const sub = $derived(shownTab(tabs, picked))

  async function change(patch: Partial<AgentSettings>) {
    const wasDreaming = agent.settings?.dreaming === true
    if (!(await agent.change(patch))) return false
    // The three dream routines are made the moment dreaming is switched on
    // (`Vault::set_dreaming`), so the routines pane has to be told to look.
    if (patch.dreaming && !wasDreaming) await assistant.refresh()
    // Whether it is proactive at all follows these settings, and What it did
    // and About you draw from its day.
    if (assistantDay.loaded) void assistantDay.refresh()
    return true
  }

  // ── The model ────────────────────────────────────────────────────────

  /**
   * Is every model on this machine?
   *
   * Every one, not only the medium model the conversations run on: a research
   * job the assistant starts runs on the large one with the same tools, and
   * reads the vault there; a quick ask reads a journal entry on the small
   * one. "Nothing leaves it" is only true when all of them are here.
   */
  const local = $derived.by(() => {
    const s = models.settings
    if (!s) return false
    return [s.large, s.medium, s.small].every((t) => t == null || isLoopback(t.baseUrl))
  })

  // ── The soul ─────────────────────────────────────────────────────────

  /** What has been typed and not saved, or null while the box is as stored. */
  let soul = $state<string | null>(null)
  const soulDirty = $derived(soul !== null && soul !== (settings?.instructions ?? ''))
  let savingSoul = $state(false)
  let saved = $state(false)
  let savedTimer: ReturnType<typeof setTimeout> | null = null

  async function saveSoul() {
    const typed = soul
    if (typed === null) return
    savingSoul = true
    saved = false
    const ok = await change({ instructions: typed })
    savingSoul = false
    if (!ok) return
    // Typed on since: that is still unsaved.
    if (soul === typed) soul = null
    saved = true
    if (savedTimer) clearTimeout(savedTimer)
    savedTimer = setTimeout(() => (saved = false), 4000)
  }
  onDestroy(() => {
    if (savedTimer) clearTimeout(savedTimer)
  })

  // "Help me write this": the interview's sheet, which saves the soul itself,
  // so the box goes back to what is stored.
  let helping = $state(false)
  function helped(results: Applied[]) {
    if (results.some((r) => r.ok)) soul = null
  }

  // ── Memory ───────────────────────────────────────────────────────────

  const remembered = $derived(agent.memories.length)

  // ── Proactive ────────────────────────────────────────────────────────

  /** The journals the owner has opened to the assistant, one by one. */
  const opened = $derived(app.ownJournals.filter((j) => j.assistantLearns))

  const PUSHES: { value: Push; label: string; about: string }[] = [
    { value: 'gentle', label: 'Gentle', about: 'Mentions things once, and lets them go.' },
    { value: 'steady', label: 'Steady', about: 'Comes back to what matters, without nagging.' },
    { value: 'firm', label: 'Firm', about: 'Holds you to what you said, and says so.' },
  ]
  /** The service's defaults, which a vault that has never said gets. */
  const DEFAULT_PUSH: Push = 'steady'
  const DEFAULT_MAX_CONTACTS = 8
  const DEFAULT_MAX_DEEP = 3
  const DEFAULT_MAX_CHECKS = 48
  const push = $derived(settings?.push ?? DEFAULT_PUSH)

  /**
   * `denied` names what is refused rather than what is allowed, so a kind
   * added in a later build starts allowed. See `docs/plans/dreaming.md`.
   */
  function toggleKind(kind: ProposalKind, allowed: boolean) {
    const denied = new Set(agent.settings?.proposals?.denied ?? [])
    if (allowed) denied.delete(kind)
    else denied.add(kind)
    void change({ proposals: { denied: [...denied] } })
  }
</script>

{#if !agent.supported}
  <div class="set-card">
    <p class="set-pad">
      This vault's storage does not carry the assistant's conversations, so there is nothing to
      configure. A SQLite or Postgres vault does.
    </p>
  </div>
{:else if !settings}
  <Loading centred />
{:else}
  <div class="set-card top">
    <!-- The one switch that sends what was written to a computer its owner
         does not run, so where it goes is said beside it. -->
    <SwitchRow
      label="Use the assistant"
      hint={local
        ? 'What you ask about is read by models on this computer. Nothing leaves it.'
        : 'What you ask about, and what it reads, goes to your models’ providers.'}
      checked={settings.enabled}
      onchange={(enabled: boolean) => change({ enabled })}
    />
    <LinkRow
      label="Model"
      hint={!models.settings || models.usable('medium')
        ? 'The medium model, chosen under Models.'
        : 'It still needs a key.'}
      value={models.settings
        ? `${models.settings.medium.model} at ${providerLabel(models.settings.medium.baseUrl)}`
        : null}
      tab="models"
    />
  </div>

  <SubTabs {tabs} bind:value={() => sub, (v: string) => (picked = v)} label="Assistant sections" />

  {#if sub === 'who'}
    <SettingsSection
      title="Soul"
      note="Who you want it to be. Sent with every message."
      info="Its temperament and house style, read before its own instructions, which it keeps. Your assistant is called Jatayu: the wake word is trained on that name."
    >
      {#snippet aside()}
        <button class="btn btn-sm btn-outline" onclick={() => (helping = true)}>
          Help me write this
        </button>
      {/snippet}
      <div class="set-pad soul">
        <textarea
          class="field"
          rows="7"
          aria-label="Soul"
          placeholder="Be terse. Call me by my first name. I plan on Sunday evenings. Never use exclamation marks."
          value={soul ?? settings.instructions}
          oninput={(e) => {
            soul = e.currentTarget.value
            saved = false
          }}
        ></textarea>
        <div class="set-buttons end">
          {#if saved}
            <span class="status" role="status">Saved.</span>
          {:else if soulDirty}
            <span class="status">Not saved yet</span>
          {/if}
          <button
            class="btn btn-primary"
            disabled={!soulDirty || savingSoul}
            onclick={() => void saveSoul()}
          >
            {savingSoul ? 'Saving…' : 'Save'}
          </button>
        </div>
      </div>
    </SettingsSection>
  {:else if sub === 'behaviour'}
    <SettingsSection title="Permissions">
      <SwitchRow
        label="Ask before deleting anything"
        hint="There is no undo in this application. Leaving this on is the undo."
        checked={settings.confirmDestructive}
        onchange={(confirmDestructive: boolean) => change({ confirmDestructive })}
      />
      {#if app.supportsProposals}
        <SwitchRow
          label="Save a routine’s deletions and sends for me"
          hint="Unwatched, it leaves them as proposals for you instead of giving up."
          checked={settings.parkUnattended ?? false}
          onchange={(parkUnattended: boolean) => change({ parkUnattended })}
        />
      {/if}
      <SwitchRow
        label="Let it remember things about you"
        hint="Short notes it keeps between conversations."
        checked={settings.remember}
        onchange={(remember: boolean) => change({ remember })}
      />
      <LinkRow
        label="What it remembers"
        hint="Kept by topic. It reads each topic’s gist when a conversation starts."
        value={remembered > 0
          ? `${remembered} ${remembered === 1 ? 'thing' : 'things'}`
          : settings.remember
            ? 'Nothing yet'
            : 'Off'}
        tab="memory"
      />
    </SettingsSection>
    <SettingsSection title="Limits">
      <NumberRow
        label="Steps per request"
        hint="Tool calls before it gives up on a request. A ceiling, not a target."
        min={1}
        max={100}
        value={settings.maxSteps}
        onchange={(n: number | null) => n !== null && change({ maxSteps: n })}
      />
    </SettingsSection>
  {:else if sub === 'proactive'}
    {#if app.supportsProposals}
      <SettingsSection title="Dreaming">
        <SwitchRow
          label="Let it dream"
          hint="Sends your records, and what you are doing, to your models. It only proposes."
          info="Overnight the large model reads tasks, calendar, time, readings, notes, meeting notes and mail headers, then proposes and plans your day. Through the day the small model sees the app in front, microphone use and time away."
          checked={settings.dreaming ?? false}
          onchange={(dreaming: boolean) => change({ dreaming })}
        />
        {#if settings.dreaming}
          <SwitchRow
            child
            label="Learn from journals opened to it"
            hint={opened.length === 0
              ? 'No journal is open to it. Each has its own switch in its settings.'
              : `Open to it: ${opened.map((j) => j.name).join(', ')}.`}
            info="Each journal has its own switch in its settings, off until you turn it on. What it learns names the journal and the day, and is never quoted back. Off here, it reads none of them."
            checked={settings.learnFromJournals ?? true}
            onchange={(learnFromJournals: boolean) => change({ learnFromJournals })}
          />
          <div class="set-group">
            What it may propose
            <InfoTip
              label="What it may propose"
              text="A kind switched off is never proposed: the assistant behaves as though it had nothing to say about it."
            />
          </div>
          <div class="set-ticks">
            {#each PROPOSAL_KINDS as kind (kind)}
              <label>
                <input
                  type="checkbox"
                  checked={!(settings.proposals?.denied?.includes(kind) ?? false)}
                  onchange={(e) => toggleKind(kind, e.currentTarget.checked)}
                />
                {PROPOSAL_KIND_LABELS[kind]}
              </label>
            {/each}
          </div>
          <LinkRow label="Dream routines" hint="When it dreams, and what about." tab="routines" />
        {/if}
      </SettingsSection>
    {/if}
    <SettingsSection title="Reaching you">
      {#if settings.dreaming}
        <SwitchRow
          label="Reach out"
          hint="Off, it practises: it keeps what it would have said and sends nothing."
          info="Before letting it, read what it would have said under Activity, in What it did."
          checked={settings.reachOut ?? false}
          onchange={(reachOut: boolean) => change({ reachOut })}
        />
        <SwitchRow
          label="Let it call"
          hint="Only for what matters, after a message did not land, and never at night."
          checked={settings.calls ?? false}
          onchange={(calls: boolean) => change({ calls })}
        />
        <ChoiceRow
          label="How hard it pushes"
          hint={PUSHES.find((p) => p.value === push)?.about}
          value={push}
          options={PUSHES}
          onchange={(v: Push) => change({ push: v })}
        />
        <LinkRow label="Quiet hours" tab="notices" part="quiet" />
        <Advanced>
          <NumberRow
            label="Contacts a day"
            hint="Unprompted, besides the day’s two conversations."
            info="The most times a day it reaches out on its own, every way together. At 0 it keeps to the two conversations."
            min={0}
            max={30}
            value={settings.maxContacts ?? DEFAULT_MAX_CONTACTS}
            onchange={(n: number | null) => n !== null && change({ maxContacts: n })}
          />
          <NumberRow
            label="Times a day to think it through"
            hint="Uses the large model. These cost the most."
            info="How often, through the day, it stops to think hard and rewrite its picture of your day, Think now included. The night’s planning is not counted."
            min={0}
            max={8}
            value={settings.maxDeep ?? DEFAULT_MAX_DEEP}
            onchange={(n: number | null) => n !== null && change({ maxDeep: n })}
          />
          <NumberRow
            label="Quick looks a day"
            hint="The small model, when something happens. Cheap."
            info="A meeting ends, you come back to the desk, or a time it chose comes. Most looks end in doing nothing."
            min={4}
            max={200}
            value={settings.maxChecks ?? DEFAULT_MAX_CHECKS}
            onchange={(n: number | null) => n !== null && change({ maxChecks: n })}
          />
        </Advanced>
      {:else}
        <p class="set-pad">It reaches out on its own only while it is dreaming.</p>
      {/if}
    </SettingsSection>
  {:else}
    <!-- Not under the web switch: opening a link in your own browser, and the
         volume, are not the assistant reaching out to anywhere. It is only
         ever for somebody at this computer, which has to be said beside it.
         Absent is on, as the service has it. -->
    <SettingsSection title="This computer">
      <SwitchRow
        label="Let it act on this computer"
        hint="Only while you are at it. Never from a chat, a routine or a job."
        info="Opens links, apps and files, searches websites in your browser, controls music and volume, Do Not Disturb, dark mode and Night Light, locks the screen, copies, and sets timers."
        checked={settings.desktop ?? true}
        onchange={(desktop: boolean) => change({ desktop })}
      />
      {#if settings.desktop ?? true}
        <SwitchRow
          child
          label="Let it see your screen"
          hint="Sends a picture of your screen to your model when you ask. Not kept."
          checked={settings.seeScreen ?? true}
          onchange={(seeScreen: boolean) => change({ seeScreen })}
        />
        <SwitchRow
          child
          label="Let it use your mouse and keyboard"
          hint="Asks before sending or deleting. Touch the mouse or a key to stop it."
          info="It clicks, types and scrolls in your apps. It asks before it starts in an app, and every time before it sends, buys or deletes something."
          checked={(settings.useComputer ?? true) && (settings.seeScreen ?? true)}
          disabled={!(settings.seeScreen ?? true)}
          onchange={(useComputer: boolean) => change({ useComputer })}
        />
        <LinkRow
          label="Site shortcuts"
          hint="Websites it can search by name in your browser."
          tab="web"
          part="sites"
        />
      {/if}
    </SettingsSection>
  {/if}

  {#if helping}
    <InterviewSheet onclose={() => (helping = false)} onapplied={helped} />
  {/if}
{/if}

<style>
  .top {
    margin-bottom: var(--sp-5);
  }
  .soul {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
  .soul textarea {
    resize: vertical;
    line-height: var(--leading-normal);
  }
  .status {
    color: var(--fg-subtle);
  }
</style>

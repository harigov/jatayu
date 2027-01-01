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
  import { providerLabel } from '../../../lib/accounts/accounts'
  import { api } from '../../../lib/api'
  import { isLoopback } from '../../../lib/assistant/agent'
  import { deskInfo } from '../../../lib/assistant/desk'
  import { agent } from '../../../lib/assistant/agent.svelte'
  import { assistant } from '../../../lib/assistant/assistant.svelte'
  import { PROPOSAL_KIND_LABELS } from '../../../lib/assistant/dream'
  import { models } from '../../../lib/models/models.svelte'
  import { settingsParts } from '../../../lib/settings/settings-map'
  import { settingsPartShown } from '../../../lib/settings/settings-shown'
  import { takesPart } from '../../../lib/settings/settings-part.svelte'
  import { app } from '../../../lib/state.svelte'
  import { shownTab } from '../../../lib/ui/subtabs'
  import { PROPOSAL_KINDS } from '../../../lib/types'
  import type { AgentSettings, DeskAbilities, ProposalKind, Push } from '../../../lib/types'
  import InterviewSheet from '../../interview/InterviewSheet.svelte'
  import type { Applied } from '../../interview/apply'
  import Loading from '../../ui/Loading.svelte'
  import SubTabs from '../../ui/SubTabs.svelte'
  import Advanced from '../Advanced.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import InfoTip from '../../ui/InfoTip.svelte'
  import LinkRow from '../LinkRow.svelte'
  import NumberRow from '../NumberRow.svelte'
  import PlacesSection from '../parts/PlacesSection.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'

  // The tab can be opened before the round trip has come back.
  void agent.load()
  void agent.loadMemories()
  void models.load()

  const settings = $derived(agent.settings)

  /** What this computer lets Jatayu do, as its own shell reports it. */
  let can = $state<DeskAbilities | null>(null)
  void api
    .deskAbilities()
    .then((a) => (can = a))
    .catch(() => {})

  const tabs = $derived(
    settingsParts('assistant').filter((p) => settingsPartShown('assistant', p.id)),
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
      This vault’s storage can’t run Assistant. Use a vault stored in SQLite or Postgres.
    </p>
  </div>
{:else if !settings}
  <Loading centred />
{:else}
  <SubTabs {tabs} bind:value={() => sub, (v: string) => (picked = v)} label="Assistant sections" />

  {#if sub === 'who'}
    <div class="set-card top">
      <!-- The one switch that sends what was written to a computer its owner
           does not run, so where it goes is said beside it. -->
      <SwitchRow
        label="Use Assistant"
        hint={local
          ? 'Your models run on this computer, so they send nothing out.'
          : 'What you ask, and what Jatayu reads to answer, goes to your AI provider.'}
        checked={settings.enabled}
        onchange={(enabled: boolean) => change({ enabled })}
      />
      <LinkRow
        label="Model"
        hint={!models.settings || models.usable('medium')
          ? 'The Everyday model. Change it in Models.'
          : 'Add an API key to start.'}
        value={models.settings
          ? `${models.settings.medium.model} at ${providerLabel(models.settings.medium.baseUrl)}`
          : null}
        tab="models"
      />
    </div>

    <SettingsSection
      title="Personality"
      note="How you want Jatayu to talk and behave. Sent with every message."
      info="Tone and habits, added to Jatayu’s built-in instructions. The name stays Jatayu, so calling it by name works."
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
          aria-label="Personality"
          placeholder="Keep it short. Call me by my first name. I plan on Sunday evenings."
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
        hint="When you ask for it yourself, things you can restore go without a question."
        checked={settings.confirmDestructive}
        onchange={(confirmDestructive: boolean) => change({ confirmDestructive })}
      />
      {#if app.supportsProposals}
        <SwitchRow
          label="Let routines ask me later"
          hint="A routine’s deletions and sends wait for your OK as suggestions."
          checked={settings.parkUnattended ?? false}
          onchange={(parkUnattended: boolean) => change({ parkUnattended })}
        />
      {/if}
      <SwitchRow
        label="Let Jatayu remember things about you"
        hint="Short notes it keeps between chats."
        checked={settings.remember}
        onchange={(remember: boolean) => change({ remember })}
      />
      <LinkRow
        label="What Jatayu remembers"
        hint="Sorted by topic. See, edit or forget anything."
        value={remembered > 0
          ? `${remembered} ${remembered === 1 ? 'memory' : 'memories'}`
          : settings.remember
            ? 'Nothing yet'
            : 'Off'}
        tab="memory"
      />
    </SettingsSection>
    <SettingsSection title="Limits">
      <NumberRow
        label="Most steps per request"
        hint="The most actions Jatayu takes for one request. Most need only a few."
        min={1}
        max={100}
        value={settings.maxSteps}
        onchange={(n: number | null) => n !== null && change({ maxSteps: n })}
      />
    </SettingsSection>
  {:else if sub === 'proactive'}
    {#if app.supportsProposals}
      <SettingsSection title="Nightly review">
        <SwitchRow
          label="Let Jatayu review your day"
          hint="Sends your data and activity to your AI provider. You can undo what it changes."
          info="Overnight, the Deep model reads tasks, calendar, time, trackers, notes, meeting notes and mail headers, and plans your day. By day, the Fast model sees your current app, mic use and time away."
          checked={settings.dreaming ?? false}
          onchange={(dreaming: boolean) => change({ dreaming })}
        />
        {#if !settings.dreaming}
          <p class="set-pad">Turn this on to let Jatayu message you too.</p>
        {:else}
          <SwitchRow
            child
            label="Learn from my journals"
            hint={opened.length === 0
              ? 'No journal is shared yet. Turn one on in its settings.'
              : `Shared: ${opened.map((j) => j.name).join(', ')}.`}
            info="Each journal has its own switch, off by default. Jatayu notes what it learned and when, and never quotes it back. Off here, it reads none."
            checked={settings.learnFromJournals ?? true}
            onchange={(learnFromJournals: boolean) => change({ learnFromJournals })}
          />
          <div class="set-group">
            What Jatayu may suggest
            <InfoTip
              label="What Jatayu may suggest"
              text="Jatayu never suggests an unchecked kind."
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
          <LinkRow
            label="Nightly review times"
            hint="Change the times in Routines."
            tab="routines"
          />
        {/if}
      </SettingsSection>
    {/if}
    {#if settings.dreaming}
      <SettingsSection title="Reaching you">
        <SwitchRow
          label="Message me first"
          hint="Off: nothing is sent. Jatayu keeps what it would have said."
          info="Before turning this on, read a few days of what it would have said, in Activity, under Background work."
          checked={settings.reachOut ?? false}
          onchange={(reachOut: boolean) => change({ reachOut })}
        />
        <!-- A phone with its own vault has nothing to ring it from. -->
        {#if !app.vaultOnThisPhone}
          <SwitchRow
            label="Let Jatayu call me"
            hint="Only for important things you missed, and never at night."
            checked={settings.calls ?? false}
            onchange={(calls: boolean) => change({ calls })}
          />
        {/if}
        <ChoiceRow
          label="How much it follows up"
          hint={PUSHES.find((p) => p.value === push)?.about}
          value={push}
          options={PUSHES}
          onchange={(v: Push) => change({ push: v })}
        />
        <LinkRow label="Quiet hours" tab="notices" part="quiet" />
        <Advanced>
          <NumberRow
            label="Messages a day"
            hint="The most it sends on its own, besides the two daily check-ins."
            info="Counts messages, cards and calls together. At 0 you only get the two daily check-ins."
            min={0}
            max={30}
            value={settings.maxContacts ?? DEFAULT_MAX_CONTACTS}
            onchange={(n: number | null) => n !== null && change({ maxContacts: n })}
          />
          <NumberRow
            label="Deeper reviews a day"
            hint="Uses the Deep model, so these cost the most."
            info="How often Jatayu may rethink your day, including Think now. Overnight planning isn’t counted."
            min={0}
            max={8}
            value={settings.maxDeep ?? DEFAULT_MAX_DEEP}
            onchange={(n: number | null) => n !== null && change({ maxDeep: n })}
          />
          <NumberRow
            label="Quick checks a day"
            hint="A cheap check by the Fast model when something changes."
            info="For example, when a meeting ends or you return to your desk. Most checks do nothing."
            min={4}
            max={200}
            value={settings.maxChecks ?? DEFAULT_MAX_CHECKS}
            onchange={(n: number | null) => n !== null && change({ maxChecks: n })}
          />
        </Advanced>
      </SettingsSection>
    {/if}
  {:else}
    <!-- Not under the web switch: opening a link in your own browser, and the
         volume, are not the assistant reaching out to anywhere. It is only
         ever for somebody at this computer, which has to be said beside it.
         Absent is off, as the service has it. -->
    <SettingsSection title="This computer">
      <SwitchRow
        label="Let Jatayu act on this computer"
        hint="Only when you ask from this computer. Never from routines or background work."
        info={deskInfo(can)}
        checked={settings.desktop ?? false}
        onchange={(desktop: boolean) => change({ desktop })}
      />
      {#if settings.desktop ?? false}
        <SwitchRow
          child
          label="Let Jatayu see your screen"
          hint="Sends a screenshot to your AI provider when you ask. It isn’t kept."
          checked={settings.seeScreen ?? false}
          onchange={(seeScreen: boolean) => change({ seeScreen })}
        />
        <SwitchRow
          child
          label="Let Jatayu use your mouse and keyboard"
          hint="Asks before sending or deleting. Touch the mouse or a key to stop it."
          info="Jatayu clicks, types and scrolls in your apps. It asks before starting in an app, and before sending, buying or deleting."
          checked={(settings.useComputer ?? false) && (settings.seeScreen ?? false)}
          disabled={!(settings.seeScreen ?? false)}
          onchange={(useComputer: boolean) => change({ useComputer })}
        />
        <LinkRow
          label="Site shortcuts"
          hint="Websites Jatayu can search by name."
          tab="web"
          part="sites"
        />
      {/if}
    </SettingsSection>
    {#if can?.go}
      <PlacesSection
        on={(settings.desktop ?? false) &&
          (settings.seeScreen ?? false) &&
          (settings.useComputer ?? false)}
      />
    {/if}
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

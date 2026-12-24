<script lang="ts">
  // Settings → AI features: what the models are used for, for the whole
  // application. Models says which model does each size of work and where it
  // runs; this says what they are asked to do.
  //
  // Two tabs, by where the work happens: in Mail, and in the other apps.
  // Everything here applies the moment it is ticked, so the page has no Save.
  //
  // The mail switches are still stored per account (`Account.mailAi`) -- the
  // backend gates every one of them per account, and an account the
  // assistant has not been told it may read stays off whatever is ticked
  // here. A switch here sets every account it is allowed on, and says which
  // ones it could not.

  import { api } from '../../../lib/api'
  import { agent } from '../../../lib/assistant/agent.svelte'
  import { accounts } from '../../../lib/accounts/accounts.svelte'
  import { DEFAULT_MAIL_AI, MAIL_AI_SWITCHES } from '../../../lib/accounts/accounts'
  import { errorMessage } from '../../../lib/errors'
  import { models } from '../../../lib/models/models.svelte'
  import { quick } from '../../../lib/assistant/quick.svelte'
  import { settingsParts } from '../../../lib/settings/settings-map'
  import { settingsPartShown } from '../../../lib/settings/settings-shown'
  import { takesPart } from '../../../lib/settings/settings-part.svelte'
  import { shownTab } from '../../../lib/ui/subtabs'
  import type { AccountView, FilingSettings, MailAi, QuickAskRow } from '../../../lib/types'
  import { plural } from '../../../lib/format'
  import SubTabs from '../../ui/SubTabs.svelte'
  import Advanced from '../Advanced.svelte'
  import LinkRow from '../LinkRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'

  void accounts.load()
  void models.refresh()
  void quick.load()
  void agent.loadSettings()

  let notice = $state<string | null>(null)

  // ── Mail ─────────────────────────────────────────────────────────────

  /** The accounts there is mail of to work on. */
  const mailAccounts = $derived(accounts.list.filter((a) => a.services.mail))

  /** Whether `key` may be switched on for `account`: the account's own "I
   *  understand" for the models as they are now -- except categorising on a
   *  decision model on this computer, which sends the mail nowhere. The same
   *  rule `ai_gate.rs` applies, so a tick here is never one the backend
   *  would then ignore. */
  function allowed(account: AccountView, key: keyof MailAi): boolean {
    const ack = models.acknowledgement
    if (ack != null && account.assistantProviderAcknowledged === ack) return true
    return key === 'categorize' && models.settings?.decision?.api === 'local'
  }

  /** Whether the acknowledgement every account is compared with has been
   *  read. Until it has -- the models still loading, or none set up -- no
   *  account can be said to be missing its box, so none is blamed. */
  const ackKnown = $derived(models.acknowledgement != null)

  /**
   * One switch, across every account.
   *
   * Drawn from the accounts it may be on for -- but an account that had it
   * on and then lost its "I understand" (the models moved to another
   * provider) still has it on, paused, and starts again the day the box is
   * ticked. That is said, not hidden, and switching off reaches it too: off
   * is never something an account needs permission for.
   */
  function mailState(key: keyof MailAi) {
    const isOn = (a: AccountView) => a.mailAi?.[key] ?? false
    const able = mailAccounts.filter((a) => allowed(a, key))
    const blocked = mailAccounts.filter((a) => !allowed(a, key))
    const paused = blocked.filter(isOn)
    const on = able.filter(isOn).length
    const onEverywhere = mailAccounts.filter(isOn).length
    return {
      /** How many accounts have it on, paused ones included, and how many do not. */
      onCount: onEverywhere,
      offCount: mailAccounts.length - onEverywhere,
      able,
      paused,
      /** Off, and waiting on their box before it can be on. */
      waiting: blocked.filter((a) => !isOn(a)),
      checked: able.length > 0 ? on === able.length : paused.length > 0,
      mixed: on > 0 && on < able.length,
      disabled: able.length === 0 && paused.length === 0,
    }
  }

  let mailSaving = $state(false)

  /**
   * On: every account the switch may be on for. Off: every account, the
   * paused ones included. One save each, then one reload. An account that
   * refuses is named in the notice and the rest still go: the switch then
   * reads as mixed, which is the truth.
   */
  async function setMailAi(key: keyof MailAi, on: boolean) {
    mailSaving = true
    notice = null
    const failed: string[] = []
    const targets = on ? mailState(key).able : mailAccounts
    for (const account of targets) {
      if ((account.mailAi?.[key] ?? false) === on) continue
      try {
        const mailAi = { ...DEFAULT_MAIL_AI, ...account.mailAi, [key]: on }
        await api.saveAccount($state.snapshot({ ...account, mailAi }))
      } catch (e) {
        failed.push(`${account.address}: ${errorMessage(e)}`)
      }
    }
    try {
      await accounts.refresh()
    } finally {
      if (failed.length) notice = failed.join(' ')
      mailSaving = false
    }
  }

  /** What each switch reads and which model reads it, then the longer story. */
  function mailWords(key: keyof MailAi): { hint: string; info?: string } {
    switch (key) {
      case 'categorize':
        return {
          hint: `Reads who, subject and the opening of each message, on the ${
            models.settings?.decision ? 'decision' : 'small'
          } model.`,
          info: 'Sorts new mail into Priority, Important, Other, Newsletters and Notifications, or your own categories. Also marks recent threads that need your reply or a nudge, reading the start of your last message too. A decision model, if set, takes over.',
        }
      case 'autoDraft':
        return {
          hint: 'A reply in your voice waits on threads that want one. Small model.',
        }
      case 'summaries':
        return { hint: "A short summary of a long thread, on request. Assistant's model." }
      case 'writing':
        return {
          hint: 'Drafts and polishes in your voice, learned from your replies. Medium model.',
          info: 'Three replies for mail that waits on you, written by the small model as it arrives. Drafts from a few words, and polishing. About once a day it reads recent replies and keeps notes on how you write. Mail writing steers all of it.',
        }
    }
  }

  // ── In the apps: the small model's quick asks ────────────────────────

  /**
   * The quick-ask switches, grouped the way the app bar is -- moved here from
   * the small model's card in Models, which now says only which model it is.
   *
   * Grouped rather than listed because twenty checkboxes in one column is a
   * wall nobody reads, and the decision somebody is actually making is
   * per-app: "the library may look things up, the journal may not".
   */
  const grouped = $derived(
    quick.asks.reduce<Record<string, QuickAskRow[]>>((acc, ask) => {
      ;(acc[ask.app] ??= []).push(ask)
      return acc
    }, {}),
  )

  /**
   * A quick-ask switch, saved on the spot: these are twenty checkboxes
   * somebody flicks one at a time, and round-tripping a whole settings
   * record per flick is how two panes open at once overwrite one another.
   */
  async function setAsk(name: string, on: boolean) {
    try {
      await quick.setAsk(name, on)
    } catch (e) {
      notice = errorMessage(e)
    }
  }

  // ── Filing ───────────────────────────────────────────────────────────
  //
  // Stored in the assistant's own settings (`AgentSettings.filing`). Absent
  // means all three on.

  const filing = $derived({
    on: true,
    newProjects: true,
    suggestNew: true,
    ...agent.settings?.filing,
  })

  const setFiling = (change: Partial<FilingSettings>) =>
    agent.change({ filing: { ...filing, ...change } })

  // ── The tabs ─────────────────────────────────────────────────────────

  /** Mail is not offered where the vault carries none. */
  const tabs = $derived(settingsParts('ai').filter((p) => settingsPartShown('ai', p.id)))
  let picked = $state('mail')
  takesPart(
    settingsParts('ai').map((p) => p.id),
    (id) => (picked = id),
  )
  const sub = $derived(shownTab(tabs, picked))
</script>

{#snippet modelsLink()}
  <LinkRow
    label="Models"
    hint="Which model does each size of work, and where it runs."
    tab="models"
  />
{/snippet}

{#if !agent.supported}
  <p class="set-pad set-empty">
    This vault's storage does not carry the assistant, so there is no model to use. A SQLite or
    Postgres vault does.
  </p>
{:else}
  {#if tabs.length > 1}
    <SubTabs {tabs} bind:value={() => sub, (v: string) => (picked = v)} label="AI features" />
  {/if}

  {#if sub === 'mail'}
    <SettingsSection
      title="Mail in the background"
      note="Runs as mail arrives, for accounts where you have ticked “I understand”."
      info="These run on their own as mail arrives or a thread is opened, not as something you ask for in chat."
    >
      {#if !ackKnown && models.settings}
        <LinkRow
          label="Set up a model"
          hint="None is set up to run these, so no account can be allowed yet."
          tab="models"
        />
      {/if}
      {#if mailAccounts.length === 0}
        <LinkRow label="Add a mail account" hint="No account carries mail yet." tab="accounts" />
      {:else}
        {#each MAIL_AI_SWITCHES as sw (sw.key)}
          {@const st = mailState(sw.key)}
          {@const words = mailWords(sw.key)}
          {@const held = ackKnown && (st.paused.length > 0 || st.waiting.length > 0)}
          <SwitchRow
            label={sw.label}
            hint={words.hint}
            info={words.info}
            checked={st.checked}
            mixed={st.mixed}
            disabled={st.disabled || mailSaving}
            onchange={(on: boolean) => setMailAi(sw.key, on)}
          />
          {#if st.mixed || held}
            <p class="set-pad follow">
              {st.onCount === 0
                ? 'Off for every account.'
                : `On for ${plural(st.onCount, 'account')}, off for ${st.offCount}.`}
              {st.mixed ? 'Switch it on to turn it on for all.' : ''}
            </p>
          {/if}
          {#if held}
            <Advanced label="Which accounts, and why">
              {#if st.paused.length > 0}
                <p class="set-pad">
                  Paused for {st.paused.map((a) => a.address).join(', ')} until {st.paused
                    .length === 1
                    ? 'its'
                    : 'their'} “I understand” box is ticked again; turning the switch off turns it off
                  there too.
                </p>
              {/if}
              {#if st.waiting.length > 0}
                <p class="set-pad">
                  Not for {st.waiting.map((a) => a.address).join(', ')}: {st.waiting.length === 1
                    ? 'its'
                    : 'their'} “I understand” box is not ticked.
                </p>
              {/if}
            </Advanced>
          {/if}
        {/each}
        <LinkRow
          label="Accounts"
          hint="“I understand” is under Agents in each mailbox’s settings."
          tab="accounts"
        />
      {/if}
    </SettingsSection>

    <SettingsSection title="Steering them">
      <LinkRow
        label="Mail categories"
        hint="Your own categories to sort mail into."
        tab="sorting"
        part="categories"
      />
      <LinkRow
        label="Mail writing"
        hint="What writing help knows about how you write."
        tab="writing"
      />
      {@render modelsLink()}
    </SettingsSection>
  {:else if sub === 'apps'}
    {#if agent.settings}
      <SettingsSection title="Filing">
        <SwitchRow
          label="File new tasks and projects"
          hint="Puts them under a project, goal or area. Decision model, else Small."
          info="A new task goes under a project, goal or area, and a new project under a goal or area. The decision model does it when one is set up in Models, otherwise the Small model."
          checked={filing.on}
          onchange={(on: boolean) => setFiling({ on })}
        />
        {#if filing.on}
          <SwitchRow
            label="Make a project when none fits"
            hint="Without asking."
            checked={filing.newProjects}
            child
            onchange={(newProjects: boolean) => setFiling({ newProjects })}
          />
          <SwitchRow
            label="Suggest new goals and areas"
            hint="Always asks first."
            checked={filing.suggestNew}
            child
            onchange={(suggestNew: boolean) => setFiling({ suggestNew })}
          />
        {/if}
      </SettingsSection>
    {/if}

    <SettingsSection
      title="Quick asks"
      plain
      note="Small requests the apps make to the small model. They never change what you typed."
      info="This is a separate switch from the assistant: wanting your shelves filled in is not wanting something to talk to. Each one says what it sends; the ones that read a journal entry start switched off."
    >
      <div class="groups">
        {#if !quick.configured}
          <div class="set-card">
            <LinkRow
              label="Set up a small model"
              hint="None is set up, so none of these run. They never use a bigger one."
              tab="models"
            />
          </div>
        {/if}
        <!-- Dimmed, not hidden, with no small model: the choices are still
             there for the day one is set up. -->
        {#each Object.entries(grouped) as [appName, asks] (appName)}
          <div class="set-card" class:dim={!quick.configured}>
            <div class="set-group">{appName}</div>
            {#each asks as ask (ask.name)}
              <SwitchRow
                label={ask.label}
                hint={ask.blurb}
                checked={ask.on}
                onchange={(on: boolean) => setAsk(ask.name, on)}
              />
            {/each}
          </div>
        {/each}
        <div class="set-card">{@render modelsLink()}</div>
      </div>
    </SettingsSection>
  {/if}

  {#if notice}<p class="set-problem" role="status">{notice}</p>{/if}
{/if}

<style>
  /* The line under a switch that says how its accounts differ belongs to it. */
  :global(.set-card) > .follow {
    border-top: 0;
    padding-top: 0;
  }
  .groups {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
  }
  .dim {
    opacity: 0.6;
  }
</style>

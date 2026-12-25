<script lang="ts">
  // Who the vault belongs to: Settings → About you.
  //
  // Four tabs that answer one question: the few fields the assistant reads,
  // what matters now, the areas of a life this vault files things under, and
  // the feedback the assistant may offer. See `AreasPanel` for why the areas
  // are here rather than in the Overview.
  //
  // They save differently on purpose. The fields are a form with a Save,
  // because a half-typed birthday must never be written; everything on the
  // other tabs is written as it is changed, so they have no Save beside them
  // to look as if it were theirs.
  //
  // The fields exist because the assistant was being asked to be a secretary
  // while knowing nothing about the person it worked for. Not their name, not
  // their age, not which city's weather matters, and none of that is something
  // a model should be inferring from the contents of somebody's journal.

  import DateField from '../../ui/DateField.svelte'
  import { api } from '../../../lib/api'
  import { settingsParts } from '../../../lib/settings/settings-map'
  import { settingsPartShown } from '../../../lib/settings/settings-shown'
  import { takesPart } from '../../../lib/settings/settings-part.svelte'
  import { app } from '../../../lib/state.svelte'
  import { shownTab } from '../../../lib/ui/subtabs'
  import { todayIso } from '../../../lib/time'
  import AreasPanel from '../parts/AreasPanel.svelte'
  import WhatMatters from '../parts/WhatMatters.svelte'
  import GrowthSettings from '../parts/GrowthSettings.svelte'
  import SubTabs from '../../ui/SubTabs.svelte'
  import SaveBar from '../SaveBar.svelte'
  import SettingRow from '../SettingRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import TextRow from '../TextRow.svelte'
  import type { Profile } from '../../../lib/types'

  let draft = $state<Profile | null>(null)
  let notice = $state<string | null>(null)
  let problem = $state<string | null>(null)
  let saving = $state(false)
  let noticeTimer: ReturnType<typeof setTimeout> | null = null
  // What was last read or written, to tell whether the fields have a change
  // waiting. The Save is on the About you tab only, so a name typed there and
  // then left for Areas would otherwise wait unsaved with nothing to say so.
  let saved = $state('')
  const unsaved = $derived(!!draft && JSON.stringify(draft) !== saved)

  // Areas only where the Overview is, what matters now and feedback only
  // where the assistant is.
  const tabs = $derived(
    settingsParts('profile')
      .filter((p) => settingsPartShown('profile', p.id))
      .map((p) => (p.id === 'you' && unsaved ? { ...p, label: `${p.label} (not saved)` } : p)),
  )
  let picked = $state('you')
  takesPart(
    settingsParts('profile').map((p) => p.id),
    (id) => (picked = id),
  )
  const shown = $derived(shownTab(tabs, picked))

  // Loaded here rather than in a store: nothing else in the interface draws
  // it yet, and a store would be a singleton kept in memory for one dialog.
  void (async () => {
    try {
      draft = await api.profile()
      saved = JSON.stringify(draft)
    } catch {
      // A profile that cannot be read leaves the fields empty and the Save
      // button honest about what it will do.
      draft = {
        firstName: '',
        lastName: '',
        born: null,
        gender: '',
        location: '',
        about: '',
      }
      saved = JSON.stringify(draft)
    }
  })()

  function touched() {
    if (noticeTimer) clearTimeout(noticeTimer)
    noticeTimer = null
    notice = null
    problem = null
  }

  async function save() {
    if (!draft) return
    touched()
    saving = true
    try {
      draft = await api.saveProfile($state.snapshot(draft))
      saved = JSON.stringify(draft)
      notice = 'Saved.'
      noticeTimer = setTimeout(() => (notice = null), 2400)
    } catch (e) {
      problem = e instanceof Error ? e.message : String(e)
    } finally {
      saving = false
    }
  }
</script>

{#if draft}
  {#if tabs.length > 1}
    <SubTabs {tabs} bind:value={() => shown, (v: string) => (picked = v)} label="About you" />
  {/if}

  {#if shown === 'you'}
    <SettingsSection
      title="Your details"
      note="Jatayu reads this in every chat and routine."
      info="For things that rarely change. Tell Jatayu anything else and it will remember."
    >
      <TextRow
        label="First name"
        value={draft.firstName}
        autocomplete="given-name"
        autocapitalize="words"
        enterkeyhint="next"
        oninput={(v: string) => {
          draft!.firstName = v
          touched()
        }}
      />
      <TextRow
        label="Last name"
        value={draft.lastName}
        autocomplete="family-name"
        autocapitalize="words"
        enterkeyhint="next"
        oninput={(v: string) => {
          draft!.lastName = v
          touched()
        }}
      />
      <SettingRow label="Born" for="profile-born" hint="Used to work out your age.">
        <DateField
          id="profile-born"
          max={todayIso()}
          value={draft.born ?? ''}
          onchange={(v: string) => {
            draft!.born = v || null
            touched()
          }}
        />
      </SettingRow>
      <TextRow
        label="Gender"
        hint="Write it your way. It only helps Jatayu address you."
        value={draft.gender}
        oninput={(v: string) => {
          draft!.gender = v
          touched()
        }}
      />
      <TextRow
        label="Where you live"
        placeholder="City"
        autocomplete="address-level2"
        autocapitalize="words"
        enterkeyhint="done"
        value={draft.location}
        oninput={(v: string) => {
          draft!.location = v
          touched()
        }}
      />
      <SettingRow label="In your own words" for="profile-about" stack>
        <textarea
          id="profile-about"
          class="field area"
          rows="12"
          placeholder="Your work, your family, what you want this year, what you care about."
          bind:value={draft.about}
          oninput={touched}
        ></textarea>
      </SettingRow>
    </SettingsSection>

    <SaveBar dirty={unsaved && !!app.status?.writable} {saving} {notice} {problem} onsave={save} />
  {:else if shown === 'now'}
    <WhatMatters />
  {:else if shown === 'feedback'}
    <GrowthSettings />
  {:else}
    <AreasPanel />
  {/if}
{/if}

<style>
  .area {
    resize: vertical;
    font-family: inherit;
    line-height: 1.5;
  }
</style>

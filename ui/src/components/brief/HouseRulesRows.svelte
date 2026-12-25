<script lang="ts">
  // The house rules, a row each: in Settings → Briefs, where each is saved as
  // it changes, and in setup, which saves them all on the way on.

  import { addHouseLine, toggleDay } from '../../lib/brief/brief'
  import type { HouseRules } from '../../lib/types'
  import { LETTERED_WEEK } from '../../lib/ui/week'
  import DayPicker from '../ui/DayPicker.svelte'
  import ListEditor from '../settings/ListEditor.svelte'
  import SettingRow from '../settings/SettingRow.svelte'
  import SwitchRow from '../settings/SwitchRow.svelte'

  let {
    rules,
    onchange,
    nested = false,
    show = 'all',
  }: {
    rules: HouseRules
    onchange: (patch: Partial<HouseRules>) => void
    /** Inside setup's form. */
    nested?: boolean
    /** Setup draws the days off first and the rest behind a disclosure. */
    show?: 'all' | 'daysOff' | 'more'
  } = $props()

  async function add(list: 'festivals' | 'first', typed: string): Promise<string | null> {
    const next = addHouseLine(rules[list], typed)
    if ('problem' in next) return next.problem
    onchange({ [list]: next.list })
    return null
  }

  function remove(list: 'festivals' | 'first', line: string) {
    onchange({ [list]: rules[list].filter((l) => l !== line) })
  }
</script>

{#if show !== 'more'}
  <SettingRow label="Days off" hint="Work shows on these only if it can’t wait.">
    <DayPicker
      week={LETTERED_WEEK}
      picked={rules.daysOff}
      ontoggle={(day) => onchange({ daysOff: toggleDay(rules.daysOff, day) })}
      label="Days off"
    />
  </SettingRow>
{/if}
{#if show !== 'daysOff'}
  <div class="rule">
    <SettingRow
      label="Festivals you keep"
      hint="Each is a day off. Use your calendar’s name for it."
    />
    <ListEditor
      {nested}
      label="Festivals you keep"
      items={rules.festivals}
      key={(line: string) => line}
      name={(line: string) => line}
      placeholder="Diwali"
      onadd={(typed: string) => add('festivals', typed)}
      onremove={(line: string) => remove('festivals', line)}
    />
  </div>
  <div class="rule">
    <SettingRow label="Who comes first" hint="What they ask and their dates come before others." />
    <ListEditor
      {nested}
      label="Who comes first"
      items={rules.first}
      key={(line: string) => line}
      name={(line: string) => line}
      placeholder="A name"
      onadd={(typed: string) => add('first', typed)}
      onremove={(line: string) => remove('first', line)}
    />
  </div>
  <SettingRow label="Evenings to keep free" hint="Jatayu suggests nothing for these evenings.">
    <DayPicker
      week={LETTERED_WEEK}
      picked={rules.evenings}
      ontoggle={(day) => onchange({ evenings: toggleDay(rules.evenings, day) })}
      label="Evenings to keep free"
    />
  </SettingRow>
  {#if !nested}
    <!-- Not in setup: nothing is connected yet. -->
    <SwitchRow
      label="Check connected services"
      hint="Slack, Drive and others you let routines use."
      info="Before a brief, Jatayu searches them for news of what is on its list. The search words go to that service, and what it finds goes to your AI model."
      checked={rules.connections}
      onchange={(connections: boolean) => onchange({ connections })}
    />
  {/if}
{/if}

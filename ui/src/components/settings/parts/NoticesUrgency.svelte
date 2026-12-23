<script lang="ts">
  // How much one source matters: its row under Each source in Settings →
  // Notifications, saying what the chosen one does. The words are
  // `notices.ts`'s, so the source's closed summary and this agree.

  import { URGENCIES, urgencyHint, urgencyLabel } from '../../../lib/notices/notices'
  import type { NoticeUrgency } from '../../../lib/types'
  import Choice from '../Choice.svelte'
  import SettingRow from '../SettingRow.svelte'

  let {
    value,
    label,
    onchange,
  }: {
    value: NoticeUrgency
    /** What the choice is called aloud: "How much Mail matters". */
    label: string
    onchange: (value: NoticeUrgency) => unknown
  } = $props()

  const options = URGENCIES.map((u) => ({ value: u, label: urgencyLabel(u) }))
</script>

<SettingRow label="How much it matters" hint={urgencyHint(value)}>
  <Choice {label} {value} {options} {onchange} />
</SettingRow>

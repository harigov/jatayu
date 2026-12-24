<script lang="ts">
  // Where a notice should reach the person: one source's choice, and a
  // standing request's. Auto first, then the channels a person may pick
  // (`CHOOSABLE_CHANNELS`), with what the chosen one does under the name.

  import { CHOOSABLE_CHANNELS, channelLabel } from '../../../lib/notices/notices'
  import type { NoticeChannel } from '../../../lib/types'
  import Choice from '../Choice.svelte'
  import SettingRow from '../SettingRow.svelte'

  let {
    name,
    value,
    label,
    onchange,
  }: {
    /** The row's name. */
    name: string
    /** `null` is Auto. */
    value: NoticeChannel | null
    /** What the choice is called aloud: "Where Mail reaches you". */
    label: string
    onchange: (value: NoticeChannel | null) => unknown
  } = $props()

  const ABOUT: Record<NoticeChannel | 'auto', string> = {
    auto: 'Aloud if you’re talking to Jatayu, else on your computer, else your phone.',
    voice: 'Said aloud if you’re in a voice chat.',
    push: 'A notification from Jatayu on your phone.',
    call: 'A call to your phone, never at night.',
    desktop: 'A notification on this computer.',
    panel: 'A card in the corner of the screen that you can answer.',
    brief: 'Saved for your brief, or for when you’re back.',
    email: 'An email to your own address.',
    thread: 'A message in the chat it belongs to.',
  }

  // "Wherever you are", the sentence's word for no choice, is too long for a
  // choice among six others.
  const options = [null, ...CHOOSABLE_CHANNELS].map((c) => ({
    value: c,
    label: c ? channelLabel(c) : 'Auto',
  }))
</script>

<SettingRow label={name} hint={ABOUT[value ?? 'auto']}>
  <Choice {label} {value} {options} {onchange} />
</SettingRow>

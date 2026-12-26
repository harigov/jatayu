<script lang="ts">
  // Sessions' floating pane, mounted once in `App.svelte` outside every app. What was
  // under way is brought back by the store itself, once the vault is open. In
  // Tasks a session has the column on the right instead: `SessionColumn`.

  import { untrack } from 'svelte'
  import { closesOnBack, phone } from '../../lib/phone/phone.svelte'
  import { player } from '../../lib/player/player.svelte'
  import { sessions } from '../../lib/sessions/sessions.svelte'
  import { app } from '../../lib/state.svelte'
  import SessionPanel from './SessionPanel.svelte'

  closesOnBack(
    () => phone.on && sessions.expanded,
    () => sessions.close(),
  )
  // With Tasks put away the list is in the pane, and back goes from one session
  // to it before it closes.
  closesOnBack(
    () => phone.on && sessions.expanded && sessions.place !== 'list' && !app.canShow('todo'),
    () => void sessions.showList(),
    { step: true },
  )

  // The two panes stand in the same place: opening one puts the other away.
  // The column in Tasks stands elsewhere, and stays.
  $effect(() => {
    if (player.expanded) {
      untrack(() => {
        if (!sessions.docked) sessions.close()
      })
    }
  })
  $effect(() => {
    if (sessions.expanded) player.expanded = false
  })

  // Leaving Tasks shuts the column; the pill in the top bar keeps what is under
  // way. Coming into Tasks with the pane open docks it, so only leaving counts.
  // Before the screen is drawn, or the pane would flash up on the way out.
  let section = app.section
  $effect.pre(() => {
    const now = app.section
    if (section === 'todo' && now !== 'todo' && !phone.on) untrack(() => sessions.close())
    section = now
  })
</script>

{#if sessions.expanded && !sessions.docked}
  <SessionPanel />
{/if}

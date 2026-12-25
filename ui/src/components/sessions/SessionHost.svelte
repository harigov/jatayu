<script lang="ts">
  // Sessions' pane, mounted once in `App.svelte` outside every app. What was
  // under way is brought back by the store itself, once the vault is open.

  import { untrack } from 'svelte'
  import { closesOnBack, phone } from '../../lib/phone/phone.svelte'
  import { player } from '../../lib/player/player.svelte'
  import { sessions } from '../../lib/sessions/sessions.svelte'
  import SessionPanel from './SessionPanel.svelte'

  closesOnBack(
    () => phone.on && sessions.expanded,
    () => sessions.close(),
  )

  // The two panes stand in the same place: opening one puts the other away.
  $effect(() => {
    if (player.expanded) untrack(() => sessions.close())
  })
  $effect(() => {
    if (sessions.expanded) player.expanded = false
  })
</script>

{#if sessions.expanded}
  <SessionPanel />
{/if}

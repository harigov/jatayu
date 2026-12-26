<script lang="ts">
  // Deleting chats, from wherever one is listed or open: `remove` does it at
  // once, with an Undo, and asks first only where a pinned chat is among them.
  //
  //   <DeleteChats bind:this={deleting} />
  //   deleting?.remove([thread])

  import { tick } from 'svelte'
  import { deleteQuestion } from '../../lib/assistant/agent'
  import { agent } from '../../lib/assistant/agent.svelte'
  import { details, phone } from '../../lib/phone/phone.svelte'
  import type { ConversationSummary } from '../../lib/types'
  import ConfirmDialog from '../ui/ConfirmDialog.svelte'

  let asking = $state.raw<ConversationSummary[]>([])
  const question = $derived(deleteQuestion(asking))

  export function remove(threads: ConversationSummary[]) {
    if (deleteQuestion(threads)) asking = threads
    else void go(threads)
  }

  async function go(threads: ConversationSummary[]) {
    asking = []
    const fromList = phone.on && !details.isOpen('assistant')
    await agent.deleteThreads(
      threads.map((t) => t.id),
      {
        reopen: !fromList,
        // A new chat stands in place of the one that was open, and the page
        // turns to it. What a phone wants then is the list.
        replaced: () => void tick().then(() => details.close('assistant')),
      },
    )
  }
</script>

{#if question}
  <ConfirmDialog
    title={question.title}
    detail={question.detail}
    confirmLabel={asking.length === 1 ? 'Delete chat' : 'Delete chats'}
    onconfirm={() => void go(asking)}
    oncancel={() => (asking = [])}
  />
{/if}

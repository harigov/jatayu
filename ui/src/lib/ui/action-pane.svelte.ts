// Whether an action pane is out. On a phone it floats where the app selector
// does, which steps aside for it.

import { untrack } from 'svelte'
import { agent } from '../assistant/agent.svelte'
import type { TopBarAction } from './topbar'
import { voice } from '../voice/voice.svelte'

class ActionPanes {
  count = $state(0)
  /** It is a panel as wide as the screen, with no room for the assistant's
   *  button at its side. */
  wide = $state(false)

  /** One is out; answers what puts it away. */
  out(wide = false): () => void {
    untrack(() => {
      this.count += 1
      if (wide) this.wide = true
    })
    return () => {
      this.count -= 1
      if (wide) this.wide = false
    }
  }
}

export const actionPanes = new ActionPanes()

/** The voice slot for an item with no speaking of its own: the assistant is
 *  opened on it and a conversation begun. It is told what is on screen. */
export function askByVoice(): TopBarAction | null {
  if (!agent.supported || !voice.available) return null
  return {
    id: 'voice',
    label: 'Ask about this by voice',
    icon: 'mic',
    disabled: voice.active,
    run: () => void voice.askAboutPlaying(),
  }
}

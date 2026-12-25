// Whether an action pane is out. On a phone it floats where the app selector
// does, which steps aside for it, and has the width of the screen: the
// assistant's button steps aside too, and is a row of the pane's ⋯.

import { untrack } from 'svelte'
import { agent } from '../assistant/agent.svelte'
import type { TopBarAction } from './topbar'
import { voice } from '../voice/voice.svelte'

class ActionPanes {
  count = $state(0)

  /** One is out; answers what puts it away. */
  out(): () => void {
    untrack(() => (this.count += 1))
    return () => {
      this.count -= 1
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

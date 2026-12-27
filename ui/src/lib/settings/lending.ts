// The words for letting Jatayu on another computer use this one, said the
// same wherever it is asked: connecting, the connection's row, Settings →
// Devices and the notice in the window.

import { api } from '../api'

export const LEND_LABEL = 'Let Jatayu on that computer use this one'

/** Said beside the box: what it may do and when, and what leaves this
 *  computer. */
export const LEND_HINT =
  'It can open apps, see the screen and use the mouse and keyboard when you ask from here. Each time it looks, a picture of your screen goes to that computer and its AI provider.'

/** Said of a connection nobody has answered for yet. */
export const lendAsk = (name: string) =>
  `Jatayu on ${name} can no longer use this computer until you allow it.`

/** Said where a yes would change nothing. */
export const LEND_NOT_HERE =
  'This computer was connected without that. To allow it, connect again with a link from “Connect a computer Jatayu can use…” over there.'

/** Whether the vault this window is on takes this computer for one it may
 *  use: the link it was connected with said so, and nothing here can change
 *  that. Null when it can't be told. */
export async function lendable(): Promise<boolean | null> {
  const mine = await api.myDevices().catch(() => null)
  const here = mine?.find((device) => device.current)
  return here ? here.kind === 'computer' : null
}

// The words for letting Jatayu on another computer use this one, said the
// same wherever it is asked: connecting, the connection's row, Settings →
// Devices and the notice in the window.

export const LEND_LABEL =
  'Let Jatayu on that computer use this one: open apps, see the screen, use the mouse and keyboard.'

/** Said beside the box: when it happens, and what leaves this computer. */
export const LEND_HINT =
  'It does so when you ask from here. Each time it looks, a picture of your screen goes to that computer and its AI provider.'

/** Said of a connection nobody has answered for yet. */
export const lendAsk = (name: string) =>
  `Jatayu on ${name} can no longer use this computer until you allow it.`

// Telling the calendar that a block was written to this computer from
// another app -- the Todo app books time through the task store directly --
// so the calendar's own visibility can be turned back on. Kept in its own
// tiny module so `todo.svelte.ts` does not import `calendar.svelte.ts`,
// which already imports Todo for task names and stats.

/** Window event raised when a block has been written to this computer. */
export const SHOW_THIS_COMPUTER = 'jatayu:show-this-computer'

export function announceBlockOnThisComputer(): void {
  if (typeof window !== 'undefined' && typeof window.dispatchEvent === 'function') {
    window.dispatchEvent(new Event(SHOW_THIS_COMPUTER))
  }
}

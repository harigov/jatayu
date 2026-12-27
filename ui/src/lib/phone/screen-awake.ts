// The screen kept on: a phone that dims and locks stops a voice chat's
// microphone, and hides a session's clock from somebody watching it.

/**
 * Keep the screen on until the function returned is called.
 *
 * Not every browser has a wake lock, and one that has may refuse it (battery
 * saver); whatever wanted it goes on regardless. The browser lets go of it
 * whenever the page is hidden, so it is asked for again each time the page is
 * back.
 */
export function holdScreen(): () => void {
  let lock: WakeLockSentinel | null = null
  let asking = false
  let over = false

  const ask = async () => {
    if (over || lock || asking) return
    const wake = (navigator as Partial<Navigator>).wakeLock
    if (!wake || document.visibilityState !== 'visible') return
    asking = true
    try {
      const held = await wake.request('screen')
      // Let go of while it was being asked for.
      if (over) {
        void held.release().catch(() => {})
        return
      }
      lock = held
      held.addEventListener('release', () => {
        if (lock === held) lock = null
      })
    } catch {
      // Refused.
    } finally {
      asking = false
    }
  }
  const back = () => void ask()
  document.addEventListener('visibilitychange', back)
  void ask()

  return () => {
    if (over) return
    over = true
    document.removeEventListener('visibilitychange', back)
    if (lock) void lock.release().catch(() => {})
    lock = null
  }
}

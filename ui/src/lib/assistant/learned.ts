// The words and the small decisions of "What Jatayu has learned", with no
// state: the page draws with these, and `ui/scripts/learned.test.mjs` holds
// them.

import type { Learnable, LearnedCounts, LearnedView } from '../types'

/** `MAX_LINE_CHARS` in `crates/jatayu-core/src/learning/mod.rs`. */
export const MAX_LINE_CHARS = 300

/** What each prompt learns from, and what is sent to learn it. */
const EVIDENCE: Record<Learnable, { from: string; sends: string }> = {
  meetingSteps: {
    from: 'the tasks from meetings you add, change or dismiss',
    sends: 'Sends what you did with those tasks to your AI provider.',
  },
  mailReplies: {
    from: 'the replies you send',
    sends: 'Sends your replies, and what they answered, to your AI provider.',
  },
  dayPlan: {
    from: 'what you keep, move or undo in the days it plans',
    sends: 'Sends what you did with your plans to your AI provider.',
  },
  weekPlan: {
    from: 'what you change in a week’s plan before you agree to it',
    sends: 'Sends the drafts and agreed plans to your AI provider.',
  },
  suggestions: {
    from: 'the suggestions you add, change or dismiss',
    sends: 'Sends what you did with suggestions to your AI provider.',
  },
}

/** Under the switch: what is sent while it is on, and what off means. */
export function switchHint(view: LearnedView): string {
  if (view.on) return EVIDENCE[view.prompt].sends
  return 'What was learned isn’t used. Your own lines still are.'
}

/** Said where a prompt has learned nothing. */
export function nothingLearned(prompt: Learnable): string {
  return `Nothing learned yet. Jatayu will learn from ${EVIDENCE[prompt].from}.`
}

/** Why a line is there and since when: "You changed four that way · since Dec 12". */
export function whyLine(why: string, since: string): string {
  const reason = why.trim().replace(/\.$/, '')
  return reason ? `${reason} · since ${since}` : `Since ${since}`
}

/** The last 30 days in one line, or `null` with nothing to count. */
export function countsLine(counts: LearnedCounts): string | null {
  const { kept, changed, dismissed } = counts
  if (kept + changed + dismissed === 0) return null
  return `In the last month: ${kept} kept, ${changed} changed, ${dismissed} dismissed`
}

/** Whether there is anything a pass wrote, told or not, to forget. */
export function hasLearned(view: LearnedView): boolean {
  return (
    view.lines.length > 0 || !!view.waiting || view.versions.length > 0 || view.struck.length > 0
  )
}

/** What a pass asked for by hand came to. */
export function learnNowSaid(view: LearnedView): string {
  return view.waiting
    ? 'Jatayu learned something. It’s used once you’ve been told.'
    : 'Nothing new to learn'
}

/** `views` with `view` in the place of the one for its prompt. */
export function withView(views: LearnedView[], view: LearnedView): LearnedView[] {
  return views.map((v) => (v.prompt === view.prompt ? view : v))
}

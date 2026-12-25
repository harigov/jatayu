// What the goal page's parts share: which tab is open, and how to start a
// conversation with the assistant about a goal.
//
// The tab lives here rather than in `GoalsPane` because two other places open
// a goal on a particular tab: the Experiments list in the sidebar scope, and
// the "make a plan" button on an empty plan. It is chrome, not vault contents.

import { agent } from '../../lib/assistant/agent.svelte'
import { api } from '../../lib/api'
import { app } from '../../lib/state.svelte'
import { sayNotSent } from '../../lib/goals/plan-actions'
import { purpose } from '../../lib/goals/purpose.svelte'
import { todo } from '../../lib/todo/todo.svelte'
import type { Goal, GoalId, Task } from '../../lib/types'

export type GoalTab = 'overview' | 'plan' | 'experiments'

export const goalPage = $state<{ tab: GoalTab }>({ tab: 'overview' })

/** Open a goal's page on one of its tabs, from anywhere in the todo app. */
export async function openGoalPage(id: GoalId, tab: GoalTab = 'overview'): Promise<void> {
  goalPage.tab = tab
  purpose.selected = id
  if (todo.scope.kind !== 'goals') await todo.setScope({ kind: 'goals' })
}

/** Open the assistant on a new thread and say something in it. */
export async function talkAbout(message: string): Promise<boolean> {
  if (!agent.supported) return false
  if (app.section !== 'assistant' && !agent.open) await agent.toggle()
  await agent.ensureLoaded()
  await agent.startThread()
  // One that could not be begun leaves the last chat on screen, and a pinned
  // one is not for this.
  const sent = agent.onRegular && (await agent.send(message, null))
  if (!sent) sayNotSent()
  return sent
}

// Both say "goal" on purpose: the word is what brings the assistant's goal
// tools into the conversation from its first step.
export function planMessage(goal: Goal): string {
  return `Let’s make a plan for my goal “${goal.title}”. Ask me what you need to know first.`
}

export function reviseMessage(goal: Goal): string {
  return `Let’s talk about the plan for my goal “${goal.title}”: how it is going, and whether it still fits.`
}

export function talkMessage(goal: Goal): string {
  return `Let’s talk about my goal “${goal.title}”: how it is going, and what to do next.`
}

export function experimentMessage(goal: Goal): string {
  return `I want to find out whether a change helps with my goal “${goal.title}”. Help me set up an experiment.`
}

/** The sessions of one goal that are due on or after a day, soonest first. */
export async function sessionsFrom(goal: GoalId, from: string): Promise<Task[]> {
  return api.tasks({ sessions: true, sessionGoal: goal, dueFrom: from, limit: 200 })
}

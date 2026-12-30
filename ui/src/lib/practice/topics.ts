// The topics as Practice's sidebar and its first page both list them.

import { SEP, tidyMenu, type MenuItem } from '../ui/menu'
import { practice } from './practice.svelte'
import type { PracticeTopicSummary } from '../types'

/** The topics as they are listed: the paused ones last. The first page
 *  lists them the same way. */
export function listedTopics(): PracticeTopicSummary[] {
  const topics = practice.home?.topics ?? []
  return [...topics].sort((a, b) => Number(a.topic.paused) - Number(b.topic.paused))
}

/** What a right-click on a topic offers, here and on the first page. */
export function topicMenu({ topic }: PracticeTopicSummary): MenuItem[] {
  return tidyMenu([
    { label: 'Open', icon: 'folder', run: () => practice.openTopic(topic.id) },
    { label: 'Edit…', icon: 'pencil', run: () => (practice.sheet = { kind: 'topic', topic }) },
    {
      label: topic.paused ? 'Resume' : 'Pause',
      icon: topic.paused ? 'play' : 'pause',
      run: () => void practice.saveTopic({ ...topic, paused: !topic.paused }),
    },
    SEP,
    { label: 'Delete…', icon: 'trash', danger: true, run: () => practice.deleteTopic(topic) },
  ])
}

// Words for feedback: the line about a meeting's talk time and the name of
// what a note is about. Pure, so they can be checked without a window.

import { paceLabel } from '../meetings/speaking-format'
import type { GrowthAbout, TalkStats, Voice } from '../types'

function count(n: number, one: string, many = `${one}s`): string {
  return `${n} ${n === 1 ? one : many}`
}

/** A stretch of minutes in a few words: "under a minute", "4 min". */
function stretch(minutes: number): string {
  if (minutes < 1) return 'under a minute'
  return `${Math.round(minutes)} min`
}

/**
 * "You spoke 64% of the words · asked 3 questions (others 9) · longest
 * stretch 4 min". A call with no words of yours says so rather than a 0%.
 */
export function talkLine(stats: TalkStats): string {
  const parts: string[] = []
  if (stats.yourWords + stats.theirWords === 0) {
    parts.push('No words were spoken')
  } else if (stats.yourWords === 0) {
    parts.push('You did not speak')
  } else {
    parts.push(`You spoke ${Math.round(stats.yourShare * 100)}% of the words`)
  }
  parts.push(`asked ${count(stats.yourQuestions, 'question')} (others ${stats.theirQuestions})`)
  if (stats.longestMinutes > 0) parts.push(`longest stretch ${stretch(stats.longestMinutes)}`)
  return parts.join(' · ')
}

/** A level's number with a true minus sign: "−27". */
function level(db: number): string {
  const n = Math.round(db)
  return n < 0 ? `−${-n}` : `${n}`
}

/** "−27 dB". */
export function dbLabel(db: number): string {
  return `${level(db)} dB`
}

/** Fewest measured lines before quiet and loud ones are told apart: `SPREAD_LINES` in core. */
const SPREAD_LINES = 5

/** Somebody's share of the words. Whoever spoke at all is never shown as 0%. */
export function shareLabel(voice: Voice): string {
  const percent = Math.round(voice.share * 100)
  return percent === 0 ? '<1%' : `${percent}%`
}

/**
 * "38% of the words · 142 words a minute · typically −27 dB, from −31 to −22 ·
 * steady". A level is
 * only ever set against the same person's own usual, never against another's:
 * their microphones and gain differ. Whatever is not known is not said.
 */
export function voiceDetail(voice: Voice): string {
  const parts = [`${shareLabel(voice)} of the words`]
  if (paceLabel(voice.pace)) parts.push(`${Math.round(voice.pace!)} words a minute`)
  const heard = voice.level
  if (heard) {
    // One line is always "steady": with few, how they varied is not said.
    const varied = heard.lines >= SPREAD_LINES
    const range = varied ? `, from ${level(heard.lowDb)} to ${level(heard.highDb)}` : ''
    parts.push(`typically ${dbLabel(heard.medianDb)}${range}`)
    if (heard.usualDb != null) {
      const more = Math.round(heard.medianDb - heard.usualDb)
      parts.push(
        Math.abs(more) <= 2
          ? 'as loud as usual'
          : `${Math.abs(more)} dB ${more > 0 ? 'louder' : 'quieter'} than your usual`,
      )
    }
    const spread = heard.highDb - heard.lowDb
    if (varied && spread < 6) parts.push('steady')
    else if (varied && spread > 12) parts.push('up and down')
  }
  return parts.join(' · ')
}

/** What a note is about, in a few words. */
export function aboutLabel(about: GrowthAbout): string {
  switch (about.type) {
    case 'person':
      return about.name?.trim() || about.email
    case 'meeting':
      return `the meeting “${about.title}”`
    case 'story':
      return `“${about.title}”`
  }
}

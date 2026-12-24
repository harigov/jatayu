// What Home suggests once the first run is over: a few things worth a minute
// in the first week, each only while it would do something. Pure, and checked
// by `scripts/first-run.test.mjs`.
//
// Kept in the same record as the first run's own screens, under ids no older
// version knows.

/** In `done` when Outlook was left for later. */
export const WANT_OUTLOOK = 'want:outlook'

export type MoreId =
  | 'more:brief'
  | 'more:interview'
  | 'more:outlook'
  | 'more:google-calendar'
  | 'more:backup'
  | 'more:phone'
  | 'more:feed'
  | 'more:look'

export const MORE: Record<MoreId, { label: string; about: string; minutes: number }> = {
  'more:brief': {
    label: 'Write today’s brief now',
    about: 'Your mail has arrived, so there’s something to say.',
    minutes: 2,
  },
  'more:interview': {
    label: 'Tell Jatayu more about you',
    about: 'How you like to be spoken to, who matters, and what you follow.',
    minutes: 5,
  },
  'more:outlook': {
    label: 'Connect your Outlook mail',
    about: 'A one-time setup with Microsoft, one step at a time.',
    minutes: 10,
  },
  'more:google-calendar': {
    label: 'Add your Google calendar',
    about: 'Gmail and Google Calendar connect separately.',
    minutes: 2,
  },
  'more:backup': {
    label: 'Back up Jatayu',
    about: 'An encrypted copy somewhere else, in case something happens to this one.',
    minutes: 3,
  },
  'more:phone': {
    label: 'Use Jatayu on your phone',
    about: 'The same Jatayu, wherever this computer can be reached.',
    minutes: 5,
  },
  'more:feed': {
    label: 'Follow a few things to read',
    about: 'Newsletters, blogs, podcasts and channels in one place.',
    minutes: 2,
  },
  'more:look': {
    label: 'Choose a look',
    about: 'Twelve themes, light and dark.',
    minutes: 1,
  },
}

export interface Now {
  /** Set up by the first run as it is now. Somebody who set up before it is
   *  shown nothing new: they have been at home here for a while. */
  firstRun: boolean
  done: string[]
  /** There is a provider, and the assistant is on. */
  ai: boolean
  phone: boolean
  /** This computer can be reached by another device. */
  canShare: boolean
  /** The vault is kept here, so backing it up is done here. */
  local: boolean
  feed: boolean
  calendar: boolean
  briefWritten: boolean
  /** A mailbox has been read at least once. */
  mail: boolean
  googleByPassword: boolean
  /** A Google calendar is here already, by its private address. */
  googleCalendar: boolean
  outlook: boolean
}

export function moreFor(now: Now): MoreId[] {
  if (!now.firstRun) return []
  const wanted: Record<MoreId, boolean> = {
    'more:brief': now.ai && now.mail && !now.briefWritten,
    'more:interview': now.ai,
    'more:outlook': now.done.includes(WANT_OUTLOOK) && !now.outlook,
    'more:google-calendar': now.calendar && now.googleByPassword && !now.googleCalendar,
    'more:backup': now.local,
    'more:phone': !now.phone && now.canShare,
    'more:feed': now.feed,
    'more:look': true,
  }
  return (Object.keys(wanted) as MoreId[]).filter((id) => wanted[id] && !now.done.includes(id))
}

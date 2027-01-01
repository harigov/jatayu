/**
 * Where everything in Settings is: the rail's groups and pages, each page's
 * tabs, the old names links may still use, and what the search box finds.
 *
 * Data only, with no state in it, so the rail (`SettingsView`), the pages
 * (their own tabs), the links into Settings (`panels.openSettings`) and the
 * search all read the one list. Whether a page is offered on this vault is
 * `settings-shown.ts`'s. How a page is drawn, and where a new setting goes,
 * is `docs/plans/settings.md`.
 */
import type { SymbolName } from '../symbols'

export const SETTINGS_TABS = [
  'activity',
  'general',
  'appearance',
  'notices',
  'keys',
  'profile',
  'accounts',
  'models',
  'web',
  'ai',
  'assistant',
  'memory',
  'skills',
  'routines',
  'briefs',
  'connections',
  'sorting',
  'writing',
  'feed',
  'money',
  'screentime',
  'files',
  'health',
  'meetings',
  'keepintouch',
  'templates',
  'vault',
  'devices',
  'backup',
  'data',
  'trash',
  'server',
] as const
export type SettingsTab = (typeof SETTINGS_TABS)[number]

export type SettingsGroup = 'app' | 'you' | 'ai' | 'apps' | 'data'

/** The rail's groups, in order. The first has no heading: it is the app itself. */
export const SETTINGS_GROUPS: { id: SettingsGroup; label: string | null }[] = [
  { id: 'app', label: null },
  { id: 'you', label: 'You' },
  { id: 'ai', label: 'AI' },
  { id: 'apps', label: 'Apps' },
  { id: 'data', label: 'Security & data' },
]

export interface SettingsPart {
  id: string
  label: string
}

export interface SettingsPageInfo {
  id: SettingsTab
  label: string
  icon: SymbolName
  group: SettingsGroup
  /** Drawn set in under the page before it. */
  sub?: true
  /** A page of its own, not in the rail: opened and found by name here, drawn
   *  by `App.svelte` in Settings' place. Activity. */
  elsewhere?: true
  /** The one line under the page's title on a desktop. */
  about: string
  /** The page's tabs, in order. A page draws the ones it can offer. */
  parts?: SettingsPart[]
}

const part = (id: string, label: string): SettingsPart => ({ id, label })

export const SETTINGS_PAGES: SettingsPageInfo[] = [
  {
    id: 'activity',
    label: 'Activity',
    icon: 'bell',
    group: 'app',
    elsewhere: true,
    about: 'What needs you, and what happened.',
    parts: [
      part('recent', 'Recent'),
      part('notifications', 'Notifications'),
      part('changes', 'Changes'),
      part('work', 'Background work'),
      part('security', 'Security'),
    ],
  },
  {
    id: 'general',
    label: 'General',
    icon: 'settings',
    group: 'app',
    about: 'Your apps, updates and setup.',
  },
  {
    id: 'appearance',
    label: 'Appearance',
    icon: 'sun',
    group: 'app',
    about: 'Colors, themes and young Jatayu, the little eagle.',
  },
  {
    id: 'notices',
    label: 'Notifications',
    icon: 'bell',
    group: 'app',
    about: 'What reaches you, where, and when it stays quiet.',
    parts: [
      part('reminders', 'Reminders'),
      part('sources', 'Sources'),
      part('quiet', 'Quiet times'),
      part('devices', 'Devices'),
    ],
  },
  {
    id: 'keys',
    label: 'Keyboard & voice',
    icon: 'mic',
    group: 'app',
    about: 'Keyboard shortcuts, typing by voice and talking to Jatayu.',
    parts: [
      part('shortcuts', 'Shortcuts'),
      part('typing', 'Voice typing'),
      part('talk', 'Talk'),
      part('microphone', 'Microphone'),
    ],
  },
  {
    id: 'profile',
    label: 'About you',
    icon: 'star',
    group: 'you',
    about: 'Who you are and what matters now, so Jatayu can help you better.',
    parts: [
      part('you', 'Basics'),
      part('now', 'What matters now'),
      part('areas', 'Areas'),
      part('feedback', 'Feedback'),
    ],
  },
  {
    id: 'accounts',
    label: 'Accounts',
    icon: 'mail',
    group: 'you',
    about: 'The email accounts and calendars connected to Jatayu.',
  },
  {
    id: 'models',
    label: 'Models',
    icon: 'layers',
    group: 'ai',
    about: 'Which AI does each kind of work, and its API key.',
    parts: [
      part('language', 'Language'),
      part('decision', 'Sorting'),
      part('speech', 'Speech'),
      part('voice', 'Voice'),
      part('image', 'Image'),
    ],
  },
  {
    id: 'web',
    label: 'Web search',
    icon: 'globe',
    group: 'ai',
    about: 'How Jatayu searches, and what it may do on the web.',
    parts: [
      part('engine', 'Search engine'),
      part('access', 'Access'),
      part('sites', 'Site shortcuts'),
    ],
  },
  {
    id: 'ai',
    label: 'AI features',
    icon: 'sparkle',
    group: 'ai',
    about: 'What Jatayu does for you in each app, and what each one sends.',
    parts: [part('mail', 'Mail'), part('apps', 'In the apps')],
  },
  {
    id: 'assistant',
    label: 'Assistant',
    icon: 'compass',
    group: 'ai',
    about: 'How Jatayu talks to you, what it may do, and when it acts on its own.',
    parts: [
      part('who', 'Personality'),
      part('behaviour', 'Permissions'),
      part('proactive', 'Initiative'),
      part('computer', 'Computer'),
    ],
  },
  {
    id: 'memory',
    label: 'Memory',
    icon: 'notebook',
    group: 'ai',
    sub: true,
    about: 'What Jatayu remembers about you. Edit or forget any of it.',
    parts: [part('remembered', 'Memories'), part('learned', 'What Jatayu has learned')],
  },
  {
    id: 'skills',
    label: 'Skills',
    icon: 'book',
    group: 'ai',
    sub: true,
    about: 'Instructions Jatayu follows for one kind of task.',
  },
  {
    id: 'routines',
    label: 'Routines',
    icon: 'clock',
    group: 'ai',
    sub: true,
    about: 'Things Jatayu does for you on a schedule.',
  },
  {
    id: 'briefs',
    label: 'Briefs',
    icon: 'newspaper',
    group: 'ai',
    sub: true,
    about: 'When each brief comes, what it covers and where it goes.',
  },
  {
    id: 'connections',
    label: 'Connections',
    icon: 'link',
    group: 'ai',
    about: 'Other services Jatayu can use, and other apps that can use it.',
    parts: [
      part('services', 'Services'),
      part('agents', 'Other AI tools'),
      part('browser', 'Browser'),
    ],
  },
  {
    id: 'sorting',
    label: 'Mail',
    icon: 'tag',
    group: 'apps',
    about: 'How mail is sorted, held and tidied.',
    parts: [
      part('categories', 'Categories'),
      part('followups', 'Follow-ups & automatic'),
      part('screener', 'Screener'),
      part('older', 'Older mail'),
      part('pictures', 'Pictures'),
    ],
  },
  {
    id: 'writing',
    label: 'Mail writing',
    icon: 'pencil',
    group: 'apps',
    sub: true,
    about: 'Teach writing help how you write.',
    parts: [part('how', 'How you write'), part('checks', 'Checks before sending')],
  },
  {
    id: 'feed',
    label: 'Feed',
    icon: 'rss',
    group: 'apps',
    about: 'What the Feed downloads, recommends, plays and clears away.',
    parts: [
      part('podcasts', 'Podcasts'),
      part('recommended', 'Recommended'),
      part('player', 'Player'),
      part('cleanup', 'Clean-up'),
    ],
  },
  {
    id: 'money',
    label: 'Money',
    icon: 'wallet',
    group: 'apps',
    about: 'Connect your banks and get stock prices, with your own API keys.',
  },
  {
    id: 'screentime',
    label: 'Screen time',
    icon: 'hourglass',
    group: 'apps',
    about: 'What is recorded, your limits, and how long it is kept.',
    parts: [part('tracking', 'Tracking'), part('limits', 'Limits'), part('history', 'History')],
  },
  {
    id: 'files',
    label: 'Files',
    icon: 'folder',
    group: 'apps',
    about: 'Where your files live, what is encrypted and what is read.',
    parts: [part('folder', 'Folder'), part('reading', 'Reading'), part('storage', 'Storage')],
  },
  {
    id: 'health',
    label: 'Health',
    icon: 'heart-pulse',
    group: 'apps',
    about: 'Where health data comes from and how it is shown.',
    parts: [
      part('sources', 'Sources'),
      part('you', 'You'),
      part('goals', 'Goals'),
      part('notices', 'Reminders'),
      part('display', 'Units & food'),
    ],
  },
  {
    id: 'meetings',
    label: 'Meetings',
    icon: 'mic',
    group: 'apps',
    about: 'How meetings are noticed, recorded and written up.',
    parts: [part('general', 'General'), part('calls', 'Calls'), part('voices', 'Voices')],
  },
  {
    id: 'keepintouch',
    label: 'Keeping in touch',
    icon: 'people',
    group: 'apps',
    about: 'Catch-ups with the people in your Contacts.',
  },
  {
    id: 'templates',
    label: 'Templates',
    icon: 'note',
    group: 'apps',
    about: 'Starting points for journal entries, notes and meeting notes.',
  },
  {
    id: 'vault',
    label: 'Security',
    icon: 'lock',
    group: 'data',
    about: 'Your password, when Jatayu locks and how you get back in.',
  },
  {
    id: 'devices',
    label: 'Devices',
    icon: 'smartphone',
    group: 'data',
    about: 'Use Jatayu from your phone, a browser or another computer.',
  },
  {
    id: 'backup',
    label: 'Backup',
    icon: 'archive',
    group: 'data',
    about: 'Encrypted copies of your whole vault, kept somewhere safe.',
    parts: [part('where', 'Where'), part('when', 'When'), part('copies', 'Copies')],
  },
  {
    id: 'data',
    label: 'Import & export',
    icon: 'upload',
    group: 'data',
    about: 'Take a copy of your things out, or bring things in.',
  },
  {
    id: 'trash',
    label: 'Recently deleted',
    icon: 'trash',
    group: 'data',
    about: 'Things you deleted that you can still restore.',
  },
  {
    id: 'server',
    label: 'Server',
    icon: 'people',
    group: 'data',
    about: 'People, invitations, shared AI models, backups and usage.',
  },
]

/** The page called `id`. */
export function settingsPageInfo(id: SettingsTab): SettingsPageInfo {
  // Every tab has a row: `settings-map.test.mjs` holds it to that.
  return SETTINGS_PAGES.find((p) => p.id === id)!
}

/** A page's tabs, for its `SubTabs`. Empty for a page with none. */
export function settingsParts(id: SettingsTab): SettingsPart[] {
  return settingsPageInfo(id).parts ?? []
}

// ── Old names ────────────────────────────────────────────────────────────

/**
 * Pages that were folded into another. Links keep using these: the shell's,
 * a notification's, and the Assistant app's own panes, which are still
 * called `runs` and `proposals` there.
 */
export const OLD_SETTINGS_TABS = ['runs', 'proposals'] as const
export type OldSettingsTab = (typeof OLD_SETTINGS_TABS)[number]

/** What a link into Settings may name. */
export type SettingsTarget = SettingsTab | OldSettingsTab

export function isSettingsTarget(raw: string | null | undefined): raw is SettingsTarget {
  return (
    (SETTINGS_TABS as readonly string[]).includes(raw ?? '') ||
    (OLD_SETTINGS_TABS as readonly string[]).includes(raw ?? '')
  )
}

/** What Activity's tabs were called when it was a page of Settings. */
const OLD_ACTIVITY_PARTS: Partial<Record<string, string>> = {
  needs: 'recent',
  did: 'work',
  mail: 'changes',
}

const activityPart = (part: string | null) =>
  part === null ? null : (OLD_ACTIVITY_PARTS[part] ?? part)

/** Where a page and a part of it are now, whatever they were called. */
export function settingsPlace(
  tab: SettingsTarget,
  part: string | null = null,
): { tab: SettingsTab; part: string | null } {
  if (tab === 'runs') return { tab: 'activity', part: activityPart(part) ?? 'work' }
  if (tab === 'proposals') return { tab: 'activity', part: activityPart(part) ?? 'recent' }
  if (tab === 'activity') return { tab, part: activityPart(part) }
  // What the assistant said is Activity's; how it says it is Notifications'.
  if (tab === 'notices') {
    if (part === 'needs' || part === 'recent' || part?.startsWith('notice:'))
      return { tab: 'activity', part: activityPart(part) }
    if (part === 'standing' || part === 'reach') return { tab, part: 'sources' }
  }
  if (tab === 'vault') {
    if (part === 'sharing') return { tab: 'devices', part: null }
    if (part === 'about') return { tab: 'general', part: null }
    return { tab, part: null }
  }
  return { tab, part }
}

// ── Search ───────────────────────────────────────────────────────────────

/** One thing the search box can find. */
export interface SettingsEntry {
  label: string
  tab: SettingsTab
  part?: string
  /** The section's title on the page, to scroll to. */
  at?: string
  /** Other words somebody would type for it. */
  words?: string
  /** Only there on a computer's window, or only on a phone. */
  only?: 'desktop' | 'phone' | 'iphone'
}

const e = (
  tab: SettingsTab,
  part: string | null,
  at: string | null,
  label: string,
  words = '',
  only?: SettingsEntry['only'],
): SettingsEntry => ({
  tab,
  label,
  ...(part ? { part } : {}),
  ...(at ? { at } : {}),
  ...(words ? { words } : {}),
  ...(only ? { only } : {}),
})

export const SETTINGS_ENTRIES: SettingsEntry[] = [
  e('general', null, 'Apps', 'Turn apps on or off', 'hide disable enable switch sidebar'),
  e(
    'general',
    null,
    'This computer',
    'Show Jatayu in the tray',
    'menu bar icon close background quit',
    'desktop',
  ),
  e(
    'general',
    null,
    'This computer',
    'Show the next meeting in the tray',
    'menu bar calendar',
    'desktop',
  ),
  e(
    'general',
    null,
    'This computer',
    'Start Jatayu when you sign in',
    'login startup boot autostart launch restart',
    'desktop',
  ),
  e(
    'general',
    null,
    'This computer',
    'Apps with their own icon',
    'dock taskbar icon shortcut launcher start menu pin applications',
    'desktop',
  ),
  e('general', null, 'Time zone', 'Time zone', 'clock travel location'),
  e('general', null, 'Time zone', 'Clock in notifications', '12 24 hour am pm time format'),
  e('general', null, 'Setup', 'Set up again', 'run setup wizard onboarding start over'),
  e(
    'general',
    null,
    'About',
    'Look for new versions',
    'check for updates upgrade release new version',
  ),
  e('general', null, 'About', 'About this vault', 'storage path size encryption name'),
  e('appearance', null, 'Theme', 'Theme', 'dark mode light mode colour color glass look'),
  e('appearance', null, 'Young Jatayu', 'Young Jatayu', 'bird companion mascot plumage avatar'),
  e('notices', 'reminders', 'Tasks', 'Task reminders', 'todo due alert deadline time-sensitive'),
  e('notices', 'reminders', 'Calendar', 'Calendar reminders', 'event alert minutes before'),
  e('notices', 'sources', 'By source', 'What each app may notify', 'mute urgency channel'),
  e('notices', 'sources', 'Mail', 'New mail notifications', 'newsletter email alert categories'),
  e('notices', 'sources', 'Keep me posted', 'Keep me posted', 'standing requests until'),
  e('notices', 'sources', 'When your phone can’t be reached', 'Email me instead', 'fallback'),
  e('notices', 'quiet', 'Away', 'I’m away', 'holiday vacation out of office do not disturb'),
  e('notices', 'quiet', 'Quiet hours', 'Quiet hours', 'night sleep silence do not disturb dnd'),
  e('notices', 'quiet', 'Interruptions', 'Interruptions an hour', 'limit too many'),
  e(
    'notices',
    'devices',
    'Your phones',
    'Notifications on your phone',
    'push preview lock screen test',
  ),
  e(
    'notices',
    'devices',
    'Mini window',
    'Mini window',
    'panel corner cards system notification popup',
    'desktop',
  ),
  e('notices', 'devices', 'Icon badge', 'Number on the icon', 'badge count dock unread'),
  e('notices', 'devices', 'Your phones', 'Apple push key', 'apns p8 team id key id iphone'),
  e('keys', 'shortcuts', 'Shortcuts', 'Keyboard shortcuts', 'keys hotkey'),
  e(
    'keys',
    'shortcuts',
    'Shortcuts',
    'Open Jatayu from anywhere',
    'global hotkey palette',
    'desktop',
  ),
  e(
    'keys',
    'shortcuts',
    'Writing help',
    'Rewrite selected text anywhere',
    'writing help grammar polish shortcut',
    'desktop',
  ),
  e(
    'keys',
    'typing',
    'Voice typing',
    'Voice typing',
    'dictation dictate speech to text',
    'desktop',
  ),
  e(
    'keys',
    'typing',
    'Voice typing',
    'Type while you speak',
    'live dictation as i speak realtime words appear gnome extension',
    'desktop',
  ),
  e(
    'keys',
    'typing',
    'Voice typing',
    'Hold to talk',
    'push to talk ptt hold key fn globe function f-key',
    'desktop',
  ),
  e(
    'keys',
    'talk',
    'Talk to Jatayu',
    'Talk to Jatayu from anywhere',
    'voice assistant mode hands free hold push to talk fn key',
    'desktop',
  ),
  e('keys', 'talk', 'Call by name', 'Call by name', 'wake word hey jatayu listen', 'desktop'),
  e('keys', 'microphone', 'Your voice', 'Only listen to my voice', 'voiceprint speaker', 'desktop'),
  e(
    'keys',
    'microphone',
    'Background noise',
    'Stronger noise filter',
    'microphone noise isolation',
    'desktop',
  ),
  e('keys', null, 'Jatayu keyboard', 'Jatayu keyboard', 'phone keyboard dictate', 'phone'),
  e('profile', 'you', null, 'Name, birthday, city', 'profile me gender born bio'),
  e('profile', 'now', 'What matters now', 'What matters now', 'priorities focus month week today'),
  e('profile', 'now', 'Days off', 'Days off', 'pause holiday break'),
  e('profile', 'areas', 'Your areas', 'Areas of your life', 'roles goals'),
  e('profile', 'feedback', 'Feedback', 'Feedback and coaching', 'growth how often sources'),
  e(
    'accounts',
    null,
    'Accounts',
    'Mail and calendar accounts',
    'gmail google outlook microsoft icloud imap caldav sign in email signature',
  ),
  e(
    'accounts',
    null,
    'On this phone',
    'Contacts and calendars on this phone',
    'contacts address book calendars import sync iphone android',
    'phone',
  ),
  e(
    'models',
    'language',
    null,
    'AI models',
    'language openai anthropic claude google gemini ollama lm studio openrouter api key llm local gpt',
  ),
  e('models', 'decision', null, 'Sorting model', 'classifier decision local'),
  e(
    'models',
    'speech',
    'Speech and voice together',
    'Speech and voice together',
    'size small medium large local offline',
  ),
  e(
    'models',
    'speech',
    null,
    'Speech to text',
    'transcription whisper parakeet cohere tinyasr qwen telugu recognise language',
  ),
  e(
    'models',
    'speech',
    'Words to spell right',
    'Words to spell right',
    'vocabulary names dictionary',
  ),
  e(
    'models',
    'voice',
    null,
    'The voice Jatayu speaks in',
    'text to speech tts kokoro chatterbox zonos phonon laugh telugu hindi speaker speed',
  ),
  e('models', 'voice', 'Pronunciations', 'Pronunciations', 'say name sounds'),
  e(
    'models',
    'speech',
    'Where models run',
    'Where models run',
    'model server docker other programs openai api local share address key gpu',
  ),
  e('models', 'image', null, 'Image model', 'pictures draw generate flux'),
  e(
    'web',
    'engine',
    'Search engine',
    'Search engine',
    'web search brave exa duckduckgo google api key internet',
  ),
  e('web', 'access', 'The web', 'Let Jatayu use the web', 'internet browse online pages'),
  e('web', 'access', 'Safe websites', 'Safe websites', 'allow trust domain ask first'),
  e(
    'web',
    'access',
    'Sites read in your browser',
    'Sites read in your browser',
    'blocked refused paywall captcha extension chrome signed in',
  ),
  e('web', 'sites', 'Site shortcuts', 'Site shortcuts', 'search amazon youtube', 'desktop'),
  e(
    'ai',
    'mail',
    null,
    'AI in mail',
    'categorize categorise draft ahead summarize summarise writing help',
  ),
  e('ai', 'apps', 'Filing', 'File new tasks and projects', 'project area automatic'),
  e('ai', 'apps', 'Sessions', 'Show how each step is done', 'exercise workout video youtube'),
  e('ai', 'apps', 'As you work', 'As you work', 'quick asks suggestions fast small model'),
  e('assistant', 'who', null, 'Use Assistant', 'turn off ai disable'),
  e('assistant', 'who', 'Personality', 'Personality', 'soul prompt instructions tone custom'),
  e('assistant', 'behaviour', 'Permissions', 'Ask before deleting anything', 'confirm safety'),
  e('assistant', 'behaviour', 'Limits', 'Most steps per request', 'tool calls max'),
  e(
    'assistant',
    'proactive',
    'Nightly review',
    'Nightly review',
    'dreaming overnight suggestions proposals journal learn',
  ),
  e(
    'assistant',
    'proactive',
    'Reaching you',
    'Message me first',
    'proactive push contact reach out call budget',
  ),
  e(
    'assistant',
    'computer',
    'This computer',
    'Let Jatayu act on this computer',
    'screen mouse keyboard control',
    'desktop',
  ),
  e(
    'assistant',
    'computer',
    'Places',
    'Places',
    'go to find switch window app voice shortcuts names forget',
    'desktop',
  ),
  e('memory', null, null, 'What Jatayu remembers', 'facts forget topics'),
  e(
    'memory',
    'learned',
    null,
    'What Jatayu has learned',
    'learning lessons learn from my replies style meetings plans suggestions',
  ),
  e('skills', null, null, 'Skills', 'instructions prompts'),
  e('routines', null, null, 'Routines', 'schedule automation cron recurring'),
  e('briefs', null, null, 'Morning, evening and weekly briefs', 'daily podcast summary'),
  e('briefs', null, 'House rules', 'Days off', 'weekend work holiday'),
  e('briefs', null, 'House rules', 'Festivals you keep', 'holiday celebrate diwali christmas eid'),
  e('briefs', null, 'House rules', 'Who comes first', 'family people priority'),
  e('briefs', null, 'House rules', 'Evenings to keep free', 'quiet night protect'),
  e('briefs', null, 'House rules', 'Check connected services', 'slack drive connections search'),
  e(
    'connections',
    'services',
    null,
    'Services Jatayu can use',
    'mcp server slack linear github drive tools integration',
  ),
  e(
    'connections',
    'agents',
    'Other AI tools',
    'Let other AI tools in',
    'agents apps mcp server claude code token port endpoint',
    'desktop',
  ),
  e(
    'connections',
    'browser',
    'Browser extension',
    'Browser extension',
    'chrome firefox edge brave clip save page',
    'desktop',
  ),
  e(
    'connections',
    'browser',
    'Browser extension',
    'Get or update the browser extension',
    'update extension folder load unpacked developer mode',
    'desktop',
  ),
  e('activity', null, null, 'Activity', 'record log feed bell what happened'),
  e(
    'activity',
    'recent',
    null,
    'Needs you',
    'waiting for you suggestions proposals questions approve accept dismiss decline',
  ),
  e(
    'activity',
    'notifications',
    null,
    'Notification history',
    'notifications recent notices history told',
  ),
  e('activity', 'changes', null, 'Changes it made', 'undo put back mail archive send'),
  e('activity', 'work', null, 'Background work', 'what jatayu did runs history log routines'),
  e('activity', 'security', null, 'When Jatayu was used', 'security devices unlock password'),
  e(
    'sorting',
    'categories',
    'Categories',
    'Mail categories',
    'sort tabs inbox newsletters promotions rules',
  ),
  e('sorting', 'followups', null, 'Follow-ups and nudges', 'reply remind unanswered invite'),
  e('sorting', 'screener', 'Screener', 'Screener', 'new senders block hold domain'),
  e('sorting', 'screener', 'Blocked senders', 'Blocked senders', 'unblock spam block list domain'),
  e('sorting', 'older', null, 'Sort older mail', 'again backlog'),
  e(
    'sorting',
    'pictures',
    'Pictures in mail',
    'Pictures in mail',
    'remote images tracking privacy',
  ),
  e('writing', 'how', null, 'How you write', 'tone style voice instructions'),
  e('writing', 'how', 'Your calendar', 'Calendar in mail', 'meeting times free busy reply'),
  e('writing', 'how', 'Your notes and tasks', 'Notes and tasks in mail', 'reply context private'),
  e('writing', 'checks', null, 'Checks before sending', 'attachment recipient'),
  e('feed', 'podcasts', null, 'Podcast downloads', 'episode transcribe ads'),
  e(
    'feed',
    'podcasts',
    'Downloads',
    'Download new episodes over mobile data',
    'wifi cellular data usage',
    'phone',
  ),
  e('feed', 'recommended', null, 'Recommended stories', 'rank criteria for me'),
  e('feed', 'player', null, 'Up Next and the player', 'skip back forward autoplay queue'),
  e('feed', 'player', null, 'Keep what I read or hear', 'history reading listening'),
  e('feed', 'cleanup', null, 'Feed clean-up', 'delete old stories newsletters keep'),
  e('money', null, 'Currency', 'Main currency', 'budgets totals'),
  e('money', null, 'Banks', 'Banks', 'bank links plaid keys accounts'),
  e('money', null, 'Stock prices', 'Stock prices', 'twelve data key shares'),
  e('screentime', 'tracking', null, 'Record screen time', 'usage app website gnome'),
  e('screentime', 'limits', null, 'App and website limits', 'block focus guard'),
  e('screentime', 'history', null, 'Delete screen time', 'titles keep retention'),
  e('files', 'folder', 'Folder', 'Files folder', 'location move rescan sync copy'),
  e('files', 'folder', 'Encryption', 'Keep files encrypted', 'privacy encrypted sealed'),
  e(
    'files',
    'reading',
    null,
    'Let Jatayu search inside documents',
    'read index pdf transcribe describe pictures',
  ),
  e(
    'files',
    'folder',
    'On this computer',
    'Keep a copy of my files on this computer',
    'mirror sync local',
    'desktop',
  ),
  e('files', 'storage', null, 'Storage used', 'trash space size'),
  e('health', 'sources', null, 'Health sources', 'apple health connect libre import'),
  e(
    'health',
    'sources',
    null,
    'Save workouts to Apple Health',
    'apple health workout record watch fitness activity ring',
    'iphone',
  ),
  e('health', 'you', null, 'Sex, height and 3D figure', 'skin tone build body look'),
  e('health', 'goals', null, 'Health goals', 'steps protein calories sleep sets'),
  e('health', 'goals', 'Training targets', 'Warm-up sets', 'warmup barbell lifting light sets'),
  e('health', 'notices', null, 'Health reminders', 'dose glucose check-in'),
  e(
    'health',
    'display',
    null,
    'Units',
    'us metric kg lb pounds miles km feet inches height mmol glucose fahrenheit celsius calories kilojoules energy food',
  ),
  e(
    'health',
    'display',
    'Units',
    'Weights you lift',
    'kg lb pounds kilograms plates barbell lifting gym',
  ),
  e(
    'meetings',
    'general',
    'Meeting notes',
    'Take meeting notes',
    'record transcribe template brief',
  ),
  e(
    'meetings',
    'general',
    'Speaking score',
    'Score how well you put things',
    'speaking clarity concision wording score model rate check',
  ),
  e('meetings', 'calls', null, 'When calls start', 'zoom meet teams record automatically'),
  e('meetings', 'voices', null, 'Match voices to names', 'speaker voiceprint'),
  e('keepintouch', null, null, 'Keeping in touch', 'contacts friends birthdays circles'),
  e(
    'keepintouch',
    null,
    'Catch-ups',
    'Choose who to keep in touch with',
    'circle close people pick bulk',
  ),
  e('templates', null, null, 'Templates', 'journal notes starting point'),
  e('vault', null, 'Locking', 'Lock after', 'auto lock idle timeout forget key'),
  e(
    'vault',
    null,
    'Opening',
    'Open without a password when the app starts',
    'keychain unlock automatically',
    'desktop',
  ),
  e('vault', null, 'Password', 'Change password', 'passphrase'),
  e('vault', null, 'Activity', 'Keep activity', 'how long record history clear delete log'),
  e('vault', null, 'Recovery code', 'Recovery code', 'forgot password lost key'),
  e('vault', null, 'App lock', 'Face ID or fingerprint', 'touch id passcode biometrics', 'phone'),
  e(
    'devices',
    null,
    'Share on your network',
    'Add a phone or computer',
    'connect pair share qr code network',
  ),
  e('devices', null, 'Open in a browser', 'Open in a browser', 'web tailscale tailnet', 'desktop'),
  e(
    'devices',
    null,
    'Use Jatayu from another computer',
    'Use Jatayu from another computer',
    'another vault remote connect server',
  ),
  e('backup', 'where', null, 'Where backups go', 's3 bucket folder google cloud storage'),
  e('backup', 'when', null, 'Back up automatically', 'schedule how often keep'),
  e('backup', 'copies', null, 'Restore a backup', 'back up now copies'),
  e('data', null, 'Export', 'Export', 'your data markdown csv zip download leave'),
  e('data', null, 'Import', 'Import', 'restore'),
  e('data', null, 'Import', 'Cards', 'anki deck apkg csv flashcards practice'),
  e('trash', null, null, 'Recently deleted', 'undo restore bin'),
  e('server', null, null, 'Administer the server', 'people invitations admin'),
]

/** Lower case, with accents and curly quotes taken off, so "Im away" finds "I’m away". */
function plain(s: string): string {
  return s
    .normalize('NFD')
    .replace(/[\u0300-\u036f'’]/g, '')
    .toLowerCase()
}

/**
 * Where on `tab` the thing called `query` is: "quiet hours" is on
 * Notifications' own tab for them. Nothing when `query` is the page's name,
 * or no thing on it.
 */
export function settingOn(
  tab: SettingsTab,
  query: string,
  offered: (entry: SettingsEntry) => boolean = () => true,
): SettingsEntry | undefined {
  const typed = plain(query).trim()
  if (plain(settingsPageInfo(tab).label).startsWith(typed)) return undefined
  return searchSettings(query, (entry) => entry.tab === tab && offered(entry))[0]
}

/**
 * What `query` finds, best first: every word typed has to start a word of the
 * setting's name, its other words, or its page. A name that matches comes
 * before a synonym that does, and a synonym before a page.
 */
export function searchSettings(
  query: string,
  offered: (entry: SettingsEntry) => boolean = () => true,
): SettingsEntry[] {
  const typed = plain(query).split(/\s+/).filter(Boolean)
  if (typed.length === 0) return []
  const starts = (text: string, word: string) =>
    plain(text)
      .split(/[^\p{L}\p{N}]+/u)
      .some((w) => w.startsWith(word))
  return SETTINGS_ENTRIES.filter(offered)
    .map((entry) => {
      const page = settingsPageInfo(entry.tab)
      let score = 0
      for (const word of typed) {
        if (starts(entry.label, word)) score += 3
        else if (starts(entry.words ?? '', word)) score += 2
        else if (starts(page.label, word)) score += 1
        else return { entry, score: 0 }
      }
      return { entry, score }
    })
    .filter((hit) => hit.score > 0)
    .sort((a, b) => b.score - a.score)
    .map((hit) => hit.entry)
}

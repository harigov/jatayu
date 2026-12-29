// Opening one record in its app: what a tapped notification was about, or what
// a card on the panel named. One place, so that both go the same way.
//
// `item` is the words `jatayu_core::notice::address_for_key` lists, app by
// app; the panel also asks for a mail `thread:` and a journal `entry:`. A
// record that has gone, or an app that is turned off, says so in one sentence
// and still lands somewhere: nobody is left where they were with no word.

import { api } from '../api'
import { call } from '../api/transport'
import { agent } from '../assistant/agent.svelte'
import { assistant, type Pane } from '../assistant/assistant.svelte'
import { jobs } from '../assistant/jobs.svelte'
import { APPS, type Section } from '../apps'
import { calendar } from '../calendar/calendar.svelte'
import { feed } from '../feed/feed.svelte'
import type { FeedScope } from '../feed/feed.svelte'
import { lookupFiles } from '../files/file-lookup'
import { files } from '../files/files.svelte'
import { purpose } from '../goals/purpose.svelte'
import { health } from '../health/health.svelte'
import type { HealthView } from '../health/health.svelte'
import { library } from '../library/library.svelte'
import { mail } from '../mail/mail.svelte'
import { mailHome } from '../mail/mailhome.svelte'
import { sendByMail } from '../mail/send-by-mail'
import { money } from '../money/money.svelte'
import { notes } from '../notes/notes.svelte'
import { details, phone } from '../phone/phone.svelte'
import { practice } from '../practice/practice.svelte'
import { reader } from '../reader/reader.svelte'
import { screentime } from '../screentime/screentime.svelte'
import { app, errorMessage, handle, isLocked } from '../state.svelte'
import { isoDate } from '../time'
import { todo } from '../todo/todo.svelte'
import { VaultError } from '../types'
import { notify } from '../ui/notify.svelte'
import { panels } from '../ui/panels.svelte'
import { handedOver } from './handed-over'

const DAY_MS = 24 * 60 * 60 * 1000

/** Show `section`, and in it the record `item` names, when it names one. */
export async function openRecord(section: Section, item: string | null = null): Promise<void> {
  // Whatever is over the app would hide what was asked for.
  panels.closeSettings()
  panels.closePalette()
  if (!app.canShow(section)) {
    notify.info(`${APPS[section].label} is turned off here.`)
    panels.openSettings('activity', 'recent')
    return
  }
  // Not health's `sources`: that is kept in Settings, which forwards itself.
  if (item !== null && item !== 'sources' && handedOver(section, item)) return
  try {
    // On a phone the assistant covers the app it was opened over: choosing
    // another app puts it away, and this one is put back on screen here.
    if (phone.on && agent.open && section === app.section && section !== 'assistant') {
      await agent.toggle()
    }
    if (item === null) {
      await app.goTo(section)
      return
    }
    const colon = item.indexOf(':')
    const kind = colon < 0 ? item : item.slice(0, colon)
    const id = colon < 0 ? '' : item.slice(colon + 1)
    const open = OPEN[section]
    if (open) await open(kind, id)
    else await app.goTo(section)
  } catch (e) {
    if (isLocked(e)) return handle(e)
    if (e instanceof VaultError && e.code === 'not_found') return missing(section, 'That item')
    notify.error(errorMessage(e))
    await app.goTo(section).catch(() => false)
  }
}

/** The record is not there: say so, and show its app, else the list of
 *  notifications, which still has its words. */
async function missing(section: Section, what: string) {
  notify.info(`${what} isn’t here any more.`)
  await land(section)
}

async function land(section: Section) {
  if (!(await app.goTo(section))) panels.openSettings('activity', 'recent')
}

/** Read a record, or say it has gone. Anything else that goes wrong is the
 *  caller's to report. */
async function found<T>(section: Section, what: string, read: () => Promise<T>): Promise<T | null> {
  try {
    return await read()
  } catch (e) {
    if (!(e instanceof VaultError && e.code === 'not_found')) throw e
    await missing(section, what)
    return null
  }
}

/**
 * What each app does with an `item`, split at its first colon: `kind` is the
 * whole of it where it has none, which is how tasks and Practice name theirs.
 */
const OPEN: Partial<Record<Section, (kind: string, id: string) => Promise<void>>> = {
  async todo(taskId, rest) {
    if (rest !== '') {
      if (!(await app.goTo('todo'))) return
      if (taskId === 'project') return todo.setScope({ kind: 'project', id: rest })
      if (taskId === 'goal') {
        purpose.selected = rest
        return todo.setScope({ kind: 'goals' })
      }
      if (taskId === 'scope') {
        return todo.setScope({ kind: rest as 'today' | 'inbox' | 'all' | 'goals' | 'sessions' })
      }
      return
    }
    const task = await found('todo', 'That task', () => api.task(taskId))
    if (!task || !(await app.goTo('todo'))) return
    // Every open task, since a notification cannot say which list it is in;
    // the detail pane opens beside it either way.
    await todo.setScope({ kind: 'all' })
    await todo.open(taskId)
    if (!todo.detail) notify.info(`“${task.title}” isn’t in your open tasks.`)
  },

  async mail(kind, id) {
    if (kind === 'thread') return mail.openFromElsewhere(id)
    if (kind === 'message')
      return void (await found('mail', 'That message', () => mail.openMessage(id)))
    if (kind === 'draft') {
      const draft = await mail.openSavedDraft(id)
      if (draft === 'sent') notify.info('That message has been sent.')
      if (draft === 'gone') await missing('mail', 'That draft')
      return
    }
    // The rest are what a card in another app's window leads to.
    if (kind === 'inbox') return mailHome.openInbox(id === 'unread')
    if (kind === 'screener') return mailHome.openScreener()
    if (kind === 'search') return mailHome.showMail(id)
    if (kind === 'compose') return sendByMail(JSON.parse(id) as Parameters<typeof sendByMail>[0])
    if (!(await app.goTo('mail'))) return
    if (kind !== 'outbox') return
    await mail.start()
    mail.selectOutbox(null)
  },

  async calendar(kind, id) {
    if (kind === 'event') {
      const event = await found('calendar', 'That event', () => api.event(id))
      if (!event || !(await app.goTo('calendar'))) return
      // On the day it starts, picked out in the rail: an event the grid has
      // not loaded is not one the rail can draw.
      calendar.goto(event.allDay ? event.localDate : isoDate(new Date(event.start)))
      calendar.selection = { kind: 'event', id }
      return
    }
    if (kind === 'uid') {
      // The calendar's id, then a uid that may hold colons of its own.
      const colon = id.indexOf(':')
      const calendarId = id.slice(0, colon)
      const uid = id.slice(colon + 1)
      const find = async (days: { from?: string; to?: string }) =>
        (await api.events({ calendarId, ...days })).find((e) => e.uid === uid)
      const near = {
        from: isoDate(new Date(Date.now() - DAY_MS)),
        to: isoDate(new Date(Date.now() + 366 * DAY_MS)),
      }
      // Nearly always in the year ahead, and the whole calendar when it is
      // not: a tap on last week's notification, or an event moved to a later
      // year.
      const event = colon < 0 ? undefined : ((await find(near)) ?? (await find({})))
      if (!event) return missing('calendar', 'That event')
      return OPEN.calendar!('event', event.id)
    }
    if (kind === 'block') {
      const from = isoDate(new Date(Date.now() - 30 * DAY_MS))
      const to = isoDate(new Date(Date.now() + 366 * DAY_MS))
      const block = (await api.blocks({ from, to })).find((b) => b.id === id)
      if (!block) return missing('calendar', 'That time block')
      if (!(await app.goTo('calendar'))) return
      calendar.goto(block.localDate)
      calendar.selection = { kind: 'block', id }
      return
    }
    if (!(await app.goTo('calendar'))) return
    if (kind === 'new')
      await calendar.newEvent(JSON.parse(id) as Parameters<typeof calendar.newEvent>[0])
  },

  async notes(kind, id) {
    let note = id
    if (kind === 'recording') {
      const recording = await found('notes', 'That recording', () => call('getRecording', { id }))
      if (!recording) return
      if (!recording.noteId) {
        if (!(await app.goTo('notes'))) return
        // The meetings' own list, where the recording shows how far it has got.
        notes.origin = 'meeting'
        notify.info('The notes for that meeting aren’t ready yet.')
        return
      }
      note = recording.noteId
    } else if (kind !== 'note') {
      await app.goTo('notes')
      return
    }
    if (!(await found('notes', 'That note', () => api.note(note)))) return
    if (!(await app.goTo('notes'))) return
    await notes.openNote(note)
    details.open('notes')
  },

  async journal(kind, id) {
    if (kind !== 'entry') return void (await app.goTo('journal'))
    if ((await app.revealEntry(id)) === 'gone') await missing('journal', 'That entry')
  },

  async health(kind, id) {
    // Where data comes from is kept in Settings.
    if (kind === 'sources') return panels.openSettings('health', 'sources')
    if (!(await app.goTo('health'))) return
    if (kind === 'view') health.setView(id as HealthView)
    else if (kind === 'workout') health.openWorkout(id)
    else if (kind === 'document') health.openDocument(id)
    else if (kind === 'day') health.openMealDay(id)
    else if (kind === 'medications') health.setView('medications')
    else if (kind === 'body') {
      health.setView('today')
      health.checkinOpen = true
    }
  },

  async money(kind, id) {
    if (kind === 'stock') {
      const portfolio = await api.stocks()
      if (!portfolio.stocks.some((r) => r.stock.id === id)) return missing('money', 'That stock')
    }
    if (!(await app.goTo('money'))) return
    if (kind === 'stock') money.openStock(id)
    else if (kind === 'accounts' || kind === 'subscriptions') money.setView(kind)
    else if (kind === 'view') money.setView(id as Parameters<typeof money.setView>[0])
    else if (kind === 'add') money.addStock()
    else if (kind === 'txns')
      await money.showTransactions(JSON.parse(id) as Parameters<typeof money.showTransactions>[0])
  },

  async feed(kind, id) {
    if (!(await app.goTo('feed'))) return
    if (kind === 'scope') return feed.select(JSON.parse(id) as FeedScope)
    if (kind === 'story') {
      if (!(await feed.openInSource(id))) await missing('feed', 'That story')
      return
    }
    if (kind !== 'source') return
    await feed.refreshSources()
    if (!feed.sources.some((s) => s.source.id === id)) return missing('feed', 'That source')
    await feed.select({ kind: 'source', id })
  },

  async library(kind, id) {
    if (!(await app.goTo('library'))) return
    if (kind === 'item') await library.open(id)
    else if (kind === 'shelved') {
      const { item, shelf } = JSON.parse(id) as {
        item: string
        shelf: Parameters<typeof library.selectShelf>[0]
      }
      // The shelf first: choosing one closes whatever is open on the last.
      await library.selectShelf(shelf)
      await library.open(item)
    }
  },

  async files(kind, id) {
    if (kind === 'read') {
      const { id: file, ...place } = JSON.parse(id) as { id: string } & Parameters<
        typeof reader.openFile
      >[1]
      if (await app.goTo('files')) await reader.openFile(file, place)
      return
    }
    if (!(await app.goTo('files'))) return
    if (kind === 'open') files.open(id)
    if (kind !== 'show') return
    await files.start()
    const [file] = await lookupFiles([id], { fresh: true })
    if (!file) {
      notify.warn('That file is no longer in Files.')
      return
    }
    // In the folder it is in, or among the encrypted files, which have none.
    if (file.storage.kind === 'plain') {
      const slash = file.storage.path.lastIndexOf('/')
      files.openFolder(slash < 0 ? '' : file.storage.path.slice(0, slash))
    } else {
      files.setView('encrypted')
    }
    files.select(file.id)
  },

  async screentime(kind, id) {
    if (!(await app.goTo('screentime'))) return
    if (kind === 'view') screentime.setView(id as Parameters<typeof screentime.setView>[0])
    else if (kind === 'summary')
      screentime.showSummary(JSON.parse(id) as Parameters<typeof screentime.showSummary>[0])
    else if (kind === 'day') screentime.openTimeline(id, [])
  },

  async practice(itemId, rest) {
    if (itemId === 'start' || itemId === 'edit') {
      if (!(await app.goTo('practice'))) return
      if (itemId === 'edit') return practice.editCard(rest)
      return practice.startSession(null)
    }
    if (!(await found('practice', 'That item', () => api.practiceItem(itemId)))) return
    await practice.reveal(itemId)
  },

  async assistant(kind, id) {
    if (kind === 'job') {
      if (!(await jobs.load(id))) return missing('assistant', 'That background work')
      return panels.openSettings('activity', 'work')
    }
    if (kind === 'routine') {
      await assistant.start()
      if (!assistant.routines.some((r) => r.id === id)) {
        return missing('assistant', 'That routine')
      }
      assistant.expanded = id
      return showPane('routines')
    }
    if (kind === 'chat') {
      await agent.load()
      if (!(await app.goTo('assistant'))) return
      // On a phone, the conversation rather than the list of them.
      details.open('assistant')
      await agent.openThread(id)
      return
    }
    await app.goTo('assistant')
  },
}

/** One of the Assistant app's standing pages, beside its chats. */
async function showPane(pane: Pane) {
  if (!(await app.goTo('assistant'))) return
  // Before the pane: on a phone, the list of chats closes any pane left open.
  details.open('assistant')
  assistant.setPane(pane)
}

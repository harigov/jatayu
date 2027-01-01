<script lang="ts">
  // The day and week grid: hours down the side, days across the top, and
  // everything that happens in them drawn in between.
  //
  // The kinds of thing that share the grid are told apart by weight rather
  // than by colour, because colour is already spoken for -- it says which
  // project or which calendar something belongs to.
  //
  //   block     a light fill, a bar down the left       -- your own time
  //   event     the same, a shade lighter               -- a calendar's
  //   new       outlined all round, raised              -- not saved yet
  //
  // Whether a block was a plan or time spent is not drawn: no calendar
  // draws that, and the clock decides it anyway (`Vault::settle_blocks`).
  //
  // Overlapping things are packed into lanes by `packLanes` in a day, so two
  // clashing meetings each take half the column and an unrelated one later is
  // untouched. A week column is too narrow for that and uses `cascade`.

  import { flushSync, untrack } from 'svelte'
  import { pullToRefresh } from '../../lib/ui/pull-refresh'
  import { holdDrag } from '../../lib/ui/hold-drag'
  import { swipeBetween } from '../../lib/ui/swipe-between'
  import { pinch } from '../../lib/ui/zoom'
  import { pref } from '../../lib/prefs'
  import { calendar, DEFAULT_BLOCK_MINUTES, type Slot } from '../../lib/calendar/calendar.svelte'
  import { dateFormat, formatMinutes, hourLabel, timeOfDay } from '../../lib/format'
  import { menu } from '../../lib/ui/menu.svelte'
  import {
    calendarTaskMenu,
    dayMenu,
    draftMenu,
    eventMenu,
    readingMenu,
    slotMenu,
    timeMenu,
  } from '../../lib/shell/menus'
  import { dayIn } from '../../lib/calendar/recurrence'
  import {
    MIN_BLOCK_MINUTES,
    SNAP_MINUTES,
    minutesOfDay,
    offsetInDay,
    packLanes,
    snap,
    todayIso,
  } from '../../lib/time'
  import { cascade } from '../../lib/calendar/week-layout'
  import { dayDropTarget, startDayMove } from '../../lib/calendar/day-move'
  import { phone } from '../../lib/phone/phone.svelte'
  import { blockStart } from '../../lib/calendar/start'
  import type { CalendarEvent, Proposal, TimeBlock } from '../../lib/types'
  import Icon from '../ui/Icon.svelte'
  import Symbol from '../ui/Symbol.svelte'
  import ProposalGhost from '../assistant/ProposalGhost.svelte'
  import TrackerIcon from '../trackers/TrackerIcon.svelte'

  let { days }: { days: string[] } = $props()

  /** A phone's hour, which two fingers make shorter or taller. */
  const HOUR_LEAST = 36
  const HOUR_MOST = 120
  const hourPref = pref<number>(
    'jatayu.calendar.hour',
    (raw) => {
      const n = Number(raw)
      return n >= HOUR_LEAST && n <= HOUR_MOST ? n : 60
    },
    60,
  )
  let phoneHour = $state(hourPref.get())

  /**
   * Height of one hour. The single number the whole geometry is derived from.
   * Taller on a phone, where a half hour has to be a box a finger can hit:
   * thirty pixels, not twenty-three, until pinched to something else.
   */
  const HOUR = $derived(phone.on ? phoneHour : 46)
  const DAY_HEIGHT = $derived(HOUR * 24)
  /** How close to the bottom edge counts as "resize" rather than "move". */
  const RESIZE_GRIP = 7
  /**
   * How far the pointer must travel before a press on something becomes a
   * drag of it: until then it is a click, and nothing is drawn as being
   * dragged. What keeps a click -- or a drag put back where it began --
   * from writing anything is that a move is snapped by the distance moved,
   * not to the quarter hours: see `onColumnPointerMove`.
   */
  const DRAG_SLOP = 4
  /**
   * How tall a slot must be to put its start time under its title, and to
   * hold one line with the usual padding round it. Below the first -- 30
   * minutes is 23px -- there is room for the title alone; below the second --
   * 15 minutes is 11.5px -- even that needs the padding gone.
   */
  const TWO_LINES = 34
  const ONE_LINE = 21
  /** A finger's bottom edge to resize by, and the least height that has one:
   *  shorter, and there would be nothing left to move it by. */
  const FINGER_GRIP = 14
  const FINGER_RESIZE_FROM = 44

  let body = $state<HTMLDivElement | null>(null)
  /** The days without the hours beside them: what a swipe moves. */
  let daysBox = $state<HTMLDivElement | null>(null)

  /**
   * Where a move or a resize was pressed, and whether the pointer has since
   * gone far enough for it to be one -- see `DRAG_SLOP`. Until it has, it
   * is a click, and nothing is drawn as being dragged.
   */
  interface Press {
    x: number
    y: number
    lifted: boolean
  }

  /**
   * A gesture in flight: creating, moving or resizing.
   *
   * Held here rather than written through on every pointer move. A drag is
   * sixty events a second and each one would be a store mutation, a re-pack
   * of every lane in the column and a queued write; instead the draft draws
   * itself and one change lands on pointer-up.
   */
  type Drag =
    | { mode: 'create'; day: string; from: number; to: number }
    | (Press & {
        mode: 'move'
        id: string
        day: string
        start: number
        length: number
        /** Where in the block it was grabbed, so it does not jump. */
        grabbed: number
        /** Where it began, so a click that moved nothing writes nothing. */
        from: { day: string; start: number }
        /**
         * Set when the row being moved is a ghost rather than a real block:
         * which proposal to accept, and the record it would save, on drop.
         */
        proposal?: Proposal
        ghostBlock?: TimeBlock
        /** Set when it is the unsaved new event: the drop moves the draft. */
        draft?: true
        /** Set when it is an account calendar's event: the drop goes to its server. */
        event?: CalendarEvent
      })
    | (Press & {
        mode: 'resize'
        id: string
        day: string
        start: number
        end: number
        from: { length: number }
        draft?: true
        event?: CalendarEvent
      })
    | null
  let drag = $state<Drag>(null)
  /** A finger has hold of the gesture; `key` is the slot it picked up, and
   *  null for empty time. Its element has to stay in the page until the
   *  finger lifts, or the touch is never heard of again. */
  let held = $state<{ key: string | null } | null>(null)
  /** A task being dragged in from the rail, and the slot it is over. */
  let dropAt = $state<{ day: string; minutes: number } | null>(null)
  /** The day in the band an all-day event is being dragged over. */
  let bandDrop = $state<string | null>(null)

  const hours = Array.from({ length: 24 }, (_, h) => h)

  function clockOf(minutes: number): string {
    const at = new Date()
    at.setHours(0, 0, 0, 0)
    at.setMinutes(minutes)
    return timeOfDay(at)
  }

  /** Minutes from midnight for a pointer at `clientY` within `el`. */
  function minutesAt(el: HTMLElement, clientY: number): number {
    const rect = el.getBoundingClientRect()
    const raw = ((clientY - rect.top) / HOUR) * 60
    return Math.max(0, Math.min(24 * 60, raw))
  }

  // ── laying a column out ────────────────────────────────────────────────

  interface Placed {
    slot: Slot
    top: number
    height: number
    /** CSS lengths: a week's inset is pixels of a column of any width. */
    left: string
    width: string
    /** The width while selected, where a later lane stands over its edge. */
    clear?: string
  }

  /** How far a later start is set in over an earlier one, in a week. */
  const INSET = 12

  /** The chip standing for what a crowded column does not show. */
  interface More {
    key: string
    top: number
    count: number
  }

  function layout(iso: string): { placed: Placed[]; more: More[] } {
    const slots = calendar.slotsOn(iso).filter((s) => held !== null || !isDragging(s))
    const box = (slot: Slot) => ({
      slot,
      top: (slot.start / 60) * HOUR,
      height: Math.max(((slot.end - slot.start) / 60) * HOUR, (MIN_BLOCK_MINUTES / 60) * HOUR),
    })
    // One day is a wide column, so every lane fits and nothing is folded. A
    // week cascades, and the day view is where what it folds can be read.
    if (days.length === 1) {
      const placed = packLanes(slots).map(({ item, lane, lanes }) => {
        // Lanes overlap slightly rather than tiling exactly: a 4% bleed lets
        // three clashing meetings still show a sliver of the one behind.
        const width = lanes === 1 ? 100 : 100 / lanes + 4
        const left = (lane * (100 - width)) / Math.max(1, lanes - 1)
        // Where the next lane starts, for the selected block: raised over it,
        // it must not cover the start of that one's name.
        const clear = lane < lanes - 1 ? `${(100 - width) / (lanes - 1)}%` : undefined
        return { ...box(item), left: `${left}%`, width: `${width}%`, clear }
      })
      return { placed, more: [] }
    }
    const { placed, hidden } = cascade(slots)
    // One chip per run of overlapping hidden things, at the run's start.
    const more: More[] = []
    let end = -Infinity
    for (const slot of hidden) {
      const last = more[more.length - 1]
      if (last && slot.start < end) last.count++
      else more.push({ key: slot.key, top: (slot.start / 60) * HOUR, count: 1 })
      end = Math.max(end, slot.end, slot.start + MIN_BLOCK_MINUTES)
    }
    return {
      placed: placed.map(({ item, depth, lane, lanes }) => {
        const inset = `${depth * INSET}px`
        return {
          ...box(item),
          left: `calc(${inset} + (100% - ${inset}) * ${lane} / ${lanes})`,
          width: `calc((100% - ${inset}) / ${lanes})`,
        }
      }),
      more,
    }
  }

  /** Is this slot the one currently under the pointer? It is drawn as the draft. */
  function isDragging(slot: Slot): boolean {
    if (!drag || drag.mode === 'create' || !drag.lifted) return false
    return (slot.block?.id ?? slot.event?.id) === drag.id
  }

  /** A press on something movable at `e`, not yet a drag. */
  function pressed(e: PointerEvent): Press {
    return { x: e.clientX, y: e.clientY, lifted: false }
  }

  /**
   * The menu for whatever is under the pointer.
   *
   * Selecting first, so the rail on the right is showing the same thing the
   * menu is about -- a menu raised on one block while the panel describes
   * another is two answers to the same question.
   */
  function onSlotContextMenu(e: MouseEvent, slot: Slot) {
    // A ghost is not on disk yet, so the ordinary block menu -- rename,
    // delete, "this is what happened" -- has nothing to act on. Its own
    // detail pane offers the only two things that make sense: accept and
    // decline, and a right-click opens it exactly as a left one does.
    if (slot.proposal) return void calendar.selectProposal(slot.proposal)
    // `select` is total and knows which of the four kinds of slot have a
    // panel behind them: a reading and the live timer have none, and asking
    // for one deselects rather than selecting something else.
    //
    // Not on a phone, where a long press is how this menu is reached and
    // selecting would put the block's whole page over the grid, under it.
    if (!phone.on) calendar.select(slot)
    menu.show(e, slotMenu(slot))
  }

  /**
   * The draft rectangle, if a gesture is in flight on `iso` -- in the colour
   * of the calendar the result will land on, so a drag on empty time says
   * before it is let go whether it is making a block or a Work event.
   */
  function draftOn(
    iso: string,
  ): { top: number; height: number; label: string; color: string } | null {
    if (!drag || drag.day !== iso) return null
    if (drag.mode !== 'create' && !drag.lifted) return null
    const [from, to] =
      drag.mode === 'create'
        ? [Math.min(drag.from, drag.to), Math.max(drag.from, drag.to)]
        : drag.mode === 'move'
          ? [drag.start, drag.start + drag.length]
          : [drag.start, drag.end]
    const height = Math.max(((to - from) / 60) * HOUR, (MIN_BLOCK_MINUTES / 60) * HOUR)
    const color =
      drag.mode === 'create'
        ? calendar.colorOfCalendar(calendar.defaultCalendar?.id ?? null)
        : drag.draft
          ? calendar.colorOfCalendar(calendar.draft?.calendarId ?? null)
          : drag.event
            ? calendar.colorOfCalendar(drag.event.calendarId)
            : 'var(--accent)'
    return {
      top: (from / 60) * HOUR,
      height,
      label: `${clockOf(from)} – ${clockOf(Math.max(to, from + MIN_BLOCK_MINUTES))}`,
      color,
    }
  }

  interface Pending {
    start: number
    end: number
    top: number
    height: number
    color: string
    title: string
    time: string
  }

  /**
   * The new event not saved yet, where it falls in `iso`'s column -- or
   * nothing while it is the thing being dragged, when the gesture's own
   * rectangle stands in for it.
   *
   * Not a `Slot`, and not packed into lanes with the rest. It is the one
   * thing on the grid being edited, drawn over whatever it would clash with
   * so the clash is visible; packing it would halve the meeting beside it
   * for the length of an edit that may yet be cancelled.
   */
  function pendingOn(iso: string): Pending | null {
    const open = calendar.draft
    if (!open || open.draft.allDay) return null
    if (drag && drag.mode !== 'create' && drag.draft && drag.lifted) return null
    const start = offsetInDay(open.draft.start, iso)
    const end = offsetInDay(open.draft.end, iso)
    if (end <= 0 || start >= 24 * 60) return null
    const from = Math.max(0, start)
    const to = Math.min(24 * 60, Math.max(end, start + MIN_BLOCK_MINUTES))
    return {
      start: from,
      end: to,
      top: (from / 60) * HOUR,
      height: Math.max(((to - from) / 60) * HOUR, (MIN_BLOCK_MINUTES / 60) * HOUR),
      color: calendar.colorOfCalendar(open.calendarId),
      title: open.draft.title.trim() || 'New event',
      time: `${clockOf(from)} – ${clockOf(to)}`,
    }
  }

  /** Does the unsaved all-day event cover `iso`? For the band over the grid. */
  function pendingAllDayOn(iso: string): boolean {
    const open = calendar.draft
    if (!open?.draft.allDay) return false
    const first = dayIn(open.draft.start, open.draft.tz)
    // The end is the midnight *after* the last day, so a moment before it
    // is on the last day itself.
    const last = dayIn(new Date(Date.parse(open.draft.end) - 1).toISOString(), open.draft.tz)
    return first <= iso && iso <= (last < first ? first : last)
  }

  // ── gestures ───────────────────────────────────────────────────────────

  // Note what these handlers deliberately do *not* do: capture the pointer.
  // Capturing would send every move to the column the gesture started in,
  // which is precisely the thing that must not happen -- dragging Tuesday's
  // block onto Thursday is the gesture this grid exists for. Instead each
  // column reports the moves that happen over it, and a window-level
  // pointerup ends the gesture even if it finishes off the grid entirely.

  // A finger does none of the dragging by these pointer handlers. On a phone
  // a touch on the grid is the start of a scroll far more often than the
  // start of a drag, and the browser takes it for one (`touch-action` on the
  // column). So a finger that moves scrolls, one that taps selects, and one
  // held still picks up -- see "by a finger" below, which feeds the same
  // `drag` and ends in the same `endGesture`.
  /** The press the last click follows was a finger's. */
  let fingered = false

  function onColumnPointerDown(e: PointerEvent, iso: string) {
    // Only the background starts a create; a pointerdown on a block is
    // handled below and stops propagating.
    if (e.button !== 0 || e.pointerType === 'touch') return
    const at = snap(minutesAt(e.currentTarget as HTMLElement, e.clientY))
    drag = { mode: 'create', day: iso, from: at, to: at + SNAP_MINUTES }
  }

  /** A finger's tap on a block. A mouse's was handled when it pressed. */
  function onSlotClick(e: MouseEvent, slot: Slot) {
    if (!fingered) return
    fingered = false
    // A reading and the running timer have no panel of their own, so a tap
    // shows what can be done with them rather than selecting nothing.
    if (slot.reading || slot.live) menu.show(e, slotMenu(slot))
    else calendar.select(slot)
  }

  function onSlotPointerDown(e: PointerEvent, placed: Placed, iso: string) {
    fingered = e.pointerType === 'touch'
    if (fingered) return
    const slot = placed.slot
    // A block of your own, or an account calendar's event: `movable` has
    // already said whether this one may go anywhere.
    const id = slot.block?.id ?? slot.event?.id
    if (!slot.movable || !id || e.button !== 0) {
      // Not draggable, but still selectable.
      calendar.select(slot)
      e.stopPropagation()
      return
    }
    e.stopPropagation()

    if (slot.proposal) {
      // A ghost only ever moves; there is nothing on disk to resize, and
      // resizing before it exists would be editing a record that is not
      // there yet. Its length is changed in the detail pane instead.
      calendar.selectProposal(slot.proposal)
      const el = (e.currentTarget as HTMLElement).parentElement!
      drag = moving(slot, id, iso, minutesAt(el, e.clientY), pressed(e))
      return
    }

    calendar.select(slot)
    const el = (e.currentTarget as HTMLElement).parentElement!
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect()

    drag =
      box.bottom - e.clientY <= RESIZE_GRIP
        ? resizing(slot, id, iso, pressed(e))
        : moving(slot, id, iso, minutesAt(el, e.clientY), pressed(e))
  }

  /** `slot` picked up to be moved, grabbed `at` that minute of its column. */
  function moving(slot: Slot, id: string, iso: string, at: number, press: Press): Drag {
    return {
      mode: 'move',
      id,
      day: iso,
      start: slot.start,
      length: Math.max(MIN_BLOCK_MINUTES, slot.end - slot.start),
      grabbed: at - slot.start,
      from: { day: iso, start: slot.start },
      ...(slot.proposal
        ? { proposal: slot.proposal, ghostBlock: slot.block }
        : { event: slot.event }),
      ...press,
    }
  }

  /** `slot` picked up by its bottom edge. */
  function resizing(slot: Slot, id: string, iso: string, press: Press): Drag {
    return {
      mode: 'resize',
      id,
      day: iso,
      start: slot.start,
      end: slot.end,
      from: { length: slot.end - slot.start },
      event: slot.event,
      ...press,
    }
  }

  /**
   * The unsaved new event, picked up: moved, or stretched from its bottom
   * edge -- the same two gestures a block answers to, so the draft's time
   * can be set by hand on the grid as well as by typing in the rail.
   */
  function onPendingPointerDown(e: PointerEvent, iso: string, at: Pending) {
    e.stopPropagation()
    if (e.button !== 0 || e.pointerType === 'touch') return
    const el = (e.currentTarget as HTMLElement).parentElement!
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect()
    drag =
      box.bottom - e.clientY <= RESIZE_GRIP
        ? {
            mode: 'resize',
            id: 'draft',
            day: iso,
            start: at.start,
            end: at.end,
            from: { length: at.end - at.start },
            draft: true,
            ...pressed(e),
          }
        : {
            mode: 'move',
            id: 'draft',
            day: iso,
            start: at.start,
            length: Math.max(MIN_BLOCK_MINUTES, at.end - at.start),
            grabbed: minutesAt(el, e.clientY) - at.start,
            from: { day: iso, start: at.start },
            draft: true,
            ...pressed(e),
          }
  }

  function onColumnPointerMove(e: PointerEvent, iso: string) {
    // A finger's moves arrive here too, from the column it came down on.
    if (!drag || held) return
    if (drag.mode !== 'create' && !drag.lifted) {
      if (Math.hypot(e.clientX - drag.x, e.clientY - drag.y) < DRAG_SLOP) return
      drag = { ...drag, lifted: true }
    }
    dragTo(iso, minutesAt(e.currentTarget as HTMLElement, e.clientY))
  }

  /** The gesture's other end is now at minute `at` of `iso`. */
  function dragTo(iso: string, at: number) {
    if (!drag) return
    if (drag.mode === 'create') {
      drag = { ...drag, to: snap(at) }
    } else if (drag.mode === 'move') {
      // The day comes from the column the pointer is over, so a block can be
      // dragged across the week and not merely up and down its own day.
      //
      // Snapped by how far it has moved rather than to the quarter hours,
      // so a meeting at 10:05 goes to 10:20 or 11:05 -- and one put back
      // where it was is where it was, not at 10:00, which would be a write
      // to its server (and a question about its guests) for no change.
      const was = drag.from.start
      drag = { ...drag, day: iso, start: Math.max(0, was + snap(at - drag.grabbed - was)) }
    } else {
      // The same for the bottom edge: by how far it has been pulled.
      const was = drag.start + drag.from.length
      drag = { ...drag, end: Math.max(drag.start + MIN_BLOCK_MINUTES, was + snap(at - was)) }
    }
  }

  async function endGesture() {
    const gesture = drag
    drag = null
    if (!gesture) return

    if (gesture.mode === 'create') {
      const from = Math.min(gesture.from, gesture.to)
      const to = Math.max(gesture.from, gesture.to)
      const click = to - from <= SNAP_MINUTES
      // A click away from an unsaved event puts it down, the way a click
      // outside any editor does; a drag still means "a new one, here".
      if (click && calendar.draft) {
        calendar.cancelDraft()
        return
      }
      // A click rather than a drag: give it a sensible hour rather than the
      // fifteen minutes the pointer technically covered.
      const minutes = click ? DEFAULT_BLOCK_MINUTES : to - from
      // A block, or a draft on the default calendar -- `newEvent` decides.
      await calendar.newEvent({ day: gesture.day, startMinutes: from, minutes })
    } else if (gesture.mode === 'move') {
      // Only if it actually moved. A plain click on a block selects it, and
      // that must not queue a write of identical values -- which would bump
      // `updatedAt` on every glance and make "recently changed" meaningless.
      if (gesture.day !== gesture.from.day || gesture.start !== gesture.from.start) {
        if (gesture.draft) {
          calendar.moveDraft(gesture.day, gesture.start)
        } else if (gesture.proposal && gesture.ghostBlock) {
          // A ghost has nothing on disk to move -- dragging it *is* accepting
          // it, at the time it was dropped.
          await calendar.acceptGhostMove(
            gesture.proposal,
            gesture.ghostBlock,
            gesture.day,
            gesture.start,
          )
        } else if (gesture.event) {
          // Its server's to move: drawn where it was dropped meanwhile, and
          // asked about first if it repeats or has guests -- see the store.
          void calendar.moveEvent(gesture.event, gesture.day, gesture.start)
        } else {
          calendar.moveBlock(gesture.id, gesture.day, gesture.start)
        }
      }
    } else if (gesture.end - gesture.start !== gesture.from.length) {
      if (gesture.draft) calendar.resizeDraft(gesture.end - gesture.start)
      else if (gesture.event) void calendar.resizeEvent(gesture.event, gesture.end - gesture.start)
      else calendar.resizeBlock(gesture.id, gesture.end - gesture.start)
    }
  }

  // ── by a finger ────────────────────────────────────────────────────────

  // Held still (`holdDrag`): a block comes up to be moved, or stretched when
  // it is held by its bottom edge, and empty time gets a new hour that goes
  // where the finger does. Let go without moving, it is the menu, as a long
  // press always was. A block that cannot be moved is not picked up.

  /** The hour drawn for a finger on empty time, from its hour or half hour. */
  function newHourAt(at: number): { from: number; to: number } {
    const from = Math.min(24 * 60 - DEFAULT_BLOCK_MINUTES, Math.floor(at / 30) * 30)
    return { from, to: from + DEFAULT_BLOCK_MINUTES }
  }

  function liftAt(target: Element, x: number, y: number): boolean {
    if (target.closest('.pending, .mark, .play, .more')) return false
    const column = target.closest<HTMLElement>('.col')
    const iso = column?.dataset.day
    if (!column || !iso) return false
    const at = minutesAt(column, y)
    const el = target.closest<HTMLElement>('[data-slot]')
    if (!el) {
      drag = { mode: 'create', day: iso, ...newHourAt(at) }
      held = { key: null }
      return true
    }
    const slot = calendar.slotsOn(iso).find((s) => s.key === el.dataset.slot)
    const id = slot?.block?.id ?? slot?.event?.id
    if (!slot?.movable || !id) return false
    const box = el.getBoundingClientRect()
    const press = { x, y, lifted: false }
    drag =
      !slot.proposal && box.height >= FINGER_RESIZE_FROM && box.bottom - y <= FINGER_GRIP
        ? resizing(slot, id, iso, press)
        : moving(slot, id, iso, at, press)
    held = { key: slot.key }
    return true
  }

  /** A phone's grid is one day, so a finger moves the time and not the day. */
  function fingerTo(_x: number, y: number) {
    if (!drag) return
    const column = daysBox?.querySelector<HTMLElement>(`.col[data-day="${drag.day}"]`)
    if (!column) return
    const at = minutesAt(column, y)
    if (drag.mode === 'create') {
      drag = { ...drag, ...newHourAt(at) }
    } else {
      drag = { ...drag, lifted: true }
      dragTo(drag.day, at)
    }
  }

  function fingerDrop() {
    held = null
    void endGesture()
  }

  function fingerCancel() {
    held = null
    drag = null
  }

  // Two fingers on the grid: the hour's height, with the time between them
  // staying between them.
  let pinched = { hour: 60, at: 0 }

  function pinchStart(_x: number, y: number): void | false {
    if (!body || held) return false
    pinched = { hour: HOUR, at: (body.scrollTop + y - body.getBoundingClientRect().top) / HOUR }
  }

  function pinchMove(scale: number, _x: number, y: number) {
    if (!body) return
    const hour = Math.round(pinched.hour * scale)
    phoneHour = Math.max(HOUR_LEAST, Math.min(HOUR_MOST, hour))
    // The grid at its new height, before it is scrolled within it.
    flushSync()
    body.scrollTop = pinched.at * phoneHour - (y - body.getBoundingClientRect().top)
  }

  // ── moving an all-day event along the band ─────────────────────────────

  const band = dayDropTarget(
    (iso) => (bandDrop = iso),
    (move, iso) => calendar.moveToDay(move, iso),
  )

  // ── dropping a task in from the rail ───────────────────────────────────

  function onDragOver(e: DragEvent, iso: string) {
    if (!e.dataTransfer?.types.includes('text/x-jatayu-task')) return
    e.preventDefault()
    e.dataTransfer.dropEffect = 'copy'
    dropAt = { day: iso, minutes: snap(minutesAt(e.currentTarget as HTMLElement, e.clientY)) }
  }

  async function onDrop(e: DragEvent, iso: string) {
    const id = e.dataTransfer?.getData('text/x-jatayu-task')
    const at = dropAt
    dropAt = null
    if (!id) return
    e.preventDefault()
    await calendar.scheduleTask(
      id,
      iso,
      at?.minutes ?? snap(minutesAt(e.currentTarget as HTMLElement, e.clientY)),
    )
  }

  // ── the "now" line ─────────────────────────────────────────────────────

  const currentDay = $derived(todayIso())
  // `calendar.now` ticks, so this recomputes with it and the line creeps
  // down the column without a second timer in here.
  const nowMinutes = $derived.by(() => {
    void calendar.now
    return minutesOfDay(new Date())
  })

  // Open with now a third of the way down, where the day is behind and ahead
  // of it; a window without today opens on its working day, not at midnight.
  //
  // Keyed on the window rather than on its contents, so booking an hour at
  // seven in the morning does not yank the view back up to it. Today, pressed,
  // scrolls there again, smoothly. A phone stepping to another day stays at
  // the hour it was at.
  let scrolledFor = ''
  let todaySeen = calendar.todayCount
  $effect(() => {
    const key = `${days[0]}:${days.length}`
    const asked = calendar.todayCount
    if (!body) return
    const again = asked !== todaySeen
    if (scrolledFor === key && !again) return
    const stepped = phone.on && scrolledFor !== '' && !again
    scrolledFor = key
    todaySeen = asked
    if (stepped) return
    const view = body
    const top = untrack(() => {
      if (days.includes(todayIso())) return (nowMinutes / 60) * HOUR - view.clientHeight / 3
      const starts = days.flatMap((d) => calendar.slotsOn(d).map((s) => s.start))
      return ((Math.min(...starts, 8 * 60) - 30) / 60) * HOUR
    })
    const smooth = again && !window.matchMedia('(prefers-reduced-motion: reduce)').matches
    view.scrollTo({ top: Math.max(0, top), behavior: smooth ? 'smooth' : 'auto' })
  })
</script>

<!-- A finger's own end is `holdDrag`'s, which hears of it after these. -->
<svelte:window
  onpointerup={() => {
    if (!held) void endGesture()
  }}
  onpointercancel={() => {
    if (!held) drag = null
  }}
/>

<div class="grid" style="--hour: {HOUR}px; --day-h: {DAY_HEIGHT}px; --cols: {days.length}">
  <!-- Day headings, and the band of things that have no time of day. -->
  <div class="head">
    <div class="corner"></div>
    {#each days as iso (iso)}
      {@const booked = calendar.minutesOn(iso)}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        class="dayhead"
        class:now={iso === currentDay}
        oncontextmenu={(e) => menu.show(e, dayMenu(iso))}
      >
        <button
          class="daylabel"
          onclick={() => {
            calendar.view = 'day'
            calendar.goto(iso)
          }}
        >
          <span class="weekday"
            >{dateFormat({ weekday: 'short' }).format(new Date(iso + 'T00:00'))}</span
          >
          <span class="daynum">{Number(iso.slice(8, 10))}</span>
        </button>
        {#if calendar.hasEntry(iso)}
          <span class="wrote" role="img" aria-label="Journal entry">
            <Symbol name="notebook" size={13} />
          </span>
        {/if}
        <div class="daymeta">
          {#if booked > 0}
            <span class="tally" title="Time booked" aria-label="{formatMinutes(booked)} booked"
              >{formatMinutes(booked)}</span
            >
          {/if}
        </div>
      </div>
    {/each}
  </div>

  <div class="band">
    <div class="bandgutter">All day</div>
    {#each days as iso (iso)}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        class="bandcell"
        class:droptarget={bandDrop === iso}
        ondragover={(e) => band.over(e, iso)}
        ondragleave={band.leave}
        ondrop={(e) => band.drop(e, iso)}
      >
        {#if pendingAllDayOn(iso)}
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <span
            class="chip pendingchip"
            style="--c: {calendar.colorOfCalendar(calendar.draft?.calendarId ?? null)}"
            title="Not saved yet"
            oncontextmenu={(e) => menu.show(e, draftMenu())}
            ><span class="chip-text">{calendar.draft?.draft.title.trim() || 'New event'}</span
            ></span
          >
        {/if}
        {#each calendar.allDayOn(iso) as event (event.id)}
          {@const cal = calendar.calendarOf(event.calendarId)}
          {@const movable = calendar.canMove(event)}
          <button
            class="chip event"
            class:cancelled={event.status === 'cancelled'}
            class:movable
            class:saving={calendar.moves.has(event.id)}
            style="--c: {cal?.color ?? 'var(--fg-subtle)'}"
            title={event.title + (cal ? ` — ${cal.name}` : '')}
            draggable={movable && !phone.on}
            ondragstart={(e) => startDayMove(e, { kind: 'event', id: event.id, from: iso })}
            ondragend={() => (bandDrop = null)}
            onclick={() => (calendar.selection = { kind: 'event', id: event.id })}
            oncontextmenu={(e) => {
              // Not on a phone: the page would open under the menu.
              if (!phone.on) calendar.selection = { kind: 'event', id: event.id }
              menu.show(e, eventMenu(event))
            }}><span class="chip-text">{event.title}</span></button
          >
        {/each}
        {#each calendar.untimedMarksOn(iso) as mark (mark.key)}
          <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
          <span
            class="chip reading"
            style="--c: {mark.tracker.color}"
            title={mark.label}
            onclick={(e) => {
              if (phone.on) menu.show(e, readingMenu(mark.reading, mark.tracker))
            }}
            oncontextmenu={(e) => menu.show(e, readingMenu(mark.reading, mark.tracker))}
          >
            <TrackerIcon
              name={mark.tracker.icon}
              color={mark.tracker.color}
              size={13}
              tile={false}
            />
            <span class="chip-text">{mark.label}</span>
          </span>
        {/each}
        {#each calendar.tasksOn(iso) as task (task.id)}
          <button
            class="chip task"
            class:done={task.status === 'done'}
            style="--c: {calendar.projectOf(task.projectId)?.color ?? 'var(--accent)'}"
            title="Due: {task.title}"
            draggable={!phone.on}
            ondragstart={(e) => e.dataTransfer?.setData('text/x-jatayu-task', task.id)}
            onclick={(e) => {
              if (phone.on) menu.show(e, calendarTaskMenu(task))
              else calendar.selection = null
            }}
            oncontextmenu={(e) => menu.show(e, calendarTaskMenu(task))}
          >
            <Icon name={task.status === 'done' ? 'check' : 'circle'} size={11} weight={2} />
            <span class="chip-text">{task.title}</span>
          </button>
        {/each}
      </div>
    {/each}
  </div>

  <!-- The grid proper. -->
  <div
    class="body scroll"
    bind:this={body}
    use:pullToRefresh={{ refresh: () => calendar.syncAll(), disabled: drag !== null }}
    use:swipeBetween={{
      next: () => calendar.step(1),
      prev: () => calendar.step(-1),
      disabled: drag !== null,
      moves: () => daysBox,
    }}
    use:pinch={{
      start: pinchStart,
      move: pinchMove,
      end: () => hourPref.set(phoneHour),
      disabled: held !== null,
    }}
  >
    <div class="canvas">
      <div class="gutter">
        {#each hours as h (h)}
          <div class="hour"><span class="hourlabel">{h === 0 ? '' : hourLabel(h)}</span></div>
        {/each}
      </div>

      <div
        class="days"
        bind:this={daysBox}
        use:holdDrag={{
          lift: liftAt,
          move: fingerTo,
          drop: fingerDrop,
          cancel: fingerCancel,
          hold: true,
          scrolls: () => body,
        }}
      >
        {#each days as iso (iso)}
          {@const draft = draftOn(iso)}
          {@const pending = pendingOn(iso)}
          {@const lay = layout(iso)}
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div
            class="col"
            data-day={iso}
            class:today={iso === currentDay}
            onpointerdown={(e) => onColumnPointerDown(e, iso)}
            onpointermove={(e) => onColumnPointerMove(e, iso)}
            oncontextmenu={(e) =>
              menu.show(e, timeMenu(iso, snap(minutesAt(e.currentTarget, e.clientY))))}
            ondragover={(e) => onDragOver(e, iso)}
            ondragleave={() => (dropAt = null)}
            ondrop={(e) => onDrop(e, iso)}
          >
            {#each hours as h (h)}<div class="rule" style="top: {h * HOUR}px"></div>{/each}

            {#each lay.placed as p (p.slot.key)}
              {#if p.slot.proposal}
                <!-- A dream's plan: outlined rather than filled, and drawn through the shared
                     ghost shell rather than the ordinary slot, so accept and
                     decline are the same two buttons every ghost in the app
                     offers. Still positioned exactly like a real block, and
                     still draggable to a new time -- see `onSlotPointerDown`. -->
                <div
                  class="slotwrap"
                  class:held={held?.key === p.slot.key}
                  class:source={held?.key === p.slot.key && isDragging(p.slot)}
                  data-slot={p.slot.key}
                  style="top: {p.top}px; height: {p.height}px; left: {p.left}; width: {p.width}"
                  onpointerdown={(e) => onSlotPointerDown(e, p, iso)}
                  oncontextmenu={(e) => onSlotContextMenu(e, p.slot)}
                >
                  <ProposalGhost
                    proposal={p.slot.proposal}
                    compact
                    color={p.slot.color}
                    onopen={() => calendar.selectProposal(p.slot.proposal!)}
                  >
                    <span class="slottitle">{p.slot.title}</span>
                    <span class="slottime">{clockOf(p.slot.start)}</span>
                  </ProposalGhost>
                </div>
              {:else}
                {@const picked = p.slot.block
                  ? calendar.selection?.kind === 'block' &&
                    calendar.selection.id === p.slot.block.id
                  : calendar.selection?.kind === 'event' &&
                    calendar.selection.id === p.slot.event?.id}
                <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
                <div
                  class="slot {p.slot.kind}"
                  class:cancelled={p.slot.cancelled}
                  class:past={iso < currentDay || (iso === currentDay && p.slot.end <= nowMinutes)}
                  class:free={p.slot.free}
                  class:live={p.slot.live}
                  class:movable={p.slot.movable}
                  class:saving={p.slot.saving}
                  class:tight={p.height < ONE_LINE}
                  class:sel={picked}
                  class:held={held?.key === p.slot.key}
                  class:source={held?.key === p.slot.key && isDragging(p.slot)}
                  data-slot={p.slot.key}
                  style="top: {p.top}px; height: {p.height}px; left: {p.left}; width: {(picked &&
                    p.clear) ||
                    p.width}; --c: {p.slot.color}"
                  title={p.slot.saving
                    ? `Moving it on ${calendar.calendarOf(p.slot.event!.calendarId)?.name ?? 'its calendar'}…`
                    : `${p.slot.title} · ${clockOf(p.slot.start)}`}
                  onpointerdown={(e) => onSlotPointerDown(e, p, iso)}
                  onclick={(e) => onSlotClick(e, p.slot)}
                  oncontextmenu={(e) => onSlotContextMenu(e, p.slot)}
                >
                  {#if p.slot.tracker}
                    <!-- A tracked span is usually short -- 30 minutes is 23px --
                         so it says everything on one line, with the tracker's
                         own mark instead of a start time. The pips on the rail
                         beside it are the same glyph, which is what ties the two
                         halves of this layer together. -->
                    <span class="slotline">
                      <TrackerIcon
                        name={p.slot.tracker.icon}
                        color={p.slot.color}
                        size={12}
                        tile={false}
                      />
                      <span class="slottitle">{p.slot.title} · {p.slot.subtitle}</span>
                    </span>
                  {:else if p.height < TWO_LINES}
                    <!-- Too short for two lines, so the title alone: where the
                         box sits on the grid already says when. -->
                    <span class="oneline">
                      <span class="slottitle">{p.slot.title}</span>
                    </span>
                  {:else}
                    <span class="slottitle">{p.slot.title}</span>
                    <span class="slottime">{clockOf(p.slot.start)}</span>
                    {#if p.height > 42 && p.slot.subtitle}
                      <span class="slotsub">{p.slot.subtitle}</span>
                    {/if}
                  {/if}
                  {#if p.slot.block?.kind === 'planned' && iso === currentDay && p.height >= TWO_LINES}
                    {@const start = blockStart(p.slot.block)}
                    <!-- The press stays here: on the block it would begin a drag. -->
                    <button
                      class="play"
                      aria-label={start.label}
                      onpointerdown={(e) => e.stopPropagation()}
                      onclick={(e) => {
                        e.stopPropagation()
                        start.run()
                      }}
                    >
                      <Icon name="play" size={11} />
                    </button>
                  {/if}
                  {#if p.slot.movable}<span class="handle"></span>{/if}
                </div>
              {/if}
            {/each}

            {#each lay.more as m (m.key)}
              <button
                class="more"
                style="top: {m.top}px"
                aria-label="{m.count} more at this time. Open the day to see them all."
                onpointerdown={(e) => e.stopPropagation()}
                onclick={() => {
                  calendar.view = 'day'
                  calendar.goto(iso)
                }}>+{m.count}</button
              >
            {/each}

            <!-- Tracked moments, on a rail down the left of the column.
                 Deliberately not slots: a dose has no length, and giving it
                 one would put a rectangle on the grid that claims fifteen
                 minutes nobody spent. The rail is 14px, which is enough for a
                 mark and not enough to compete with the day. -->
            {#each calendar.marksOn(iso) as mark (mark.key)}
              <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
              <span
                class="mark"
                style="top: {((mark.minute ?? 0) / 60) * HOUR}px; --c: {mark.tracker.color}"
                title="{mark.label} · {clockOf(mark.minute ?? 0)}"
                onclick={(e) => {
                  if (phone.on) menu.show(e, readingMenu(mark.reading, mark.tracker))
                }}
                oncontextmenu={(e) => menu.show(e, readingMenu(mark.reading, mark.tracker))}
              >
                <TrackerIcon
                  name={mark.tracker.icon}
                  color={mark.tracker.color}
                  size={14}
                  tile={false}
                />
              </span>
            {/each}

            {#if pending}
              <!-- The new event, before Save. Its own pointer handler, so a
                   press on it moves it rather than starting another one under
                   it; and its own menu, since the column's would offer to make
                   a second. -->
              <!-- svelte-ignore a11y_no_static_element_interactions -->
              <div
                class="pending"
                class:tight={pending.height < ONE_LINE}
                style="top: {pending.top}px; height: {pending.height}px; --c: {pending.color}"
                title="Not saved yet"
                onpointerdown={(e) => onPendingPointerDown(e, iso, pending)}
                oncontextmenu={(e) => menu.show(e, draftMenu())}
              >
                {#if pending.height < TWO_LINES}
                  <span class="oneline">
                    <span class="slottitle">{pending.title}</span>
                  </span>
                {:else}
                  <span class="slottitle">{pending.title}</span>
                  <span class="slottime">{pending.time}</span>
                {/if}
                <span class="handle"></span>
              </div>
            {/if}

            {#if draft}
              <div
                class="draft"
                style="top: {draft.top}px; height: {draft.height}px; --c: {draft.color}"
              >
                {draft.label}
              </div>
            {/if}

            {#if dropAt?.day === iso}
              <div class="dropline" style="top: {(dropAt.minutes / 60) * HOUR}px"></div>
            {/if}

            {#if iso === currentDay}
              <div class="nowline" style="top: {(nowMinutes / 60) * HOUR}px">
                <span class="nowdot"></span>
              </div>
            {/if}
          </div>
        {/each}
      </div>
    </div>
  </div>
</div>

<style>
  .grid {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    --gutter: 54px;
  }

  /* ── Headings ───────────────────────────────────────────────────────── */

  .head,
  .band {
    display: grid;
    grid-template-columns: var(--gutter) repeat(var(--cols), minmax(0, 1fr));
    flex: none;
  }

  /* One grid for every day: the date under its weekday, the journal's mark
     beside the date, the booked hours at the right edge of the first line. */
  .dayhead {
    display: grid;
    grid-template-columns: auto auto minmax(0, 1fr);
    grid-template-rows: 16px auto;
    align-content: start;
    column-gap: var(--sp-1);
    padding: var(--sp-2) var(--sp-1) var(--sp-1);
    border-left: 1px solid var(--border);
    min-width: 0;
    container-type: inline-size;
  }
  .daylabel {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    grid-column: 1;
    grid-row: 1 / span 2;
    min-width: 0;
    overflow: hidden;
    border-radius: var(--radius-sm);
    padding: 0 var(--sp-1);
  }
  .daylabel:hover {
    background: var(--bg-hover);
  }
  .weekday {
    font-size: var(--text-xs);
    line-height: 16px;
    font-weight: 500;
    color: var(--fg-subtle);
  }
  .daynum {
    height: 28px;
    line-height: 28px;
    font-size: var(--text-md);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    color: var(--fg);
  }
  /* Today is a disc round the date, the one mark of the accent up here. */
  .now .weekday {
    color: var(--fg);
  }
  .now .daynum {
    width: 28px;
    margin-left: -4px;
    border-radius: 50%;
    background: var(--accent);
    color: var(--fg-on-accent);
    text-align: center;
  }

  .daymeta {
    display: flex;
    justify-content: flex-end;
    grid-column: 3;
    grid-row: 1;
    height: 16px;
    min-width: 0;
  }
  .wrote {
    display: flex;
    align-self: center;
    grid-column: 2;
    grid-row: 2;
    color: var(--fg-subtle);
  }
  .tally {
    white-space: nowrap;
    font-size: var(--text-2xs);
    font-variant-numeric: tabular-nums;
    color: var(--fg-subtle);
  }
  /* About sixty pixels a day, with the assistant's rail open on a laptop:
     there is no room beside the weekday, so the hours go under the date. */
  @container (max-width: 84px) {
    .daymeta {
      grid-column: 1 / -1;
      grid-row: 3;
      justify-content: flex-start;
      padding-left: var(--sp-1);
    }
  }
  /* Narrower still, they would run into the next day's. */
  @container (max-width: 56px) {
    .tally {
      display: none;
    }
  }

  /* ── The all-day band ───────────────────────────────────────────────── */

  .band {
    border-bottom: 1px solid var(--border);
    min-height: 30px;
    max-height: 104px;
    overflow-y: auto;
    scrollbar-width: none;
  }
  .bandgutter {
    padding: 6px var(--sp-2) 6px 0;
    text-align: right;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  .bandcell {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 4px 3px;
    border-left: 1px solid var(--border);
    min-width: 0;
  }

  /* The title inside a chip. A chip is a flex row (an icon, then words), and
     `text-overflow` on a flex container never reaches its text -- a long
     title was cut off mid-letter, "Ring the der". The words get a box of
     their own that can shrink and end in an ellipsis. */
  .chip-text {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .chip {
    display: flex;
    flex: none;
    align-items: center;
    gap: 4px;
    height: 20px;
    padding: 0 6px;
    border-radius: var(--radius-xs);
    font-size: var(--text-xs);
    font-weight: 500;
    text-align: left;
    white-space: nowrap;
    overflow: hidden;
    color: var(--fg);
  }
  .chip :global(svg) {
    flex: none;
    color: var(--c);
  }
  /* An all-day event: a light fill of its calendar's colour and the bar. */
  .chip.event {
    padding-left: 8px;
    background: color-mix(in oklab, var(--c) 15%, var(--stage));
    box-shadow: inset 3px 0 0 var(--c);
  }
  .chip.event:hover {
    background: color-mix(in oklab, var(--c) 22%, var(--stage));
  }
  /* A task on the band is a deadline, not a booking: a ring and words, with
     no fill, so it does not read as time that has been set aside. */
  .chip.task:hover {
    background: var(--bg-hover);
  }
  .chip.done,
  .chip.event.cancelled {
    color: var(--fg-subtle);
    text-decoration: line-through;
  }
  .chip.event.cancelled {
    background: none;
  }
  .chip.event.movable {
    cursor: grab;
  }
  /* The day an all-day event is being dragged over. */
  .bandcell.droptarget {
    background: var(--bg-active);
  }
  /* A reading with no time of day. Not a button: there is nothing to open,
     and it is edited on the day's entry where the tracker is named. A finger's
     tap shows its menu. */
  .chip.reading {
    cursor: default;
  }

  /* ── The grid ───────────────────────────────────────────────────────── */

  .body {
    flex: 1;
    min-height: 0;
  }
  .canvas {
    position: relative;
    display: grid;
    grid-template-columns: var(--gutter) repeat(var(--cols), minmax(0, 1fr));
    height: var(--day-h);
  }

  .gutter {
    position: relative;
  }
  /* A box of their own only on a phone, where a swipe moves them. */
  .days {
    display: contents;
  }
  .hour {
    height: var(--hour);
    position: relative;
  }
  .hourlabel {
    position: absolute;
    top: -7px;
    right: var(--sp-2);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
    color: var(--fg-subtle);
  }

  .col {
    position: relative;
    border-left: 1px solid var(--border);
    min-width: 0;
    touch-action: none;
  }
  .rule {
    position: absolute;
    left: 0;
    right: 0;
    height: 1px;
    background: var(--border);
    opacity: 0.65;
    pointer-events: none;
  }

  /* ── Blocks and events ──────────────────────────────────────────────── */

  /* A light fill of its colour with the bar down the left, words in the text
     colours, and a ring of the page to tell neighbours apart. A line that
     does not fit wraps into a column outside the box, so it is left out whole
     rather than cut through. */
  .slot,
  .pending {
    position: absolute;
    z-index: 1;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    flex-wrap: wrap;
    align-content: flex-start;
    column-gap: var(--sp-4);
    padding: 2px 4px 2px 7px;
    border-radius: var(--radius-sm);
    font-size: var(--text-xs);
    line-height: 15px;
    color: var(--fg);
    container-type: inline-size;
  }
  .slot > span,
  .pending > span {
    flex: none;
    width: 100%;
    min-width: 0;
  }
  .slot {
    --bar: var(--c);
    --fill: 14%;
    background: color-mix(in oklab, var(--c) var(--fill), var(--stage));
    box-shadow: inset 3px 0 0 var(--bar);
    outline: 1px solid var(--stage);
    cursor: pointer;
  }
  .slot.sel {
    outline: 2px solid var(--c);
    z-index: 4;
  }
  .play {
    position: absolute;
    top: 4px;
    right: 4px;
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: var(--radius-pill);
    background: var(--stage);
    color: var(--fg);
  }
  .play:hover {
    background: var(--bg-hover);
  }
  @container (min-width: 91px) {
    .slot:has(> .play) > .slottitle {
      width: calc(100% - 28px);
    }
  }
  /* Room for the title first. */
  @container (max-width: 90px) {
    .play {
      display: none;
    }
  }

  /* What a crowded week column folds away. Sits on the right edge, over the
     last lane, so it reads as part of the cluster it stands for. */
  .more {
    position: absolute;
    right: 2px;
    z-index: 5;
    height: 16px;
    padding: 0 6px;
    border-radius: var(--radius-pill);
    background: color-mix(in oklab, var(--fg) 9%, var(--stage));
    color: var(--fg);
    font-size: var(--text-xs);
    font-weight: 600;
    line-height: 16px;
    font-variant-numeric: tabular-nums;
    cursor: pointer;
  }
  .more:hover {
    background: color-mix(in oklab, var(--fg) 16%, var(--stage));
  }

  /* A ghost's own shell fills the same rectangle a real block would. */
  .slotwrap {
    position: absolute;
    z-index: 1;
    overflow: hidden;
    cursor: grab;
    container-type: inline-size;
  }
  /* A later start is laid over an earlier one, so a suggestion covers what
     is under it and keeps a line of the page round itself. */
  .slotwrap {
    border-radius: var(--radius-sm);
    background: var(--stage);
    outline: 1px solid var(--stage);
  }
  .slotwrap :global(.ghost) {
    height: 100%;
    box-sizing: border-box;
  }

  .slottime {
    font-variant-numeric: tabular-nums;
    font-size: var(--text-2xs);
    font-weight: 400;
    color: var(--fg-muted);
    white-space: nowrap;
  }
  .slottitle {
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  /* The one-line form: the title alone. */
  .oneline {
    height: 15px;
    overflow: hidden;
  }
  .oneline .slottitle {
    display: block;
  }
  /* A narrow lane says the title only, cut off without an ellipsis, and the
     narrowest is just its bar and fill. The widths are of what is inside the
     padding. */
  @container (max-width: 53px) {
    .slottime,
    .slotsub {
      display: none;
    }
    .slottitle {
      text-overflow: clip;
    }
  }
  @container (max-width: 17px) {
    .slottitle,
    .slotline {
      display: none;
    }
  }
  /* Fifteen minutes is less than a line of type and its padding, so the
     padding goes and the box is let grow to hold the line. */
  .slot.tight,
  .pending.tight {
    min-height: 14px;
    padding-block: 0;
    justify-content: center;
  }
  .tight .oneline {
    height: 14px;
  }
  .tight .slottitle {
    font-size: var(--text-2xs);
    line-height: 14px;
  }

  .slotline {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }

  .slotsub {
    font-size: var(--text-2xs);
    color: var(--fg-muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* A tracked length of time: the lightest thing on the grid. It is *your
     body's* record rather than your calendar's -- it was never booked,
     nothing clashes with it, and it must not read as an appointment. Hence a
     faint wash and no bar. */
  .slot.reading {
    --fill: 9%;
    box-shadow: none;
    cursor: default;
  }

  /* A tracked moment. Sits on the left edge, over the rules and the slots'
     edge, so a dose at 08:00 is legible beside the meeting it happened during
     rather than hidden behind it. */
  .mark {
    position: absolute;
    left: 1px;
    z-index: 2;
    display: grid;
    place-items: center;
    width: 16px;
    height: 16px;
    margin-top: -8px;
    border-radius: var(--radius-pill);
    /* A thin glyph: the raw tracker colour is too dark on a dark theme. */
    color: color-mix(in oklab, var(--c) 70%, var(--fg));
    background: var(--stage);
    /* Still not a button -- there is nothing to open, and a pointerdown on
       one falls through to the column and starts a drag exactly as it did
       when this was `none`. What it buys is the two things a mark had no way
       to offer: its own tooltip, and a right-click. */
    pointer-events: auto;
  }

  /* Your own time: a little stronger than a calendar's, so the two hours you
     set aside for yourself are not drowned out by a busy work calendar. */
  .slot.block {
    --fill: 18%;
    cursor: grab;
  }
  .slot.event {
    --fill: 12%;
  }
  /* Behind you: the same colours at lower strength, the words as readable. */
  .slot.past {
    --fill: 8%;
    --bar: color-mix(in oklab, var(--c) 55%, var(--stage));
  }
  /* Shown as free: an outline, no fill. */
  .slot.event.free {
    background: var(--stage);
    box-shadow: inset 0 0 0 1px color-mix(in oklab, var(--c) 50%, transparent);
  }
  /* One on a calendar this vault can write to, which moves like a block. */
  .slot.event.movable {
    cursor: grab;
  }
  /* Dropped, and its server not yet told: drawn where it is going, faded
     until it is there. A block never needs this -- it is saved here. */
  .slot.saving,
  .chip.saving {
    opacity: 0.6;
    cursor: progress;
  }
  .slot.cancelled {
    background: var(--stage);
    box-shadow: inset 0 0 0 1px var(--border);
    color: var(--fg-subtle);
  }
  .slot.cancelled .slottitle {
    text-decoration: line-through;
  }

  /* The one being timed right now: ringed, so it is findable in a full week
     without being a flashing light. Still, not breathing: a ring that
     pulsed repainted the window sixty times a second for as long as a timer
     ran with the calendar open, which can be all day. */
  .slot.live {
    outline: 1.5px solid color-mix(in oklab, var(--c) 55%, transparent);
    cursor: default;
  }

  /* In a finger's hand: raised, and faint once it has been moved, where the
     draft says where it is going. */
  .slot.held {
    box-shadow:
      inset 3px 0 0 var(--bar),
      var(--shadow-lg);
    z-index: 4;
  }
  .slotwrap.held {
    box-shadow: var(--shadow-lg);
  }
  .slot.source,
  .slotwrap.source {
    opacity: 0.35;
  }

  /* The bottom few pixels resize instead of moving. */
  .handle {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 7px;
    cursor: ns-resize;
  }

  .draft {
    position: absolute;
    left: 0;
    right: 2px;
    display: flex;
    align-items: flex-start;
    padding: 3px 6px;
    border-radius: var(--radius-sm);
    background: color-mix(in oklab, var(--c, var(--accent)) 16%, var(--stage));
    border: 1px solid var(--c, var(--accent));
    color: var(--fg);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
    font-weight: 500;
    pointer-events: none;
    z-index: 5;
  }

  /* A new event, not saved yet: outlined all the way round in the colour of
     the calendar it is bound for, and raised over the column. It is the one
     thing on the grid being edited. */
  .pending {
    left: 0;
    right: 2px;
    z-index: 5;
    border: 1.5px solid var(--c);
    background: color-mix(in oklab, var(--c) 14%, var(--stage));
    box-shadow: var(--shadow);
    cursor: grab;
  }

  /* The same, for an all-day one in the band. */
  .chip.pendingchip {
    border: 1px solid var(--c);
    cursor: default;
  }

  /* Where a dragged task would land. */
  .dropline {
    position: absolute;
    left: 0;
    right: 0;
    height: 2px;
    background: var(--accent);
    border-radius: 2px;
    pointer-events: none;
    z-index: 5;
  }

  /* Drawn under the blocks, so it never runs through a title; its dot is at
     the column's edge, over them. No `z-index` here, or the dot could not
     climb out. */
  .nowline {
    position: absolute;
    left: 0;
    right: 0;
    height: 1.5px;
    background: var(--accent);
    pointer-events: none;
  }
  .nowdot {
    position: absolute;
    left: -3.5px;
    top: -2.75px;
    z-index: 2;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--accent);
  }

  /* ── On a phone ──────────────────────────────────────────────────────── */

  /* One day, the whole width. The page's heading already says which day, and
     the day's tally is in the line under it, so the day's own heading is a
     row of the screen spent saying it again. */
  :global([data-phone]) .grid {
    --gutter: 50px;
  }
  :global([data-phone]) .hourlabel {
    right: var(--sp-1);
    white-space: nowrap;
  }
  :global([data-phone]) .head {
    display: none;
  }

  :global([data-phone]) .days {
    display: grid;
    grid-column: 2 / -1;
    grid-template-columns: repeat(var(--cols), minmax(0, 1fr));
    min-width: 0;
  }
  /* The days slide under the hours when swiped. The last few pixels are left
     clear for the now line's dot. */
  :global([data-phone]) .gutter {
    z-index: 6;
    background: linear-gradient(to left, transparent 4px, var(--stage) 4px);
  }

  /* A finger scrolls the grid. Without this the column keeps the desktop's
     `none`, and a swipe that starts on it -- all of the grid is column --
     cannot scroll at all. */
  :global([data-phone]) .col {
    touch-action: pan-y;
    -webkit-touch-callout: none;
    -webkit-user-select: none;
    user-select: none;
  }
  :global([data-phone]) .handle {
    display: none;
  }
  /* The last hours clear of the assistant's button, which sits over this
     corner. */
  :global([data-phone]) .body {
    padding-bottom: var(--fab-clear);
  }

  :global([data-phone]) .slot {
    font-size: var(--text-sm);
    padding-inline: 9px 6px;
  }
  :global([data-phone]) .slot:active {
    --fill: 24%;
  }
  /* A finger's worth to press, round the same small circle. */
  :global([data-phone]) .play::after {
    content: '';
    position: absolute;
    inset: -4px -4px -12px -12px;
  }
  :global([data-phone]) .mark::after {
    content: '';
    position: absolute;
    inset: -12px;
  }
  :global([data-phone]) .slottime,
  :global([data-phone]) .slotsub,
  :global([data-phone]) .tight .slottitle {
    font-size: var(--text-sm);
  }

  /* Things due and all-day events, a row each and tall enough to tap. The
     band holds a few before it scrolls. */
  :global([data-phone]) .band {
    max-height: 148px;
  }
  :global([data-phone]) .bandcell {
    gap: 4px;
    padding: 6px var(--sp-2);
  }
  :global([data-phone]) .bandgutter {
    padding: 10px var(--sp-1) 6px 0;
    white-space: nowrap;
  }
  :global([data-phone]) .chip {
    min-height: 32px;
    padding: 0 var(--sp-3);
    font-size: var(--text-sm);
    border-radius: var(--radius-sm);
  }
</style>

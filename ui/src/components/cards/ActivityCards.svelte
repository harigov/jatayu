<script lang="ts">
  // What a window of mail and meetings was counted into: who, how much, and
  // where the hours went.

  import { formatMinutes, plural, relativeTime } from '../../lib/format'
  import { overview } from '../../lib/overview/overview.svelte'
  import { app } from '../../lib/state.svelte'
  import { mail as mailStore } from '../../lib/mail/mail.svelte'
  import {
    MAIL_KINDS,
    columnUnit,
    columns,
    inTouch,
    machineTag,
    touchpoints,
  } from '../../lib/overview/insights'
  import { localeWeekStart, startOfDay } from '../../lib/time'
  import type { Widget } from '../../lib/boards/dashboard'
  import ColumnChart from '../ui/ColumnChart.svelte'
  import RankTable from '../ui/RankTable.svelte'
  import ShareBar from '../ui/ShareBar.svelte'
  import StatTile from '../ui/StatTile.svelte'
  import { rowsInRank } from '../../lib/cards/rows'
  import { calendarOf } from '../../lib/cards/calendars'
  import { shownColor } from '../../lib/ui/shown-color'
  import { handedOver } from '../../lib/shell/handed-over'

  const { widget }: { widget: Widget } = $props()

  const weekStart = localeWeekStart()

  // ── Mail, meetings and people ────────────────────────────────────────
  //
  // Counted in Rust, one read per distinct window on the page; each card
  // picks out its own window's answer. Null until it lands, or where the
  // vault has no mail or no calendar to count.

  const mailNow = $derived(widget.days !== null ? (overview.mail[widget.days] ?? null) : null)

  const meetNow = $derived(widget.days !== null ? (overview.meetings[widget.days] ?? null) : null)

  /** Rows a ranked card draws: a short list half-width, a longer one across. */
  const rankRows = $derived(rowsInRank(widget.size))

  const inWindow = $derived(`in the last ${widget.days ?? 30} days`)

  /** What a mail card says while it has nothing to draw. */
  const mailWaiting = $derived(
    !app.supportsMail
      ? 'Mail isn’t available on this device.'
      : overview.loading
        ? 'Counting the mail…'
        : 'No mail counted yet.',
  )

  const meetWaiting = $derived(
    !app.supportsCalendar
      ? 'The calendar isn’t available on this device.'
      : overview.loading
        ? 'Counting the calendar…'
        : 'No meetings counted yet.',
  )

  /** Open the mail app on a search. Where a sender's row leads. */
  async function searchMail(query: string) {
    if (handedOver('mail', `search:${query}`)) return
    if (!(await app.goTo('mail'))) return
    mailStore.setSearchQuery(query)
  }

  const senderRows = $derived(
    (mailNow?.senders ?? []).map((s) => ({
      id: s.email,
      name: s.name || s.email,
      detail: s.name ? s.email : undefined,
      tag: machineTag(s.category),
      value: s.messages,
      cells: [s.messages.toLocaleString(), s.unread > 0 ? s.unread.toLocaleString() : '—'],
      onpick: () => void searchMail(`from:${s.email}`),
      pickLabel: `Show mail from ${s.name || s.email}`,
    })),
  )

  const writeToRows = $derived(
    (mailNow?.correspondents ?? [])
      .filter((c) => c.sent > 0)
      .sort((a, b) => b.sent - a.sent || b.received - a.received)
      .map((c) => ({
        id: c.email,
        name: c.name || c.email,
        detail: `Last mail ${relativeTime(c.last)}`,
        value: c.sent,
        cells: [c.sent.toLocaleString(), c.received > 0 ? c.received.toLocaleString() : '—'],
        onpick: () => void searchMail(`to:${c.email}`),
        pickLabel: `Show mail to ${c.name || c.email}`,
      })),
  )

  const eventRows = $derived(
    (meetNow?.titles ?? []).map((t, i) => {
      const cal = calendarOf(t.calendarId)
      return {
        id: `${i}:${t.title}`,
        name: t.title || 'Untitled event',
        detail:
          t.events > 1
            ? `${formatMinutes(t.minutes / t.events)} each${cal ? ` · ${cal.name}` : ''}`
            : cal?.name,
        dot: cal ? shownColor(cal.color) : undefined,
        value: t.minutes,
        cells: [formatMinutes(t.minutes), t.events.toLocaleString()],
      }
    }),
  )

  const meetWithRows = $derived(
    (meetNow?.people ?? []).map((p) => ({
      id: p.email ?? `name:${p.name}`,
      name: p.name,
      detail: p.email && p.email !== p.name ? p.email : undefined,
      value: p.minutes,
      cells: [formatMinutes(p.minutes), p.meetings.toLocaleString()],
      onpick: p.email ? () => void searchMail(`from:${p.email} OR to:${p.email}`) : undefined,
      pickLabel: `Show mail with ${p.name}`,
    })),
  )

  const inTouchRows = $derived(
    inTouch(mailNow, meetNow).map((p) => ({
      id: p.key,
      name: p.name,
      detail:
        p.received + p.sent > 0
          ? `${p.received.toLocaleString()} from them · ${p.sent.toLocaleString()} from you`
          : (p.email ?? undefined),
      value: touchpoints(p),
      cells: [
        p.received + p.sent > 0 ? (p.received + p.sent).toLocaleString() : '—',
        p.meetings > 0 ? p.meetings.toLocaleString() : '—',
        p.minutes > 0 ? formatMinutes(p.minutes) : '—',
      ],
      onpick: p.email ? () => void searchMail(`from:${p.email} OR to:${p.email}`) : undefined,
      pickLabel: `Show mail with ${p.name}`,
    })),
  )

  const kindSlices = $derived(
    MAIL_KINDS.map((k) => {
      const messages = mailNow?.categories.find((c) => c.category === k.key)?.messages ?? 0
      return {
        id: k.key ?? 'unsorted',
        name: k.label,
        color: shownColor(k.color),
        value: messages,
        label: plural(messages, 'message'),
      }
    }),
  )

  const mailColumns = $derived(
    columns(mailNow?.days ?? [], (d) => d.received, weekStart).map((c) => ({
      ...c,
      label: plural(c.value, 'message'),
    })),
  )

  /**
   * Hours on the chart, so its scale reads "6.25 hours at most" rather than
   * 375. Two places, so the scale and the "6h 15m" over the column agree.
   */
  const meetingColumns = $derived(
    columns(meetNow?.days ?? [], (d) => d.minutes, weekStart).map((c) => ({
      date: c.date,
      value: Math.round((c.value / 60) * 100) / 100,
      label: formatMinutes(c.value),
    })),
  )

  /** "about 6h a week", or for a single week, the day that held the most. */
  const meetingNote = $derived.by(() => {
    if (!meetNow || meetNow.events === 0) return `No meetings ${inWindow}.`
    const days = widget.days ?? 30
    const count = plural(meetNow.events, 'event')
    if (days <= 7) {
      const busiest = meetNow.days.reduce((a, b) => (b.minutes > a.minutes ? b : a))
      const weekday = startOfDay(busiest.date).toLocaleDateString(undefined, { weekday: 'long' })
      return `${count} · busiest ${weekday}, ${formatMinutes(busiest.minutes)}`
    }
    return `${count} · about ${formatMinutes((meetNow.minutes / days) * 7)} a week`
  })
</script>

<!-- ── What takes your calendar time ─────────────────────────────── -->
{#if widget.type === 'topEvents'}
  {#if !meetNow}
    <p class="dim">{meetWaiting}</p>
  {:else}
    <RankTable
      head="Event"
      columns={['Time', 'Count']}
      rows={eventRows}
      limit={rankRows}
      empty="No meetings {inWindow}."
    />
  {/if}
  <!-- ── Time in meetings ──────────────────────────────────────────── -->
{:else if widget.type === 'meetingLoad'}
  {#if !meetNow}
    <p class="dim">{meetWaiting}</p>
  {:else if meetNow.events > 0 && widget.size !== 'small'}
    <div class="lead" data-fill>
      <StatTile value={formatMinutes(meetNow.minutes)} note={meetingNote} />
      <div class="foot">
        <ColumnChart points={meetingColumns} height={110} every={columnUnit(widget.days ?? 30)} />
        <p class="footnote">
          A column a {columnUnit(widget.days ?? 30)}. Busy, timed events on the calendars you show;
          two at once count as one hour.
        </p>
      </div>
    </div>
  {:else}
    <StatTile value={formatMinutes(meetNow.minutes)} note={meetingNote} />
  {/if}
  <!-- ── Who sends you the most ────────────────────────────────────── -->
{:else if widget.type === 'topSenders'}
  {#if !mailNow}
    <p class="dim">{mailWaiting}</p>
  {:else}
    <RankTable
      head="Sender"
      columns={['Messages', 'Unread']}
      rows={senderRows}
      limit={rankRows}
      empty="Nothing arrived {inWindow}."
    />
  {/if}
  <!-- ── Mail coming in ────────────────────────────────────────────── -->
{:else if widget.type === 'mailVolume'}
  {#if !mailNow}
    <p class="dim">{mailWaiting}</p>
  {:else}
    {@const sent = mailNow.sent.toLocaleString()}
    {@const note = `received · ${sent} sent · ${mailNow.unread.toLocaleString()} still unread`}
    {@const value = mailNow.received.toLocaleString()}
    {@const unit = mailNow.received === 1 ? 'message' : 'messages'}
    {#if mailNow.received > 0 && widget.size !== 'small'}
      <div class="lead" data-fill>
        <StatTile {value} {unit} {note} />
        <div class="foot">
          <ColumnChart points={mailColumns} height={110} every={columnUnit(widget.days ?? 30)} />
          <p class="footnote">A column a {columnUnit(widget.days ?? 30)}. Spam is left out.</p>
        </div>
      </div>
    {:else}
      <StatTile {value} {unit} {note} />
    {/if}
  {/if}
  <!-- ── What kind of mail ─────────────────────────────────────────── -->
{:else if widget.type === 'mailKinds'}
  {#if !mailNow}
    <p class="dim">{mailWaiting}</p>
  {:else}
    <ShareBar slices={kindSlices} empty="Nothing arrived {inWindow}." />
  {/if}
  <!-- ── Who you are most in touch with ────────────────────────────── -->
{:else if widget.type === 'inTouch'}
  {#if !mailNow && !meetNow}
    <p class="dim">{app.supportsMail ? mailWaiting : meetWaiting}</p>
  {:else}
    <RankTable
      head="Person"
      columns={['Mail', 'Meetings', 'Time']}
      rows={inTouchRows}
      limit={rankRows}
      empty="No mail or meetings with anybody {inWindow}."
      lead={-1}
    />
    {#if inTouchRows.length > 0}
      <p class="footnote">
        Ranked by messages exchanged plus meetings shared. Newsletters and notifications are left
        out, and so are meetings of more than eight people.
      </p>
    {/if}
  {/if}
  <!-- ── Who you meet with most ────────────────────────────────────── -->
{:else if widget.type === 'meetWith'}
  {#if !meetNow}
    <p class="dim">{meetWaiting}</p>
  {:else}
    <RankTable
      head="Person"
      columns={['Time', 'Meetings']}
      rows={meetWithRows}
      limit={rankRows}
      empty="No meetings with anybody else {inWindow}."
    />
    {#if meetNow.crowded > 0}
      <p class="footnote">
        {plural(meetNow.crowded, 'meeting')} of more than eight people
        {meetNow.crowded === 1 ? 'is' : 'are'} left out.
      </p>
    {/if}
  {/if}
  <!-- ── Who you write to most ─────────────────────────────────────── -->
{:else if widget.type === 'writeTo'}
  {#if !mailNow}
    <p class="dim">{mailWaiting}</p>
  {:else}
    <RankTable
      head="Person"
      columns={['To them', 'From them']}
      rows={writeToRows}
      limit={rankRows}
      empty="You sent nothing {inWindow}."
    />
  {/if}
{/if}

<style>
  /* The total, then its columns at the card's foot. */
  .lead {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    --figure-size: var(--text-3xl);
  }
  /* At the card's foot, and as tall as the card has room for when a longer
     one beside it stretches the row. */
  .foot {
    display: flex;
    flex: 1;
    flex-direction: column;
    justify-content: flex-end;
  }
  .foot > :global(.chart) {
    flex: 1;
    max-height: 300px;
  }
  .foot :global(.plot) {
    flex: 1 0 auto;
  }

  .dim {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }

  .footnote {
    margin: var(--sp-3) 0 0;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    line-height: var(--leading-normal);
  }
</style>

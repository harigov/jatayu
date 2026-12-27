package app.jatayu.phone

import android.annotation.SuppressLint
import android.content.ContentUris
import android.content.Context
import android.database.Cursor
import android.net.Uri
import android.provider.CalendarContract
import android.provider.CalendarContract.Attendees
import android.provider.CalendarContract.Calendars
import android.provider.CalendarContract.Events
import android.provider.CalendarContract.Instances
import android.provider.CalendarContract.Reminders
import android.provider.Settings
import org.json.JSONArray
import org.json.JSONObject
import java.security.MessageDigest
import java.time.Instant
import java.time.ZoneOffset

/**
 * The calendars already on this phone, read through `CalendarContract`:
 * Google, Exchange, whatever syncs to it, and those kept only here. Read
 * only, and nothing is decided here about which are read: the shell asks for
 * one calendar at a time and sends what it gets. The shapes are
 * `jatayu-phone/src/calendars.rs`'s, and an event's is
 * `jatayu_service::phonecal::PhoneEvent`; Calendars.swift answers the same.
 *
 * Everything here throws rather than answer empty when the phone gives
 * nothing to read: an empty list means an empty calendar, and the shell
 * would empty its copy.
 */
class CalendarsReader(private val context: Context) {
  /** A calendar as the phone has it: its row, and what is told of it. */
  private class Found(val row: Long, val json: JSONObject)

  /** One occurrence, before what hangs off its event has been read. */
  private class Occurrence(val event: Long, val begin: Long, val end: Long, val json: JSONObject)

  fun list(): JSONArray {
    val out = JSONArray()
    for (calendar in found()) out.put(calendar.json)
    return out
  }

  @SuppressLint("HardwareIds") // Kept in the person's own vault, to tell two phones apart.
  private fun found(): List<Found> {
    val phone = Settings.Secure.getString(context.contentResolver, Settings.Secure.ANDROID_ID) ?: ""
    val columns = arrayOf(
      Calendars._ID,
      Calendars.CALENDAR_DISPLAY_NAME,
      Calendars.CALENDAR_COLOR,
      Calendars.ACCOUNT_NAME,
      Calendars.ACCOUNT_TYPE,
      Calendars.OWNER_ACCOUNT,
    )
    val out = ArrayList<Found>()
    query(
      Calendars.CONTENT_URI,
      columns,
      // Those the phone keeps the events of; the others would read as empty.
      "${Calendars.SYNC_EVENTS} = 1 OR ${Calendars.ACCOUNT_TYPE} = ?",
      arrayOf(CalendarContract.ACCOUNT_TYPE_LOCAL),
      Calendars._ID,
    ) {
      val row = it.getLong(0)
      val account = it.getString(3) ?: ""
      val type = it.getString(4) ?: ""
      val owner = it.getString(5) ?: ""
      val local = type == CalendarContract.ACCOUNT_TYPE_LOCAL
      val json = JSONObject()
        .put("id", CalendarValues.calendarId(phone, row, type, account, owner))
        .put("name", CalendarValues.clip(it.getString(1)))
        .put("color", if (it.isNull(2)) "" else CalendarValues.color(it.getInt(2)))
        .put("account", if (local) "On this phone" else account)
        .put("kind", CalendarValues.kind(owner))
      out.add(Found(row, json))
    }
    return out
  }

  /** What is on `id` between the two moments, earliest first; null when it is not here. */
  fun events(id: String, fromMs: Long, toMs: Long): JSONArray? {
    val calendar = found().firstOrNull { it.json.getString("id") == id } ?: return null
    val between = Instances.CONTENT_URI.buildUpon()
    ContentUris.appendId(between, fromMs)
    ContentUris.appendId(between, toMs)
    val columns = arrayOf(
      Instances.EVENT_ID,
      Instances.BEGIN,
      Instances.END,
      Instances.TITLE,
      Instances.DESCRIPTION,
      Instances.EVENT_LOCATION,
      Instances.EVENT_TIMEZONE,
      Instances.ALL_DAY,
      Instances.STATUS,
      Instances.AVAILABILITY,
      Instances.SELF_ATTENDEE_STATUS,
      Instances.ORGANIZER,
    )
    val occurrences = ArrayList<Occurrence>()
    val organizers = HashMap<Long, String>()
    query(
      between.build(),
      columns,
      "${Instances.CALENDAR_ID} = ?",
      arrayOf(calendar.row.toString()),
      "${Instances.BEGIN}, ${Instances.EVENT_ID}",
    ) {
      if (occurrences.size >= MAX_EVENTS) return@query
      val event = it.getLong(0)
      val begin = it.getLong(1)
      val end = maxOf(begin, it.getLong(2))
      val allDay = it.getInt(7) != 0
      // A missing status reads as 0, which is "tentative".
      val status = if (it.isNull(8)) "confirmed" else CalendarValues.status(it.getInt(8))
      val free = !it.isNull(9) && it.getInt(9) == Events.AVAILABILITY_FREE
      val declined = !it.isNull(10) && it.getInt(10) == Attendees.ATTENDEE_STATUS_DECLINED
      val json = JSONObject()
        .put("title", CalendarValues.clip(it.getString(3)))
        .put("notes", CalendarValues.clip(it.getString(4)))
        .put("location", CalendarValues.clip(it.getString(5)))
        .put("url", "")
        .put("start", Instant.ofEpochMilli(begin).toString())
        .put("end", Instant.ofEpochMilli(end).toString())
        .put("tz", if (allDay) "" else it.getString(6) ?: "")
        .put("status", status)
        .put("busy", !free && !declined && status != "cancelled")
      if (allDay) {
        val (first, last) = CalendarValues.days(begin, end)
        json.put("allDay", JSONArray().put(first).put(last))
      }
      organizers[event] = CalendarValues.clip(it.getString(11))
      occurrences.add(Occurrence(event, begin, end, json))
    }
    val ids = occurrences.map { it.event }.distinct()
    val uids = uids(ids)
    val guests = guests(ids)
    val alerts = alerts(ids)
    val out = JSONArray()
    for (one in occurrences) {
      val invited = guests[one.event]
      out.put(
        one.json
          .put("uid", uids[one.event] ?: CalendarValues.uid(null, null, null, null, one.event))
          // The phone names its owner as organizer of what they wrote alone.
          .put("organizer", if (invited == null) "" else organizers[one.event] ?: "")
          .put("guests", JSONArray(invited ?: emptyList<JSONObject>()))
          .put("alerts", JSONArray(alerts[one.event] ?: emptyList<Long>())),
      )
    }
    return out
  }

  /** Asked of the events themselves: not every column of theirs is on an occurrence. */
  private fun uids(events: List<Long>): Map<Long, String> {
    val out = HashMap<Long, String>()
    val columns = arrayOf(
      Events._ID,
      Events.UID_2445,
      Events.ORIGINAL_SYNC_ID,
      Events._SYNC_ID,
      Events.ORIGINAL_ID,
    )
    forEvents(Events.CONTENT_URI, columns, Events._ID, events, Events._ID) {
      val event = it.getLong(0)
      val original = if (it.isNull(4)) null else it.getLong(4)
      out[event] =
        CalendarValues.uid(it.getString(1), it.getString(2), it.getString(3), original, event)
    }
    return out
  }

  private fun guests(events: List<Long>): Map<Long, List<JSONObject>> {
    val out = HashMap<Long, ArrayList<JSONObject>>()
    val columns = arrayOf(
      Attendees.EVENT_ID,
      Attendees.ATTENDEE_NAME,
      Attendees.ATTENDEE_EMAIL,
      Attendees.ATTENDEE_STATUS,
      Attendees.ATTENDEE_TYPE,
    )
    forEvents(Attendees.CONTENT_URI, columns, Attendees.EVENT_ID, events, Attendees._ID) {
      // A room is not somebody who is coming.
      if (!it.isNull(4) && it.getInt(4) == Attendees.TYPE_RESOURCE) return@forEvents
      val guest = JSONObject()
        .put("name", CalendarValues.clip(it.getString(1)))
        .put("email", CalendarValues.clip(it.getString(2)))
      val response = if (it.isNull(3)) null else CalendarValues.response(it.getInt(3))
      if (response != null) guest.put("response", response)
      out.getOrPut(it.getLong(0)) { ArrayList() }.add(guest)
    }
    return out
  }

  private fun alerts(events: List<Long>): Map<Long, List<Long>> {
    val out = HashMap<Long, ArrayList<Long>>()
    val columns = arrayOf(Reminders.EVENT_ID, Reminders.MINUTES, Reminders.METHOD)
    forEvents(Reminders.CONTENT_URI, columns, Reminders.EVENT_ID, events, Reminders.MINUTES) {
      val at = CalendarValues.alert(it.getInt(1), it.getInt(2)) ?: return@forEvents
      out.getOrPut(it.getLong(0)) { ArrayList() }.add(at)
    }
    return out
  }

  /** The rows of `uri` whose `key` is one of `events`, a few hundred events at a time. */
  private fun forEvents(
    uri: Uri,
    columns: Array<String>,
    key: String,
    events: List<Long>,
    order: String,
    each: (Cursor) -> Unit,
  ) {
    for (some in events.chunked(CHUNK)) {
      query(
        uri,
        columns,
        "$key IN (${some.joinToString(",") { "?" }})",
        some.map { it.toString() }.toTypedArray(),
        order,
        each,
      )
    }
  }

  private fun query(
    uri: Uri,
    columns: Array<String>,
    selection: String,
    args: Array<String>,
    order: String,
    each: (Cursor) -> Unit,
  ) {
    val cursor = context.contentResolver.query(uri, columns, selection, args, order)
      ?: throw IllegalStateException("the calendar provider answered nothing")
    cursor.use { while (it.moveToNext()) each(it) }
  }

  private companion object {
    /** The most events answered for one calendar, which is what the vault takes. */
    const val MAX_EVENTS = 20_000
    const val CHUNK = 500
  }
}

/** The plain rules for what a calendar holds, apart from the phone so that they can be tested. */
object CalendarValues {
  private const val MAX_TEXT = 8_000

  /**
   * What a calendar is known by from one reading to the next. `phone` is in
   * front because every phone counts its rows from 1; the account is behind,
   * hashed, so that a row used again is not taken for the calendar that had
   * it. The name is left out, so a new one is the same calendar.
   */
  fun calendarId(phone: String, row: Long, type: String, account: String, owner: String): String {
    val hash = MessageDigest.getInstance("SHA-256")
      .digest("$type\n$account\n$owner".toByteArray(Charsets.UTF_8))
    return "$phone:$row:" + hash.take(4).joinToString("") { "%02x".format(it.toInt() and 0xff) }
  }

  fun color(argb: Int): String = "#%06x".format(argb and 0xFFFFFF)

  /** Google's own names for what it makes itself. */
  fun kind(owner: String): String = when {
    "#contacts@" in owner -> "birthdays"
    "#holiday@" in owner || "@import.calendar.google.com" in owner -> "subscribed"
    else -> "own"
  }

  /**
   * The first and last day of an all-day event, which the phone keeps as
   * midnights in UTC with the end after the last day.
   */
  fun days(beginMs: Long, endMs: Long): Pair<String, String> =
    day(beginMs) to day(maxOf(beginMs, endMs - 1))

  private fun day(ms: Long): String =
    Instant.ofEpochMilli(ms).atZone(ZoneOffset.UTC).toLocalDate().toString()

  /** The same for every occurrence of a repeating event, its changed ones included. */
  fun uid(
    uid2445: String?,
    originalSyncId: String?,
    syncId: String?,
    originalId: Long?,
    eventId: Long,
  ): String = listOf(uid2445, originalSyncId, syncId).firstOrNull { !it.isNullOrEmpty() }
    ?: "local-${originalId ?: eventId}"

  fun status(status: Int): String = when (status) {
    Events.STATUS_TENTATIVE -> "tentative"
    Events.STATUS_CANCELED -> "cancelled"
    else -> "confirmed"
  }

  /** Null when the phone does not know. */
  fun response(status: Int): String? = when (status) {
    Attendees.ATTENDEE_STATUS_ACCEPTED -> "accepted"
    Attendees.ATTENDEE_STATUS_DECLINED -> "declined"
    Attendees.ATTENDEE_STATUS_TENTATIVE -> "tentative"
    Attendees.ATTENDEE_STATUS_INVITED -> "needsAction"
    else -> null
  }

  /**
   * When an alert goes off, in seconds from the start; null for one that is
   * mailed or texted, or left to the calendar's default.
   */
  fun alert(minutes: Int, method: Int): Long? =
    if (minutes < 0 || method == Reminders.METHOD_EMAIL || method == Reminders.METHOD_SMS) null
    else -minutes * 60L

  fun clip(text: String?): String {
    if (text == null) return ""
    if (text.codePointCount(0, text.length) <= MAX_TEXT) return text
    return text.substring(0, text.offsetByCodePoints(0, MAX_TEXT))
  }
}

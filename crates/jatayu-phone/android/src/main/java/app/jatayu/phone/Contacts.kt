package app.jatayu.phone

import android.annotation.SuppressLint
import android.content.Context
import android.provider.ContactsContract
import android.provider.ContactsContract.CommonDataKinds.Email
import android.provider.ContactsContract.CommonDataKinds.Event
import android.provider.ContactsContract.CommonDataKinds.Nickname
import android.provider.ContactsContract.CommonDataKinds.Organization
import android.provider.ContactsContract.CommonDataKinds.Phone
import android.provider.ContactsContract.CommonDataKinds.StructuredName
import android.provider.ContactsContract.CommonDataKinds.StructuredPostal
import android.provider.ContactsContract.CommonDataKinds.Website
import android.provider.Settings
import org.json.JSONArray
import org.json.JSONObject
import java.time.DateTimeException
import java.time.LocalDate
import java.time.MonthDay

/**
 * The people in the phone's contacts, read through `ContactsContract`. Read
 * only, and nothing is decided here about what becomes of them: the shell
 * reads them all and sends them on. The shape is `PhoneContact` in
 * docs/plans/phone-contacts.md.
 */
class ContactsReader(private val context: Context) {
  /** What one person's rows add up to. */
  private class Person(val id: String, val name: String) {
    val nicknames = LinkedHashSet<String>()
    val emails = LinkedHashSet<String>()
    val phones = LinkedHashSet<String>()
    var company = ""
    var address = ""
    var url = ""
    var birthday: String? = null
    val dates = LinkedHashSet<Pair<String, String>>()

    fun json(): JSONObject {
      val list = JSONArray()
      for ((label, date) in dates.take(MAX_VALUES)) {
        list.put(JSONObject().put("label", label).put("date", date))
      }
      return JSONObject()
        .put("id", id)
        .put("name", name)
        .put("nicknames", JSONArray(nicknames.take(MAX_VALUES)))
        .put("emails", JSONArray(emails.take(MAX_VALUES)))
        .put("phones", JSONArray(phones.take(MAX_VALUES)))
        .put("company", company)
        .put("address", address)
        .put("url", url)
        .put("birthday", birthday ?: JSONObject.NULL)
        .put("dates", list)
    }
  }

  /**
   * Every person, from one query over all their rows: a query per contact
   * takes minutes on a long address book. Only people, which is to say a
   * contact shown by a person's name or a nickname: a company or a bare
   * number is left out. Throws rather than answer empty when the phone gives
   * nothing to read.
   */
  @SuppressLint("HardwareIds") // Kept in the person's own vault, to tell two phones apart.
  fun read(): JSONArray {
    val kinds = arrayOf(
      StructuredName.CONTENT_ITEM_TYPE,
      Nickname.CONTENT_ITEM_TYPE,
      Email.CONTENT_ITEM_TYPE,
      Phone.CONTENT_ITEM_TYPE,
      Organization.CONTENT_ITEM_TYPE,
      StructuredPostal.CONTENT_ITEM_TYPE,
      Website.CONTENT_ITEM_TYPE,
      Event.CONTENT_ITEM_TYPE,
    )
    val columns = arrayOf(
      ContactsContract.Contacts.LOOKUP_KEY,
      ContactsContract.Contacts.DISPLAY_NAME_PRIMARY,
      ContactsContract.Contacts.DISPLAY_NAME_SOURCE,
      ContactsContract.Data.MIMETYPE,
      ContactsContract.Data.DATA1,
      ContactsContract.Data.DATA2,
      ContactsContract.Data.DATA3,
    )
    val phone = Settings.Secure.getString(context.contentResolver, Settings.Secure.ANDROID_ID) ?: ""
    val people = LinkedHashMap<String, Person>()
    val cursor = context.contentResolver.query(
      ContactsContract.Data.CONTENT_URI,
      columns,
      "${ContactsContract.Data.MIMETYPE} IN (${kinds.joinToString(",") { "?" }})",
      kinds,
      // The primary ones first, so that the one company and address kept are theirs.
      "${ContactsContract.Data.IS_SUPER_PRIMARY} DESC, ${ContactsContract.Data.IS_PRIMARY} DESC",
    ) ?: throw IllegalStateException("the contacts provider answered nothing")
    cursor.use {
      while (it.moveToNext()) {
        val source = it.getInt(2)
        if (source != ContactsContract.DisplayNameSources.STRUCTURED_NAME &&
          source != ContactsContract.DisplayNameSources.NICKNAME
        ) {
          continue
        }
        val id = ContactValues.personId(it.getString(0) ?: continue, phone)
        val name = ContactValues.clip(it.getString(1))
        if (name.isEmpty()) continue
        val person = people[id]
          ?: if (people.size < MAX_CONTACTS) Person(id, name).also { p -> people[id] = p } else continue
        val value = ContactValues.clip(it.getString(4))
        if (value.isEmpty()) continue
        when (it.getString(3)) {
          Nickname.CONTENT_ITEM_TYPE -> person.nicknames.add(value)
          Email.CONTENT_ITEM_TYPE -> person.emails.add(value)
          Phone.CONTENT_ITEM_TYPE -> person.phones.add(value)
          Organization.CONTENT_ITEM_TYPE -> if (person.company.isEmpty()) person.company = value
          StructuredPostal.CONTENT_ITEM_TYPE -> if (person.address.isEmpty()) person.address = value
          Website.CONTENT_ITEM_TYPE -> if (person.url.isEmpty()) person.url = value
          Event.CONTENT_ITEM_TYPE -> {
            val date = ContactValues.day(value) ?: continue
            val type = it.getInt(5)
            if (type == Event.TYPE_BIRTHDAY) {
              if (person.birthday == null) person.birthday = date
            } else {
              person.dates.add(label(type, it.getString(6)) to date)
            }
          }
        }
      }
    }
    val out = JSONArray()
    for (person in people.values) out.put(person.json())
    return out
  }

  private fun label(type: Int, custom: String?): String = when (type) {
    Event.TYPE_ANNIVERSARY -> "Anniversary"
    Event.TYPE_CUSTOM -> ContactValues.clip(custom).ifEmpty { "Other" }
    else -> "Other"
  }

  private companion object {
    const val MAX_CONTACTS = 20_000
    const val MAX_VALUES = 20
  }
}

/** The plain rules for what a contact holds, apart from the phone so that they can be tested. */
object ContactValues {
  private const val MAX_TEXT = 500

  private val WITH_YEAR = Regex("""^(\d{4})-?(\d{2})-?(\d{2})(?:[T ].*)?$""")
  private val NO_YEAR = Regex("""^--(\d{2})-?(\d{2})$""")

  /** The lookup key of a contact kept only on the phone: its number, then its name. */
  private val ONLY_HERE = Regex("""^(\d+r\d+)-[0-9A-Fa-f]*$""")

  /**
   * What a contact is known by from one reading to the next: its lookup key.
   * One kept only on this phone has its name in there, so that a new name
   * would be a new person. That part is left off, and `phone`, which is this
   * phone's own, put in front: another phone counts its contacts from 1 too.
   */
  fun personId(lookupKey: String, phone: String): String {
    val here = ONLY_HERE.find(lookupKey) ?: return lookupKey
    return "$phone:${here.groupValues[1]}"
  }

  /** Trimmed, and cut by code points, which is how the computer counts. */
  fun clip(text: String?): String {
    val trimmed = text?.trim() ?: return ""
    if (trimmed.codePointCount(0, trimmed.length) <= MAX_TEXT) return trimmed
    return trimmed.substring(0, trimmed.offsetByCodePoints(0, MAX_TEXT))
  }

  /**
   * A date as contacts keep it ("1984-03-09", "--03-09") as "1984-03-09" or
   * "03-09"; null for one that is neither. 1604 is how some sources say there
   * is no year.
   */
  fun day(text: String): String? = try {
    val whole = WITH_YEAR.find(text.trim())
    val part = NO_YEAR.find(text.trim())
    when {
      whole != null -> {
        val (year, month, day) = whole.destructured
        val date = LocalDate.of(year.toInt(), month.toInt(), day.toInt())
        if (date.year == 1604) "$month-$day" else "$year-$month-$day"
      }
      part != null -> {
        val (month, day) = part.destructured
        MonthDay.of(month.toInt(), day.toInt())
        "$month-$day"
      }
      else -> null
    }
  } catch (e: DateTimeException) {
    null
  }
}

# The calendars already on an iPhone

December 24, 2026. People trying the iPhone app asked for this first: their
calendars were on the phone, and setup asked for an address and an app
password to get them again. What comes in and why is in `docs/design.md`; this
is what was decided.

## What was decided

- **Offered first on an iPhone**, in setup (**Use the calendars on this
  iPhone**) and in **Add a calendar** (**This iPhone**). The question from
  iOS comes only after somebody chooses it, because iOS shows it once.
- **Everything starts checked**, except birthdays, which are the contacts', and
  a calendar whose name is in Jatayu already, which would show each event
  twice.
- **Read-only.** EventKit could save events, but a change would then reach the
  vault by a different way than every other calendar's, and only while that
  phone is awake. Somebody who wants to change events adds the account.
- **A calendar is one record like any other**, `CalendarOrigin::Device
{ device, remoteId, account }`. Hiding, coloring, an area and unsubscribing
  are the same. Only refetching is not offered: nothing here can ask the phone.
- **The phone sends; nothing asks it.** Each sync reads what was chosen and
  sends a calendar whole when a digest of its events differs from the last one
  the vault took. Whole, because EventKit has no "what changed since": it says
  that something did, not what.
- **A year back and two forward**, from the first of the month, so a calendar
  nobody touched reads the same tomorrow. EventKit looks at four years at most.
- **One vault or two devices, the same commands.** `phonecal::phone_of` says
  which phone is calling: the device id it was paired with, or `this-phone` for
  the window of a phone that keeps the vault itself. The assistant, the command
  line and a computer's own window are refused.
- **A phone paired again is the same phone.** Its device id is new, but what
  iOS calls a calendar is unique to that phone, so its calendars move to the new
  id rather than being there twice.
- **A calendar that vanished keeps its events.** Its account may only be signed
  out of for the moment. The page says which one is missing. A calendar whose
  id changed (a full sync of an account can do that) is found by its name and
  account, when only one answers to them.
- **An account replaces the copy, when it is surely the same.** When mail and
  calendar are added for the same address later, its calendars can be changed,
  so the phone's copy of the same name is taken away as they arrive. The phone's
  account must be that address; where iOS gives no address, only iCloud and
  Google are matched, by provider, and only when one copy has the name. Every
  Exchange account's calendar is called "Calendar", so there the copy stays:
  seeing events twice is better than losing somebody else's.
- **One calendar refused does not stop the rest**, and the choice counts as
  saved either way. What could not be sent is said, and tried again by every
  sync.
- **A backup of the phone's own vault brought back is sent everything again.**
  It is the same vault in another folder (`copy` in `phone.json`), without what
  came in since the backup, so the digests, the usage cursor and Health's
  reading start over; what was turned on stays on. A computer's vault does not
  say it was restored, so there a calendar is sent again when it next changes.
- **What is chosen is only in `phone.json`**, with the phone's ids and the
  digests, never an event. A new pairing starts it over, since the person chose
  to send them to another computer. The list agrees with the vault's when
  somebody opens it, not on every sync, where it would keep the vault from
  locking itself.
- **A sync does not count as somebody being there**, as with Health:
  `record_phone_events` is `idle`.

## Where it is

| Part                                    | File                                                                                                |
| --------------------------------------- | --------------------------------------------------------------------------------------------------- |
| Reading the phone's store               | `crates/jatayu-phone/ios/Sources/Calendars.swift`, `src/calendars.rs`                               |
| What was chosen, the window, the digest | `crates/jatayu-app/src/phone/calendars.rs`                                                          |
| The page's commands and the sync's step | `crates/jatayu-app/src/phone/calendars_shell.rs`                                                    |
| Filing them in the vault                | `crates/jatayu-service/src/phonecal.rs`                                                             |
| The list to choose from                 | `ui/src/components/calendar/PhoneCalendarList.svelte`, `ui/src/lib/phone/phone-calendars.svelte.ts` |

## Not done

- **Android.** Its calendar provider could be read the same way; the page does
  not offer it.
- **Changing events**, and answering invitations, from here.
- **Sending on a change.** EventKit says when its store changed; the app syncs
  when it comes to the front, every ten minutes and about hourly in the
  background instead.
- Not tried on a real iPhone when written.

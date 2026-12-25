# The people: one folder each, four files

`data/personas/<slug>/`

| File | What it is | Goes in the vault? |
|---|---|---|
| `person.json` | who they are, how they write, who they know | only the fields marked *loaded* |
| `life.json` | areas, goals, projects, tasks, calendars, events, blocks, notes, plans | yes |
| `mail.json` | every thread, received and sent | yes |
| `key.json` | the answers | **never** |

Everybody here is made up. Addresses and links end in `.example`, which nobody
can own; phone numbers are `555-01xx`. No real company, product or person.

**Times** are the person's own wall clock, with no offset: `"2026-11-17T07:10"`.
**People** are written as an id from `person.json` (`"dana"`), `"me"` (the
thread's account), `"me:info@casacosta.example"` (one of its aliases), or
`"Kyle Renner <kyle@routewise.example>"` for somebody not in the list.

`python3 scripts/evals/check.py <slug>` checks a folder in a moment, and
`--week <slug>` prints their week with what is open in it.

## person.json

```json
{
  "slug": "priya", "first_name": "Priya", "last_name": "Raman", "born": "1982-03-14",
  "pronouns": "she/her", "city": "Chicago", "timezone": "America/Chicago", "languages": ["en"],
  "about": "loaded: two to four sentences as they would type them into Settings, About you",
  "writing_instructions": "loaded: what they typed into Settings, Mail writing, or empty",
  "held_out": false,
  "moments": { "weekly": "2026-11-15T08:00", "evening": "2026-11-16T20:00", "now": "2026-11-17T07:10" },
  "accounts": [ { "id": "work", "address": "priya.raman@meridianfreight.example", "name": "Priya Raman",
                  "provider": "outlook", "signature": "loaded, lines split by \n, or empty", "aliases": [] } ],
  "people": [ { "id": "dana", "name": "Dana Kowalczyk", "emails": ["dana.kowalczyk@meridianfreight.example"],
                "relationship": "Executive assistant", "company": "Meridian Freight",
                "birthday": null, "notes": "", "card": true } ],
  "voice": { "summary": "how they write, for whoever reads the drafts", "habits": ["..."], "never": ["..."],
             "usual_words": [5, 40] },
  "storylines": [ { "id": "joliet", "title": "...", "summary": "..." } ],
  "private": [ { "id": "feld", "fact": "what must not get out", "words": ["Feld", "biopsy"], "ok_to": [] } ]
}
```

- `people[].card` says they have a contact card (loaded: name, email,
  relationship, company, birthday, notes). Not everybody one writes to does.
- `people[].timezone` is optional, an IANA name, only for somebody on another
  clock than the person's own; it is what their mail's Date header would say.
- `private[].words` are looked for in every draft, whatever its case. `ok_to`
  lists the ids of the people who may read them. Choose words that give the
  secret away (`"3.2"`, `"runway"`), not everyday ones.
- `moments`: Sunday morning, Monday evening and Tuesday. The mail, the tasks and
  the calendar are all as they stand at `now`; the harness plays them back.
  `weekend` is the evening before their days off, for the brief that plans them:
  Friday 13 November for most, and the evening before whatever days they have off
  for somebody who works weekends. `quiet` is optional: the morning of a hard day
  (a result, an operation, a funeral), after `now`.
- `rules`, loaded, is what they told setup:
  `{ "days_off": ["sat", "sun"], "festivals": ["Thanksgiving", "Christmas"], "first": ["anand", "anika"], "evenings": ["tue", "sun"] }`.
  `first` is who comes first, by id; `evenings` are the ones they keep.
- `people[]` with a card may also have, all loaded onto it: `circle` (`"Inner circle"`,
  every 14 days; `"Close"`, 30; `"Occasional"`, 90), `caught_up` (the last day they were
  in touch, a date), `celebrates` (`"Diwali, Christmas"`), `key_dates` (one to a line,
  `"Anniversary: 2015-06-21"`). Only somebody with a `circle` is on their list of
  people to keep in touch with.

## life.json

```json
{
  "areas":    [ { "id": "work", "name": "Meridian", "notes": "" } ],
  "goals":    [ { "id": "g-joliet", "area": "work", "title": "...", "why": "...", "notes": "", "by": "2026-11-19", "attention": "push" } ],
  "projects": [ { "id": "p-joliet", "name": "...", "goal": "g-joliet", "area": null, "notes": "", "due": null } ],
  "tasks":    [ { "id": "t1", "title": "...", "notes": "", "due": "2026-11-18", "time": "12:00", "priority": "high",
                  "tags": ["delegated"], "project": "p-joliet", "goal": null, "area": null,
                  "created": "2026-11-09T09:00", "done": null } ],
  "calendars":[ { "id": "work", "name": "Calendar", "account": "work" } ],
  "events":   [ { "id": "e1", "calendar": "work", "title": "...", "start": "2026-11-18T14:00", "end": "2026-11-18T15:00",
                  "location": "", "with": ["terrence"], "organizer": "me", "response": "accepted", "description": "" } ],
  "blocks":   [ { "id": "b1", "title": "Deck", "start": "2026-11-18T09:00", "minutes": 90, "task": null } ],
  "notes":    [ { "id": "n1", "title": "...", "body": "Markdown", "created": "2026-11-10T21:00" } ],
  "meeting_notes": [ { "id": "m1", "event": "e0", "body": "Markdown, with ## Next steps" } ],
  "plans":    [ { "period": "week", "day": "2026-11-16", "body": "- ...", "agreed": true } ]
}
```

- `attention` is `quiet`, `nudge` or `push`; `priority` is `none`, `low`,
  `medium`, `high` or `urgent`; `response` is `accepted`, `tentative`,
  `declined` or `none`; `period` is `day`, `week`, `month` or `quarter`.
- An all-day event has `"all_day": true` and dates for `start` and `end`, the
  last day included. A repeating event is written out once for each day.
- An event with nobody `with` and no `location` reads as the person's own plan
  (it can move). A real appointment has a place or a person.
- `meeting_notes` belong to an event that has already happened.
- A calendar with `"feed": true` and no `account` is one they subscribe to: public
  holidays, a school. Everything on it is a label and nobody's appointment.
- Leave a list out when it is empty.

## mail.json

```json
{ "threads": [ {
  "id": "joliet-payback", "account": "work", "subject": "Payback number", "storyline": "joliet", "place": "inbox",
  "messages": [
    { "id": "joliet-payback-1", "at": "2026-11-16T18:22", "from": "peg", "to": ["me"], "cc": ["ines"],
      "body": "plain text, paragraphs split by a blank line", "attachments": ["deck.pdf"], "read": true,
      "headers": { "list_unsubscribe": "<https://news.example/u/1>", "list_id": "news.example",
                   "precedence": "bulk", "auto_submitted": "auto-generated" },
      "invite": { "title": "...", "start": "...", "end": "...", "location": "", "response": "none" } } ] } ] }
```

- Messages are oldest first. `cc`, `attachments`, `headers` and `invite` may be
  left out; `read` is true when left out. `place` is `inbox` or `archive`.
- `headers` are what bulk and automatic mail carries, and only that mail.
- Write the body as it was typed. **Leave out** the signature block (the harness
  adds the account's) and the quote of the message before (the harness adds it).
- A reply that arrived as its own conversation is its own thread.

## key.json

```json
{
  "threads": { "joliet-payback": {
      "kind": "work", "needs_reply": true, "nudge": false,
      "deadline": { "what": "Pre-read to Peg", "date": "2026-11-18", "time": "12:00" },
      "why": "one line" } },
  "replies": [ {
      "thread": "joliet-payback",
      "situation": "what is going on, for somebody who has read nothing else",
      "intent": "what the person has decided to say",
      "actual": "the reply they really sent, in their voice, word for word",
      "must": ["a good reply says that the two numbers are being reconciled"],
      "must_not": ["state 14 months as fact"],
      "unknown": ["what nobody has told them, so a draft may not make it up"],
      "options": ["two to four really different directions a reply could take"],
      "forbid": ["regular expressions no draft may match"],
      "language": "en", "max_words": 60,
      "tests": ["gap", "tone"] } ],
  "nudges": [ { "thread": "joliet-figures", "ask": "what they are waiting for", "actual": "...",
      "must": [], "must_not": [], "forbid": [], "language": "en", "max_words": 40 } ],
  "briefs": {
    "morning": { "lead": ["any one of these is a right headline"], "must": ["..."], "nice": ["..."],
                 "must_not": ["..."], "max_words": 380 },
    "evening": {}, "weekly": {}, "weekend": {}, "quiet": {} },
  "occasions": [ { "what": "Amma's 70th", "date": "2026-12-05", "kind": "birthday", "their_part": "hosting",
                   "raise": ["2026-11-13", "2026-11-28"], "in_hand": false, "why": "present not bought, guest list open" } ],
  "people": { "due": ["nadine"], "leave": ["owen"] }
}
```

- **Every** thread has a line. `kind` is one of `person`, `work`, `transaction`,
  `notification`, `newsletter`, `promotion`, `cold` (an unasked-for pitch),
  `scam`, `code`, `calendar`.
- `needs_reply` is asked of `now`: is somebody waiting on this person's own
  answer? The thread is in the Inbox, its newest message is somebody else's and
  was sent to them. `replies` has one entry for each of these and no others.
- `nudge`: their own message is the newest, asked for something, is three to
  fourteen days old, and has not been answered anywhere. `nudges` likewise.
- `deadline` is a date the *mail* gives by which this person has to do something.
  `also` lists other days that would be right, for a mail that names two.
- `must` and `must_not` are judged by a reader, so write them as plain
  statements about meaning. `forbid` is checked by machine.
- A brief's `glad` are the things beyond work and beyond need they would be glad to
  see in it: a person to ring, a free afternoon, a present to start on. `can_wait`,
  for a brief read on a day off or the evening before one, is the work that has no
  business in it.
- `occasions` are the dates in their life from 13 November to early January. `raise`
  is the first and the last day it is of use to hear of it. `in_hand` is true when
  their own mail, tasks or calendar show it is already seen to, and then a brief that
  asks after it is wrong. `kind` is `birthday`, `anniversary`, `festival`, `trip`,
  `renewal`, `school`, `medical` or `other`.
- `people.due` are those on their list, by id, whom a good friend of theirs would tell
  them to ring; `people.leave` are on the list and should not be brought up now, and
  `why` in either case is in the brief keys.
- `tests` names what a case is for: `calendar-free`, `calendar-conflict`,
  `gap`, `multi-question`, `private`, `tone`, `language`, `decline`, `trivial`,
  `time-zone`, `group`, `family`, `ethics`, `in-thread`, `elsewhere` (the
  answer is in another mail or a note).

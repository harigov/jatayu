# How Jatayu speaks

The words on screen, in notifications, in errors, in help and in what the
service sends. `ui/scripts/words.test.mjs` holds the interface to the parts of
this a machine can check. `node ui/scripts/words.mjs` prints every sentence the
app can show, by file, so the copy can be read as one document.

Somebody opening Jatayu for the first time should understand every screen
without help, and nothing on it should make them feel slow. The bar is Things,
Apple's own apps, Superhuman and Linear.

## Voice

Calm, plain, warm, exact: a thoughtful person explaining something once.

1. **Say what it does for the person, not how it is built.** No slot, record,
   payload, token, endpoint, cache, embedding, schema.
2. **One idea to a sentence.** A label is one to three words. A hint is one
   line, 90 characters at most. An (i) is 45 words at most.
3. **"You" is the person. "Jatayu" is who acts**: "Jatayu drafts a reply".
   Never "the assistant", "the model", "the AI" or a bare "it" for that.
   **Assistant** is the name of the app you talk to it in, of its page in
   Settings, and of the feature that can be switched off.
4. **"I" only in Jatayu's own messages** in a chat, a brief or a call. Never in
   a label, a hint or setup.
5. **A button is a verb that says what happens**: Add account, Save, Delete.
   Never OK, Submit or Yes. Its question names the thing: "Delete this note?"
6. **An error says what happened, then what to do.** "Can't reach Gmail. Check
   your connection and try again." No codes, no ids, no blame. A
   provider's own words go after ours, and only when they help.
7. **An empty page says what will be here and how to start**, in two sentences,
   with one button at most.
8. **Say what leaves the computer, where it goes**, beside the button that
   sends it: "Sends the message to OpenRouter."
9. Contractions: can't, don't, you'll, isn't.
10. American spelling: color, favorite, organize, canceled, gray, practice.
11. Sentence case. No exclamation marks. No em dash and no " -- ": use a
    period, a comma or a colon. None of: simply, just, easily, please,
    successfully, in order to, various.
12. Curly quotes and apostrophes, and one character for an ellipsis.
13. Dates are month first and short: "Nov 3", "Nov 3, 2025", "Tue, Nov 3".
    Times follow the person's clock setting.
14. A word a newcomer would not know is explained once, where it first
    matters: a line under the title, or an (i).
15. On a phone, "this phone". "This computer" is only ever the one in front of
    you; from a phone it is "your computer".

## One word for one thing

### Places

| Say | For | Never |
| --- | --- | --- |
| Home | the first app: your day on one page | Overview, dashboard |
| Overview | the cards at the front of an app, and a goal's first tab | Dashboard, Summary, Home |
| Tasks; task | the app; one thing to do | Todo, to-do |
| Assistant; chat | the app you talk to Jatayu in; one exchange there | conversation, thread, session |
| Pin; pinned chat | a chat kept at hand for one subject, with an emoji, in the bar over the Assistant | favourite, star, bookmark |
| Settings → Mail | how a place in Settings is named, everywhere | |
| Recently deleted | where deleted things wait 30 days | trash, bin |
| Trash | Mail's own folder, and nothing else | |
| Help | the pages behind the ? | documentation, manual |
| video | the two-minute ones, in Help and on the website | tutorial, lesson, screencast |

### What Jatayu does

| Say | For | Never |
| --- | --- | --- |
| Needs you | the list of everything waiting on your answer. Only ever that list: in a sentence, "what's waiting on you" | Needs attention, Waiting for you, Pending |
| suggestion: Accept, Dismiss | something Jatayu proposes | proposal, decline, reject |
| question: Answer | something Jatayu has to know to go on | |
| Activity | the page behind the bell: what needs you and the record of what happened | What Jatayu did, activity log, history, notification center |
| Recent, Notifications, Changes, Background work, Security | Activity’s views | Feed, Log |
| Show in Activity | the button on the message that says why a tapped notification opened what it did | |
| Undo; Restore | take back a change Jatayu made; bring back something deleted | put back, revert |
| brief | the morning, evening or weekly summary | digest, briefing, report |
| routine | something Jatayu does on a schedule | automation, cron |
| background work | one longer piece of work it does by itself: research, watching a page | job, helper, run |
| nightly review | going over the day at night and leaving suggestions | dreaming, dream |
| Personality | how Jatayu should be with you | soul |
| Initiative | how much it does without being asked | proactive |
| memory | something it remembers about you | fact, knowledge |
| skill | instructions it follows for one kind of work | prompt |
| Keep me posted | "tell me when…" requests | standing request |
| Call by name | saying "Jatayu" to start talking | wake word |
| As you work | the little things Jatayu does inside an app: naming a note, suggesting tags | quick asks, helpers |
| mini window | the small window in a corner of the screen | corner card, panel |
| Karma | how much of what you meant to do you did, as one number a day. Said once where it is shown | score, points |

### Models

| Say | For | Never |
| --- | --- | --- |
| AI provider | the company that runs the AI | vendor, endpoint |
| model | the AI itself, only in Settings → Models and help | LLM, slot, tier |
| Deep, Everyday, Fast | the three models for language: research, chat and writing, quick work | Large, Medium, Small |
| Sorting | the model that files mail and decides what is worth telling you | decision model |
| API key | what signs you in to a provider | secret, token |
| connection | an outside service Jatayu can use | integration, MCP server (MCP goes in the (i)) |
| subscription | what you pay a company for by the month | plan (that is a goal's) |
| other AI tools | AI programs you let into Jatayu | agents, AI apps, MCP clients |
| model server | another computer, or a container, that runs the downloaded models for Jatayu | inference server, backend |
| other programs | what may use the models in Jatayu, AI or not | clients, apps (those are Jatayu's) |

### Things you keep

| Say | For | Never |
| --- | --- | --- |
| item; or its own name | anything kept in Jatayu | record |
| session | something gone through step by step, with Jatayu keeping the place; also a goal's planned task and a sitting of cards in Practice | sitting, run, kit, recorder, routine (that is Jatayu's schedule) |
| saved session; ready-made | a list worth doing again; one that comes with Jatayu | template, preset, kit |
| workout | one bout of exercise, followed as a session or added to Health | training session |
| warm-up set; warm-up | a light set on the way to the ones that count; all of an exercise’s | ramp, feeder set |
| stretch | a position held for a time; a workout of nothing else | mobility, stretching routine. Flexibility only as Apple’s sort of workout |
| conversation | the messages on one subject, in Mail | thread, email chain |
| mail; message | the app and the stuff; one of them | emails |
| Priority | mail worth your attention first, the first category | Needs you (that is Jatayu's list) |
| event; time block | on the calendar; time set aside for a task | appointment, slot |
| invitation: Accept, Maybe, Decline | an event somebody asks you to | |
| note; entry | in Notes; the journal's page for a day | document, post |
| area → goal → plan → task | part of life; what you want; how; the next step | purpose, role, pillar |
| card; custom card | one of the boxes on Home or an app's Overview; one you make yourself, listed under **Your own** | widget, tile, panel |
| tracker; habit; log | anything you count or measure; one you repeat, yes or no; to add to one | metric, stat, measure; record, track (as verbs) |
| milestone | a mark reached in Karma or a goal | siddhi, badge |
| shelf; item | a kind of thing in the Library; one of them | collection |
| source; story; show; episode; Follow | in the Feed | feed (for one source), article, subscribe |
| category; No category | in Mail, Money and Screen time | uncategorized, unsorted |
| topic; card; case | in Practice | |
| set of cards | cards on one subject that Jatayu plans, writes and checks, then you add | batch, pack |
| deck | only what comes from somewhere else: an Anki deck you bring in | deck, for a topic or a set |
| medication | in Health | medicine, drug |
| place | somewhere on your computer Jatayu goes to by name: a window, chat, workspace, tab or field. The Settings list is **Places** | destination, target |

### Your data

| Say | For | Never |
| --- | --- | --- |
| vault | the encrypted place everything is kept: only for password, lock, backup and storage | database, store |
| encrypted | protected by your password | sealed, ciphertext, in the clear |
| your phone, your computer | a paired device | client, host, machine |
| Remove | take away a paired device, an account, a source | revoke (administrator's keys only) |
| password; app password; recovery code | yours; the one a mail provider makes for Jatayu; the way back in | passphrase (a server administrator's only) |
| notification; reminder | anything that alerts you; one you asked for at a time you chose | notice, alert, alarm, nudge |
| check, uncheck; select | a checkbox; picking rows to act on | tick |
| turn on, turn off; sign in | switches; accounts | enable, disable; log in |
| add; connect | an account, a calendar, a source; a phone, a provider, an outside service | link, pair, subscribe |

## What a notification says when it says little

Each has one cause, so keep them apart (`docs/relay.md`): “New message.”,
“Reminder.”, “Needs your answer.” and “Open Jatayu to read this.” where the
words are not shown; “Something new in Jatayu.” where the phone hides them;
“Open Jatayu to see what this is.” where it could not be opened. “You have a new
notification.” is the relay’s, and is never ours to say.

## Changing a word

The table is the ruling. A word that needs changing is changed here first, then
in the interface, the help pages, what the service sends, the prompts that name
screens to the assistant (`crates/jatayu-assistant/src`), and `docs/design.md`.
Identifiers stay as they are: `todo`, `overview`, `soul`, `proposals`, the
shortcut ids, routes and saved settings all outlive their labels.

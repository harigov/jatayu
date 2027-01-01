# Design notes, by area

One note per feature: what was asked for, what was decided and why, and often
the contract it was built to. Read the notes for the area you are changing
before you change it.

**A note is true of the day it was written.** Most are built and kept as they
were, so names, paths and Settings pages in them may have moved since. Where a
note and the code disagree, the code is right. How things are now is in
[`../design.md`](../design.md). Many notes open with what went differently from
the plan: read that part first.

**Rules that still hold for every change** are, in short, under "Patterns" in
[`../../AGENTS.md`](../../AGENTS.md), and in full in [adding-things.md](adding-things.md)
(where each kind of thing goes, and the steps to add one), [consistency.md](consistency.md)
(shared parts, tooltips and keys), [words.md](words.md) (what everything is
called and how it is said), [settings.md](settings.md)
(where a setting goes and how it is drawn), [architecture-refactor.md](architecture-refactor.md)
(what a refactor may not change), "Platforms: the convention" in
[architecture-review.md](architecture-review.md), and [../mobile.md](../mobile.md)
(the phone layout).

Adding a note: put it here, say its status and date at the top, and add its
line below. When a later note replaces one, say so on both lines.

## The whole application

| Note                                                               | What it covers                                                                                      |
| ------------------------------------------------------------------ | --------------------------------------------------------------------------------------------------- |
| [architecture-refactor.md](architecture-refactor.md)               | The first pass over the structure, and the rule that a refactor changes no stored byte or wire name |
| [architecture-review.md](architecture-review.md)                   | The second pass, November 2026: what was found and left, and the convention for platform code       |
| [architecture-third-pass.md](architecture-third-pass.md)           | The third pass, December 2026: what was split, what holds it, and what comes next                   |
| [platforms-and-builtin-speech.md](platforms-and-builtin-speech.md) | CI for every platform, and the speech that comes with the system                                    |
| [ux-review.md](ux-review.md)                                       | A product and design review of every app, November 2026                                             |
| [consistency.md](consistency.md)                                   | One way to draw and say things: tooltips, icon buttons, dialogs, words, and what each key means      |
| [design-language.md](design-language.md)                           | How the app looks: one voice of colour, type, surfaces, states, sizes, themes                       |
| [graphics-memory.md](graphics-memory.md)                           | Why the window held a gigabyte of the graphics card, what was changed, and how to measure it        |
| [settings.md](settings.md)                                         | Settings: where each setting goes, which control, how long its words are, how it saves              |
| [screen-and-chrome.md](screen-and-chrome.md)                       | What the assistant knows is on screen; folding sidebars; the one search bar                         |
| [time-sensitive-filing-glance.md](time-sensitive-filing-glance.md) | Time-sensitive tasks, automatic filing, the counts in the top bar                                   |
| [panels-library.md](panels-library.md)                             | One catalogue of cards, and app pages made of them                                                  |
| [layouts-in-vault.md](layouts-in-vault.md)                         | Those pages kept in the vault, and arranged by the assistant                                        |
| [custom-cards.md](custom-cards.md)                                 | Cards of your own in HTML and CSS, on any of those pages, made by hand or by the assistant          |
| [first-run-words-help.md](first-run-words-help.md)                 | The first run, the review of every word, and help                                                   |
| [videos.md](videos.md)                                             | The two-minute videos: which there are, where they are shown, and how one is made                   |
| [words.md](words.md)                                               | How Jatayu speaks: the voice, and one word for each thing. A rule for every change                  |
| [onboarding.md](onboarding.md)                                     | The first setup wizard and the interview. Its flow is replaced by first-run-words-help.md           |
| [trash.md](trash.md)                                               | Recently deleted                                                                                    |
| [templates.md](templates.md)                                       | Templates for the journal, notes and meeting notes                                                  |
| [updates.md](updates.md)                                           | How the desktop app finds and installs its next version                                             |
| [activity.md](activity.md)                                         | Built 28 Dec 2026: the bell and one record of what was done, said and used; notifications that always say something, and a tap that explains itself |
| [within-reach.md](within-reach.md)                                 | Contacts, meals and sessions put where people look, pages centered on a wide screen             |
| [before-announcing.md](before-announcing.md)                       | What changed before announcing, as rules the code keeps: defaults, sealing, sending, the policy     |
| [separate-apps.md](separate-apps.md)                               | Each app started from its own icon and switched to by itself, from one process                        |
| [platform-gaps.md](platform-gaps.md)                               | The same app on every device: what each platform could not do, the shared causes, and what is still missing |

## The assistant

| Note                                       | What it covers                                                                                                       |
| ------------------------------------------ | -------------------------------------------------------------------------------------------------------------------- |
| [assistant.md](assistant.md)               | The assistant living in the service: notes, routines, its own app                                                    |
| [behaviour-change.md](behaviour-change.md) | Coaching and ADHD support. Build from its first section; the rest is research                                        |
| [growth.md](growth.md)                     | Feedback: the assistant as mentor                                                                                    |
| [understanding.md](understanding.md)       | Memory by topic, and judgments with their evidence. Its driven goals became [goals-and-plans.md](goals-and-plans.md) |
| [dreaming.md](dreaming.md)                 | Thinking overnight: proposals and inferred memory                                                                    |
| [doing-not-asking.md](doing-not-asking.md) | Scheduling and moving a person's own time without asking, then saying so; question cards that can be read            |
| [learned-prompts.md](learned-prompts.md)   | Built 26 Dec 2026: prompts that learn from what the person keeps, changes or dismisses, told in the next brief before they count, and undone by asking |
| [jobs.md](jobs.md)                         | Long work in the background                                                                                          |
| [watches.md](watches.md)                   | Work that sleeps and wakes, projects, and updates on both                                                            |
| [briefs.md](briefs.md)                     | The morning, evening and weekly briefs                                                                               |
| [whole-life-briefs.md](whole-life-briefs.md) | How a brief is chosen and worded: one list for work and home, kinds of day, house rules, and lines held to the facts |
| [notices.md](notices.md)                   | One way for Jatayu to reach a person, on any device                                                                  |
| [reminders.md](reminders.md)               | Reminders on tasks, and tasks the assistant gives itself                                                             |
| [prompt-review.md](prompt-review.md)       | The house rules for prompts, and why. Each area's detail is in [prompt-review/](prompt-review/)                      |
| [evals.md](evals.md)                       | Twelve made-up people with mail, calendars and answer keys; how drafts and briefs are scored; three rounds of fixes  |
| [replies-ahead.md](replies-ahead.md)       | Suggested replies written when mail comes, with your notes, and on the reader's clock                                |
| [pictures.md](pictures.md)                 | Pictures sent to the assistant                                                                                       |
| [making-pictures.md](making-pictures.md)   | Pictures it makes                                                                                                    |
| [links-in-chat.md](links-in-chat.md)       | Links and videos it shows in a conversation, videos linked in what you write, and the page a video plays in          |
| [pinned-chats.md](pinned-chats.md)         | Chats pinned for one subject with an emoji, the row of them over the Assistant, and the one chat Jatayu writes in a week |
| [deleting-chats.md](deleting-chats.md)     | Deleting the open chat, and picking many in the list to delete at once                                               |
| [making-documents.md](making-documents.md) | Documents, slides and spreadsheets it makes and changes                                                              |
| [desk.md](desk.md)                         | Acting on this computer: opening, searching, media, volume                                                           |
| [screen.md](screen.md)                     | Seeing the screen, and using the mouse and keyboard                                                                  |
| [going-places.md](going-places.md)         | Going to any window, pane or field by name, and learning each application                                           |
| [browser.md](browser.md)                   | A browser of its own for pages that need one                                                                         |
| [pages-that-refuse.md](pages-that-refuse.md) | Sites that turn a program away: a browser nobody sees, then your own                                                 |

## Models, connections and other agents

| Note                                           | What it covers                                                    |
| ---------------------------------------------- | ----------------------------------------------------------------- |
| [models.md](models.md)                         | Large, Medium and Small, and what runs on each                    |
| [quick-model.md](quick-model.md)               | The first small model. Replaced in part by [models.md](models.md) |
| [connections.md](connections.md)               | Jatayu using other services, as an MCP client                     |
| [mcp.md](mcp.md)                               | Other agents using Jatayu, through its MCP server                 |
| [mcp-protocol-notes.md](mcp-protocol-notes.md) | Reference for the MCP revision of 2026-07-28                      |
| [model-server.md](model-server.md)            | The models in a library, run by the app or by a server other programs can use |

## Voice and speech

| Note                                         | What it covers                                                      |
| -------------------------------------------- | ------------------------------------------------------------------- |
| [voice.md](voice.md)                         | Talking to the assistant: hearing, speaking, being interrupted      |
| [voice-reliability.md](voice-reliability.md) | Waking, ending, hearing and typing: four complaints and their fixes |
| [voice-latency.md](voice-latency.md)         | Answering sooner: hearing the end of a turn, tools side by side, speech heard as it is made, and the first second of a dictation kept |
| [wake-word.md](wake-word.md)                 | Calling it by name                                                  |
| [mic-filtering.md](mic-filtering.md)         | Leaving out noise and other people's voices                         |
| [voice-typing.md](voice-typing.md)           | Speaking into any text field                                        |
| [words-as-you-speak.md](words-as-you-speak.md) | Dictated words in the field while they are said; conversations named by the small model |
| [writing-tools.md](writing-tools.md)         | Rewriting selected text in any application                          |
| [listen.md](listen.md)                       | Listening to mail and articles, and writing mail by voice           |
| [speech-sizes.md](speech-sizes.md)           | Small, Medium and Large on this computer: new recognisers, voices that act, graphics cards |

## Mail and accounts

| Note                               | What it covers                                                      |
| ---------------------------------- | ------------------------------------------------------------------- |
| [mail.md](mail.md)                 | The Mail app, accounts, and calendars that sign in                  |
| [mail-sorting.md](mail-sorting.md) | Sorting on a decision model                                         |
| [mail-control.md](mail-control.md) | Later: one category list with settings, the Screener, the mail home |
| [unsubscribe.md](unsubscribe.md)   | Unsubscribing, and mail that is not a newsletter                    |
| [mail-cleanup.md](mail-cleanup.md) | Quick cleanup's filters, spam and blocks, Undo, the noisy senders   |

## Meetings and people

| Note                                 | What it covers                                        |
| ------------------------------------ | ----------------------------------------------------- |
| [meeting-notes.md](meeting-notes.md) | Recording a call and writing its notes                |
| [panel.md](panel.md)                 | The panel in the corner, meeting briefs, the talk key |
| [keep-in-touch.md](keep-in-touch.md) | Keeping up with family and friends                    |

## Goals and habits

| Note                                     | What it covers                                                                                 |
| ---------------------------------------- | ---------------------------------------------------------------------------------------------- |
| [goals-and-plans.md](goals-and-plans.md) | Goals, plans, sessions, experiments and targets as they are now                                |
| [step-by-step-sessions.md](step-by-step-sessions.md)| A workout set by set, a wind-down, rounds of focus or any list, one step at a time, on every screen|
| [workouts-warm-ups-units.md](workouts-warm-ups-units.md)| Warm-up sets, stretches on a timer, lifting in kg or pounds, how a step is done, and workouts saved to Apple Health|
| [step-help.md](step-help.md)| A description and a video for every step that needs one, and presses that arrive from a phone that was asleep|
| [planning.md](planning.md)               | Planning a week, month, quarter or year with the assistant                                     |
| [overview.md](overview.md)               | The first goals and the Overview. Its roles are called areas now, and its screens have changed |
| [karma.md](karma.md)                     | Points for each day's deeds                                                                    |
| [measures.md](measures.md)               | One schema for every tracked number, how you speak in meetings, and experiments by meeting     |
| [practice.md](practice.md)               | Learning: cards asked back over time, cases to talk or write through, rounds of questions      |
| [practice-sets.md](practice-sets.md)     | Practice: sets of cards planned, written and checked; decks from Anki and lists; a pace; its pages |

## Feed, reading and files

| Note                                       | What it covers                                               |
| ------------------------------------------ | ------------------------------------------------------------ |
| [feed.md](feed.md)                         | The Feed app and its sources                                 |
| [feed-reading.md](feed-reading.md)         | An article's text, read cleanly                              |
| [feed-usability.md](feed-usability.md)     | One list of feeds, an episode's tabs, clean-up               |
| [feed-in-progress.md](feed-in-progress.md) | In progress, and teaching the Feed what somebody wants       |
| [podcasts.md](podcasts.md)                 | Podcasts, Up Next, and the memory of what was read and heard |
| [podcast-topics.md](podcast-topics.md)     | Topics and ads in episodes, and progress that is kept        |
| [native-player.md](native-player.md)       | The phone's own player for podcasts and recordings           |
| [player-notes-and-shortcuts.md](player-notes-and-shortcuts.md) | Show notes in the player, transcripts as they are made and several pieces at once, and recording a shortcut by pressing it |
| [files.md](files.md)                       | The Files app and its folder                                 |
| [reading.md](reading.md)                   | Documents read with the assistant                            |
| [extraction.md](extraction.md)             | Getting the words out of every kind of file                  |
| [catalogue.md](catalogue.md)               | Files put on Library shelves by themselves                   |

## Health, money and screen time

| Note                                         | What it covers                                                                                                              |
| -------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------- |
| [health.md](health.md)                       | The Health app as first built: its records and privacy rules                                                                |
| [health-v2.md](health-v2.md)                 | Photo meals, training, the mind, the dashboard. Read [health.md](health.md) first                                           |
| [health-connectors.md](health-connectors.md) | The contract every health source meets                                                                                      |
| [libre.md](libre.md)                         | FreeStyle Libre. Its wiring was replaced by [health-connectors.md](health-connectors.md); what it says of LibreLinkUp holds |
| [body-checkins.md](body-checkins.md)         | Photo check-ins, and a body that looks like yours                                                                           |
| [body-composition.md](body-composition.md)   | Body scans, worked-out figures and healthy ranges                                                                           |
| [money.md](money.md)                         | Banks, transactions and budgets                                                                                             |
| [money-dashboard.md](money-dashboard.md)     | Money's page of cards, subscriptions and stocks                                                                             |
| [screentime.md](screentime.md)               | Recording which app and site had somebody's attention                                                                       |
| [browser-extension.md](browser-extension.md) | The browser extension: clipping, limits, asking                                                                             |
| [browser-assistant.md](browser-assistant.md) | The drawer beside the page: chat, acting in the tab, WebMCP                                                                 |
| [extension-updates.md](extension-updates.md) | How the browser extension updates itself, from a folder the app keeps                                                       |

## Phones, servers and security

| Note                                                     | What it covers                                            |
| -------------------------------------------------------- | --------------------------------------------------------- |
| [phone.md](phone.md)                                     | App usage, the focus guard and health data on a phone     |
| [phone-own-vault.md](phone-own-vault.md)                 | A phone that keeps the vault itself                       |
| [iphone-calendars.md](iphone-calendars.md)               | The calendars already on an iPhone                        |
| [phone-contacts.md](phone-contacts.md)                   | The people already on a phone, on the Contacts shelf      |
| [phone-notifications.md](phone-notifications.md)         | Notifications in the phone app                            |
| [notifications-that-open.md](notifications-that-open.md) | Where a tap on each notification goes, and its title      |
| [phone-web-app.md](phone-web-app.md)                     | The web app on a phone: voice, notifications, calls       |
| [phone-gestures.md](phone-gestures.md)                   | What a finger does: swipes, pinches, holds and drags      |
| [app-lock.md](app-lock.md)                               | Face ID and fingerprint on a phone                        |
| [web-access.md](web-access.md)                           | Jatayu in a browser on another device                     |
| [server-and-actions.md](server-and-actions.md)           | Serving a vault to other windows, and the command palette |
| [multi-user.md](multi-user.md)                           | Several people on one server                              |
| [self-hosting-container.md](self-hosting-container.md)   | A household's server in Docker                            |
| [backup.md](backup.md)                                   | Sealed copies on a schedule                               |
| [restore-in-app.md](restore-in-app.md)                   | Bringing a backup back, on a new computer or in Settings  |
| [security-fixes-dec-2026.md](security-fixes-dec-2026.md) | What the December 2026 security review changed            |

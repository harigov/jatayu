---
title: Privacy and what leaves your computer
about: What is encrypted, what is sent, to whom, and how to stop it.
group: Your data and devices
settings: vault
order: 1
related: ai-models, backup, devices, sharing
words: privacy, security, encryption, encrypted, password, forgot, forgotten, reset, recovery code, lock, unlock, telemetry, tracking, data, cloud, sent, private, safe, biometrics, face id, fingerprint
---

Your vault is the encrypted place on your computer, or on a phone that keeps its own, where Jatayu keeps everything. There is no Jatayu account and no Jatayu server that holds your data. Jatayu sends no usage statistics and no crash reports.

## What leaves your computer

Something leaves only for a feature you use or switch on. The lists below say what is sent, when, to whom and how to stop it.

What a company does with what it gets is up to its own terms. With OpenRouter, Jatayu asks it to use only providers that say they do not collect your data. Speech through OpenRouter doesn’t carry that request, so there your OpenRouter account’s own settings apply.

## Mail and calendars

To stop these, remove the account in [Settings → Accounts](settings:accounts), or leave the button or switch alone.

| When you                                             | What is sent                                                 | To                                               |
| ---------------------------------------------------- | ------------------------------------------------------------ | ------------------------------------------------ |
| Add a mail or calendar account                       | Your sign-in, mail and events, as with any mail app          | Your provider                                    |
| Send a message or an invitation                      | What you send. Notices emailed to you go the same way        | The people it’s for, through your provider       |
| Subscribe to a calendar by its address               | A request for the calendar                                   | That site                                        |
| Press **Unsubscribe** on a mailing list              | A request, or a message, to take you off the list            | The sender                                       |
| Show a message’s pictures                            | A request for each one, so the sender can tell you opened it | The sender’s site                                |
| Turn on **Show pictures from established companies** | The company’s web address, once, to ask if it’s well known   | Your AI provider. Its pictures then load from it |

## Asking Jatayu

These go to the AI provider you chose in [Settings → Models](settings:models). On a household server that may be the one the administrator set up. Turn the assistant off in [Settings → Assistant](settings:assistant), or mail help off one account at a time in [Settings → Accounts](settings:accounts).

| When you                                               | What is sent                                                                                                                                                |
| ------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Ask the assistant something                            | Your question, the recent chat, what you told Jatayu about yourself, what’s on screen, and what it looks up to answer, such as notes, mail, health or money |
| Allow AI for a mail account                            | The start of each new message to sort it, and the whole conversation to draft or summarize                                                                  |
| Let writing help use your calendar, or notes and tasks | Four weeks of event times and titles, or the few notes and tasks that match                                                                                 |
| Get a brief                                            | The day’s events, tasks and anything else it covers                                                                                                         |
| Let Jatayu review your day, or run a routine or a job  | What it reads to do the work                                                                                                                                |
| Let it see your screen (off until you turn it on)      | A picture of the screen each time it looks                                                                                                                  |
| Ask in your browser’s side panel                       | The page, and the notes or mail it reads to answer                                                                                                          |

## Single AI features

These go to your AI provider too. Switch each one off where you turned it on, mostly in [Settings → AI features](settings:ai).

| When you                                                                         | What is sent                                                          |
| -------------------------------------------------------------------------------- | --------------------------------------------------------------------- |
| Leave an **As you work** helper on                                               | The line or page it works on. Each one says what                      |
| File new tasks and projects                                                      | Their words, and your areas, goals and projects                       |
| Save or start a session                                                          | Its steps, other than exercises Jatayu knows                          |
| Walk through a session, or say how you feel                                      | Your words and, for how you feel, what’s left to do, weights included |
| Have a meeting written up                                                        | The transcript                                                        |
| Rewrite text, or clean up dictation, in another program or on the phone keyboard | The words, the program’s name and, on a phone, the text around them   |
| Log a meal, or add a photo or report in Health                                   | The words, the photo or the file                                      |
| Use Practice, or read the journal for who you talked to                          | The text you practice from and your answers, or your entries          |
| Make a set of cards in Practice                                                  | What you typed, the topic’s cards, and the pages or document used     |
| Press **Is this right?** on a Practice card                                      | That card                                                             |
| Let the Feed sort or sum up stories, or find topics and ads                      | Story and episode text                                                |
| Turn on **Describe pictures** in Files                                           | Each picture                                                          |

Bringing a deck into Practice sends nothing, and neither does turning a card over.

## Speech, voice and pictures

Choose these providers in [Settings → Models](settings:models). Speech recognized on this computer or by your phone sends nothing.

| When you                                                | What is sent                                                                                                                 | To                   |
| ------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------- | -------------------- |
| Record a meeting or dictate, with a provider for speech | The sound, silence cut out, and names and topics to spell right, such as yours, people you’re about to see and your own list | Your speech provider |
| Transcribe episodes, recordings or videos               | The sound                                                                                                                    | Your speech provider |
| Listen or talk, with a provider for voice               | The words to read aloud                                                                                                      | Your voice provider  |
| Ask for a picture to be made                            | Your description                                                                                                             | Your image provider  |
| Run models on a model server                            | The sound, the words to read aloud, the mail being sorted and your descriptions of pictures, for the models you downloaded   | That server          |

## Going to places on your computer

This works only once you turn on seeing the screen and using the mouse and keyboard. Forget an app under **Places** in [Settings → Assistant](settings:assistant), and it asks again before going there. See [going to a place by name](help:assistant#going-to-a-place-by-name).

| When you                                        | What is sent                                                                              | To                                       |
| ----------------------------------------------- | ----------------------------------------------------------------------------------------- | ---------------------------------------- |
| Let Jatayu learn an app, with web search on     | The app’s name, your system’s and “keyboard shortcuts”, then a request for each page read | Your search engine, then the sites       |
| Let Jatayu learn an app                         | What the pages say about shortcuts, one picture of that app’s window and the words in it  | Your AI provider                         |
| Let Jatayu learn your first app                 | A request for what reads the words on the screen, about 23 MB, once                       | Hugging Face                             |
| Go somewhere, or get asked which place you mean | As part of the chat: where it arrived, the names it offers, or which apps are open        | Your AI provider, with your next message |

While it goes somewhere, the window is read on your computer, and no picture of it is sent. If it can’t get there, the assistant may try with its screen tools instead, which send pictures as in the table under Asking Jatayu.

## The web, weather and places

Turn off **Let Jatayu use the web** in [Settings → Web search](settings:web) to stop the assistant’s searches, pages, weather and places, and sets of cards from the web.

| When you                                             | What is sent                                                                                                    | To                                 |
| ---------------------------------------------------- | --------------------------------------------------------------------------------------------------------------- | ---------------------------------- |
| Search the web, or let Jatayu search                 | The words of the search                                                                                         | DuckDuckGo, or Brave Search or Exa |
| Have Jatayu find pictures or videos                  | The words of the search                                                                                         | Bing, Wikimedia, YouTube           |
| Have Jatayu read or use a web page                   | A request, as a browser makes, and what it types. In your own browser only if you say yes, signed in if you are | That site                          |
| Get a brief before a meeting, with web search on     | The name of an organization, from a guest’s address, that you have nothing on                                   | Your search engine                 |
| See the weather or air quality                       | Your town’s name and position                                                                                   | Open-Meteo                         |
| Ask for a place or directions                        | The place, and where you start from                                                                             | OpenStreetMap services, Transitous |
| Make a set of cards from the web, with web search on | The words of the searches, then a request for each page                                                         | Your search engine, then the sites |

## Sites, videos and links

Unfollow the site, or leave the link out, and nothing more is asked for.

| When you                                               | What is sent                                                            | To                                                   |
| ------------------------------------------------------ | ----------------------------------------------------------------------- | ---------------------------------------------------- |
| Follow a site or podcast, read it or play it           | A request for its pages, pictures and episodes                          | That site or publisher                               |
| Search for a podcast or feed, or see the charts        | The words of the search                                                 | Apple, Feedly                                        |
| Read Hacker News lists                                 | A request for the list                                                  | Algolia’s Hacker News search                         |
| Get a link or video shown in a chat                    | A request for the page and its picture. The title, if it has no picture | That site or YouTube. For a title, Bing or Wikimedia |
| Link to a YouTube video in a note, task, event or goal | Its address, once, for the name and picture                             | YouTube                                              |
| Play a video in a chat, a link or a session            | A request for the video. Jatayu’s website isn’t told which              | YouTube, through Jatayu’s website                    |
| Save or start a session                                | The exercise’s name, or a general description of the step               | YouTube                                              |
| Press **Find a video** or **Another video** on a step  | The exercise’s name, or the step’s words                                | YouTube, or your search engine if it won’t answer    |

## Money, health and look-ups

Disconnect the account, remove the stock or leave the switch off to stop these.

| When you                                                  | What is sent                                                                                    | To                                                          |
| --------------------------------------------------------- | ----------------------------------------------------------------------------------------------- | ----------------------------------------------------------- |
| Connect a bank                                            | Your sign-in, typed on Plaid’s own page                                                         | Plaid                                                       |
| Follow a stock                                            | Its symbol, never how much you own. For company results, the email address you gave for the SEC | Twelve Data, the SEC                                        |
| Connect a glucose sensor account                          | Your sign-in, then readings are fetched every so often                                          | Abbott’s LibreView                                          |
| Look up food                                              | The words or the barcode                                                                        | USDA FoodData Central, Open Food Facts                      |
| Look up a book, film, song or game                        | Its title                                                                                       | Open Library, TVmaze, iTunes, MusicBrainz, Steam, Wikipedia |
| Add a paper to Library, with web search on                | Its DOI or title                                                                                | Crossref                                                    |
| Name the places in your photos (off until you turn it on) | Where each was taken                                                                            | OpenStreetMap                                               |
| Download a model to this computer                         | A request for the file                                                                          | GitHub, Hugging Face                                        |

## Your devices and other tools

Remove a device in [Settings → Devices](settings:devices), a service or tool in [Settings → Connections](settings:connections), and backup in [Settings → Backup](settings:backup).

| When you                                                                   | What is sent                                                         | To                                       |
| -------------------------------------------------------------------------- | -------------------------------------------------------------------- | ---------------------------------------- |
| Use a phone, browser or second computer, or paste a link to connect one    | What you see, type and share from it                                 | Your own computer or server              |
| Choose a new password with a recovery code in a browser or on a new device | The code and the new password                                        | The computer that holds your vault       |
| Accept new devices                                                         | Its name and versions, even before pairing                           | Anything that reaches it on your network |
| Let Jatayu on a connected computer use this one (off until you allow it)   | Pictures of this screen                                              | That computer and its AI provider        |
| Connect another AI tool                                                    | What it reads                                                        | That tool and its provider               |
| Let other programs on your computer use its models                         | Nothing of yours: only what that program sends, and the answer       | That program                             |
| Use a connection, such as Slack. Some download their program first         | What the assistant asks it for                                       | That service                             |
| Turn on backup                                                             | An encrypted copy of your vault, and a random name for this computer | The storage you chose                    |
| Share the calendars on a connected phone (off until you allow it)          | The events of the calendars you check                                | The computer that holds your vault       |

Every device is told when your password is reset from a browser. On a shared server, your devices are also told when a phone or browser changes where your data is sent. These notices travel like other notifications.

## What reaches the Jatayu project

Once a day the desktop app asks GitHub whether there’s a new version. Turn that off with **Look for new versions** in [Settings → General](settings:general). Watching one of Jatayu’s videos asks its website, on GitHub, for the file, as a browser does. When you sign in to a connection, that service may read a small page there that says who Jatayu is. It is the same page for everybody and says nothing about you.

A notification for the phone app is encrypted so only your phone can read it, and Jatayu’s relay passes it to Apple or Google. The relay runs on Google Cloud, which may keep request logs with network addresses for up to 30 days. The relay itself writes none and cannot read a message. Notifications in a browser go through the browser maker’s own service, encrypted too. If you give an iPhone your own Apple key instead, Apple can read a notification’s text. The Android app uses Google’s code scanner and messaging, which may report their own use to Google.

A lock screen shows a notification’s title, which says who or what it is about. Where the words underneath are private, it shows a phrase of Jatayu’s own, such as “New message.” or “Needs your answer.” A phone set to hide the words shows only “Something new in Jatayu.”

## Activity

[Activity](help:activity) is a record of what Jatayu did and told you, what other AI tools did, when Jatayu was used and by which device, and changes to who can get in. It is encrypted in your vault. When each thing happened, what kind it was and whether it failed can be read without the password.

It keeps the names of things you deleted, not what was in them, until you clear it or it is older than the time you chose under **Activity** in [Settings → Security](settings:vault).

Jatayu doesn’t send it anywhere by itself. When you ask about it in a chat, what Jatayu reads goes to your AI provider. Other AI tools can’t read it. It is left out of exports.

What happens while the vault is locked, such as a wrong password, waits in a small file beside the vault until you next unlock it. The file says when, what kind of thing and on which device. It isn’t encrypted, and it is never backed up.

## What Jatayu keeps to learn from

When you keep, change, move, put back or dismiss something Jatayu made, it keeps a note of it: what it made, what you did, and when. For example, a task it took from a meeting that you changed, a reply you edited before sending, a day it planned that you moved by hand, or a suggestion you turned down. That is what Jatayu learns from. The notes are kept for up to a year, encrypted in your vault. They are deleted with the meeting, the plan or the mail account they came from.

Each night something new has been kept, a model reads those notes and writes a few lines on how you like things done. It goes to the model you chose for the assistant. Mail is read only for accounts where you allowed writing help. Nothing is sent on a night with nothing new. You are told of each change in your next brief before it takes effect, and you can undo it.

## Keeping everything on your computer

Run the AI on your own computer and nothing you ask or write goes to a provider. You need a model for language, and one for speech if you dictate or record meetings. A model server elsewhere on your home network at an `http://` address gets your words unencrypted. See [AI providers and models](help:ai-models#models-on-your-own-computer).

## What is encrypted

What you write and bring into Jatayu is encrypted with a key that only your password or recovery code opens. Somebody who copies the vault can’t read it.

Some things stay readable so Jatayu can be fast:

- dates and times, and whether something is done, read, starred or rated
- the kind of mail each conversation was sorted into, such as receipts or codes, whether it has an invitation or attachments, and message sizes
- the numbers you log for a tracker, but not the tracker’s name
- the dates of transactions and balances, but not amounts or names
- the size and kind of files, and where they came from, such as Health
- when your computer was in use and when meetings were recorded, but not which apps or what was said
- your vault’s name

Some files aren’t encrypted:

- **Your Files folder.** It’s an ordinary folder, so other apps can use it, and file names and what’s in most files can be read there. Chat attachments and documents Jatayu writes are in it. In a new vault with a password, photos and files you add in your journal and notes are encrypted. In an older one they are ordinary files until you turn encryption on in [Settings → Files](settings:files) and press **Encrypt them**, and backups made before still hold them. Health documents are always encrypted.
- **Apps you let Jatayu go places in.** Which they are and how to get around them is kept on that computer, outside the vault. It holds the apps’ own words, not names or messages from them. The names you give places are encrypted in the vault.
- **Copies.** Exports, files opened in another program and Files copied to a second computer are plain. Reading or playing an encrypted file makes a temporary copy that is deleted afterwards.
- **Sharing from a phone.** What you share is first copied, unencrypted, to a private folder of Jatayu’s on the phone. It is removed when sharing is done, within ten minutes while Jatayu runs, or when it locks.
- **After a restore that left files out,** their names stay readable until you choose **Carry on backing up**.

On a phone, Android’s own backup and phone-to-phone copy leave Jatayu out.

A phone set to remind you by itself keeps the next three days of reminders, medication names included, and shows them on its lock screen. **What notifications show**, under **Devices** in [Settings → Notifications](settings:notices), can hide the words of private ones.

## If you forget your password

Use your recovery code: on the lock screen, choose the option to unlock with a code. You then choose a new password.

Without the password or the code, nobody can open your vault, including us. If you’re signed in now and don’t have a code, make one in [Settings → Security](settings:vault).

## Locking

- **Lock** in the app bar (under **More** on a phone) locks your vault until you type your password.
- On a phone with **App lock** on, **Lock** covers the app only, and your fingerprint, face or passcode opens it.
- **Ctrl+L** (**⌘L** on a Mac) covers Jatayu’s windows only. On a computer it covers every one of them, including [apps opened from their own icons](help:appearance#apps-with-their-own-icon), and they stay covered if you quit and open Jatayu again. Briefs, mail and routines go on behind it. In a browser, locking also signs that browser out.
- Choose how soon Jatayu locks its windows by itself in [Settings → Security](settings:vault). **Forget the key after**, if you set it there, locks the vault too.
- When your computer’s own screen is locked, nobody can talk to Jatayu. It doesn’t listen for its name, and a conversation going on ends.
- While your vault is locked, nothing in it can be read, so briefs, mail and routines wait until you unlock it.

## What you decide about AI

- **Turn the assistant off** in [Settings → Assistant](settings:assistant). Nothing is sent to answer you any more.
- **Allow or stop mail**, one account at a time, in [Settings → Accounts](settings:accounts).
- **Switch off single features** in [Settings → AI features](settings:ai). Each says what it sends.
- **Switch off what Jatayu learns**, one prompt at a time, on the What Jatayu has learned page in the assistant’s Memory. Forget clears what it learned and its notes.
- **This computer.** Opening apps, seeing the screen and using the mouse and keyboard are off until you turn them on, and screen time is recorded only after you say so.
- **Choose whether your phone’s contacts come in**, in [Settings → Accounts](settings:accounts) on the phone, under **On this phone**. They go into your vault like any other card, and nothing is written back.
- **Choose whether your phone’s calendars come in**, in the same place. They are only read.
- **Choose whether workouts go to Apple Health**, on an iPhone, with **Save workouts to Apple Health** in [Settings → Health](settings:health). That includes workouts you did in Jatayu on your computer. They stay in Apple Health on the phone, and in iCloud if you sync Health there.
- **See what happened** in [Activity](settings:activity): what Jatayu changed, did and told you, and when Jatayu was used and by which device. The record is in your vault and keeps the names of things you deleted, not what was in them. Clear it under **Activity** in [Settings → Security](settings:vault).

Jatayu itself always asks before it sends. Another AI tool you connect asks too, unless you choose **Send without asking** for an account; then mail and invitations leave in your name without a question. After reading something of yours, Jatayu also asks before it clicks or types on a web page, and opens only a few links before asking. Money, once connected, can only be read: Jatayu can’t move any.

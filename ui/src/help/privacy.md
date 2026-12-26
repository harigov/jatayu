---
title: Privacy and what leaves your computer
about: What is encrypted, what is sent, to whom, and how to stop it.
group: Your data and devices
settings: vault
order: 1
related: ai-models, backup, devices, sharing
words: privacy, security, encryption, encrypted, password, forgot, forgotten, reset, recovery code, lock, unlock, telemetry, tracking, data, cloud, sent, private, safe, biometrics, face id, fingerprint
---

Your vault is the encrypted place on your computer where Jatayu keeps everything. There is no Jatayu account and no Jatayu server that holds your data. Jatayu sends no usage statistics and no crash reports.

## What leaves your computer

Something leaves only for a feature you use. These are all of them.

| When you                                                                                  | This is sent                                                                                                              | To                                                          |
| ----------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------- |
| Add a mail or calendar account                                                            | Your mail and events, as with any mail app                                                                                | Your mail or calendar provider                              |
| Ask the assistant something                                                               | Your question, the recent chat, what you told Jatayu about yourself, what’s on screen, and whatever it looks up to answer | Your AI provider                                            |
| Allow AI for a mail account                                                               | The start of each new message to sort it, and the whole conversation to draft or summarize                                | Your AI provider                                            |
| Let writing help use your calendar, or notes and tasks                                    | Four weeks of event times and titles, or the few notes and tasks that match the message                                   | Your AI provider                                            |
| Have Jatayu learn from what you keep, change or dismiss (on each night something is new)  | What you did with Jatayu’s work, the words it made and when. Mail only for accounts where writing help is on              | Your AI provider                                            |
| Get a brief                                                                               | The day’s events, tasks and anything else it covers                                                                       | Your AI provider                                            |
| Leave an As you work helper on                                                            | The line or page it works on. Each one says what, in [AI features](settings:ai)                                           | Your AI provider                                            |
| Ask for a walk-through, or say how you feel in a session                                  | Your words and, for how you feel, what’s left to do, weights included                                                     | Your AI provider                                            |
| Record a meeting or dictate, with a provider for speech                                   | The sound, with silence cut out                                                                                           | Your speech provider                                        |
| Have a meeting written up                                                                 | The transcript                                                                                                            | Your AI provider                                            |
| Rewrite text, or have dictation cleaned up, in another program or with the phone keyboard | The words, the program’s name and, on a phone, the text around them                                                       | Your AI provider                                            |
| Listen, with a provider for voice                                                         | The words to read aloud                                                                                                   | Your voice provider                                         |
| Ask for a picture to be made                                                              | Your description                                                                                                          | Your image provider                                         |
| Log a meal in your own words or with a photo                                              | The words, the photo and, when you correct it, the foods listed                                                           | Your AI provider                                            |
| Add a photo of a label or yourself in Health                                              | The photo                                                                                                                 | Your AI provider                                            |
| See the weather                                                                           | The name of your town                                                                                                     | Open-Meteo                                                  |
| Ask for a place or directions                                                             | The place, and where you start from                                                                                       | OpenStreetMap services, Transitous                          |
| Search the web, or let Jatayu search                                                      | The words of the search                                                                                                   | DuckDuckGo, or Brave Search or Exa if you chose one         |
| Have Jatayu read a web page                                                               | A request for the page, as a browser makes. From your own browser, only if you say yes: signed in if you are              | That site                                                   |
| Have Jatayu look for a video                                                              | The words of the search                                                                                                   | YouTube                                                     |
| Get a link or a video shown in a chat                                                     | A request for the page and its picture, as a browser makes. The title too, if the site gives no picture                   | That site or YouTube. For a title, Bing or Wikimedia        |
| Link to a YouTube video in a note, task, event or goal                                    | The video’s address, once, for its name and picture                                                                       | YouTube                                                     |
| Play a video in a chat, or where you linked to it                                         | A request for the video, as a browser makes. Jatayu’s website isn’t told which video                                      | YouTube, through Jatayu’s website                           |
| Look up a book, film, song or game                                                        | Its title                                                                                                                 | Open Library, TVmaze, iTunes, MusicBrainz, Steam, Wikipedia |
| Name the places in your photos (off until you turn it on)                                 | Where the photo was taken                                                                                                 | OpenStreetMap                                               |
| Look up food                                                                              | The words or the barcode                                                                                                  | USDA FoodData Central, Open Food Facts                      |
| Follow a site or podcast                                                                  | A request for its page, as a browser makes                                                                                | That site                                                   |
| Show a message’s pictures                                                                 | A request for each picture                                                                                                | The sender’s site                                           |
| Let known companies show pictures                                                         | The company’s web address, once, to ask whether it’s a real company                                                       | Your AI provider                                            |
| Connect a glucose sensor account                                                          | Your sign-in                                                                                                              | Abbott’s LibreView                                          |
| Connect a bank                                                                            | Your sign-in, typed on Plaid’s own page                                                                                   | Plaid                                                       |
| Follow a stock                                                                            | Its symbol, never how much you own                                                                                        | Twelve Data, and the SEC for company results                |
| Watch one of Jatayu’s videos                                                              | A request for the video, as a browser makes                                                                               | Jatayu’s website, on GitHub                                 |
| Get notifications on your phone                                                           | The notification, encrypted so only your phone can read it                                                                | Jatayu’s relay, then Apple or Google                        |
| Download a model to this computer                                                         | A request for the file                                                                                                    | GitHub, Hugging Face                                        |
| Turn on backup                                                                            | An encrypted copy of your vault                                                                                           | The storage you chose                                       |
| Use a connection, such as Slack                                                           | What the assistant asks it for                                                                                            | That service                                                |

Once a day the desktop app also asks GitHub whether there’s a new version. Turn that off in [Settings → General](settings:general).

What a company does with what it gets is up to its own terms. With OpenRouter, Jatayu only uses providers that don’t keep your data or train on it.

## What Jatayu keeps to learn from

When you keep, change, move, put back or dismiss something Jatayu made, it keeps a note of it: what it made, what you did, and when. For example, a task it took from a meeting that you changed, a reply you edited before sending, a day it planned that you moved by hand, or a suggestion you turned down. That is what Jatayu learns from. The notes are kept for up to a year, encrypted in your vault. They are deleted with the meeting, the plan or the mail account they came from.

Each night something new has been kept, a model reads those notes and writes a few lines on how you like things done. It goes to the model you chose for the assistant. Mail is read only for accounts where you allowed writing help. Nothing is sent on a night with nothing new. You are told of each change in your next brief before it takes effect, and you can undo it.

## Keeping everything on your computer

Run the AI on your own computer and nothing you ask or write goes to a provider. You need a model for language, and one for speech if you dictate or record meetings. See [AI providers and models](help:ai-models#models-on-your-own-computer).

## What is encrypted

Everything you write or bring in is encrypted with a key that only your password or recovery code opens. Somebody who copies the vault sees no words, names or titles.

Some things have to stay readable for Jatayu to be fast. They show that something happened, not what it was:

- dates and times, and whether something is done, read or starred
- the numbers you log for a tracker, but not the tracker’s name
- the dates of transactions, but not amounts or names

Two things aren’t encrypted, on purpose:

- **Your Files folder.** It’s an ordinary folder, so other apps can use it. Health documents are always encrypted, and you can choose others in [Settings → Files](settings:files).
- **Exports.** They’re plain files, so any app can open them.

## If you forget your password

Use your recovery code: on the lock screen, choose the option to unlock with a code. You then choose a new password.

Without the password or the code, nobody can open your vault, including us. If you’re signed in now and don’t have a code, make one in [Settings → Security](settings:vault).

## Locking

- **Lock** in the app bar (under **More** on a phone) locks your vault until you type your password.
- On a phone with **App lock** on, **Lock** covers the app only, and your fingerprint, face or passcode opens it.
- **Ctrl+L** (**⌘L** on a Mac) covers the window only. Briefs, mail and routines go on behind it. In a browser, locking also signs that browser out.
- Choose how soon the window locks by itself in [Settings → Security](settings:vault). **Forget the key after**, if you set it there, locks the vault too.
- When your computer’s own screen is locked, nobody can talk to Jatayu. It doesn’t listen for its name, and a conversation going on ends.
- While your vault is locked, nothing in it can be read, so briefs, mail and routines wait until you unlock it.

## What you decide about AI

- **Turn the assistant off** in [Settings → Assistant](settings:assistant). Nothing is sent to answer you any more.
- **Allow or stop mail**, one account at a time, in [Settings → Accounts](settings:accounts).
- **Switch off single features** in [Settings → AI features](settings:ai). Each says what it sends.
- **Switch off what Jatayu learns**, one prompt at a time, on the What Jatayu has learned page in the assistant’s Memory. Forget clears what it learned and its notes.
- **Choose whether your phone’s contacts come in**, in [Settings → Accounts](settings:accounts) on the phone, under **On this phone**. They go into your vault like any other card, and nothing is written back.
- **See what happened** in [Settings → Activity](settings:activity): what Jatayu read, changed and did on its own.

Jatayu always asks before it sends a message for you. Money, once connected, can only be read: Jatayu can’t move any.

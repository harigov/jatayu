# The phone rig

Jatayu's real Android keyboard, by itself, to film. Nothing of it is drawn or copied: `app/build.gradle.kts` compiles `Keyboard*.kt` and `JatayuKeyboardService.kt`, with their resources, from `crates/jatayu-phone/android`, where the app itself takes them from. Around them are:

- **the app the keyboard is up over**, `StageActivity.kt`: a messaging app of no brand, a letter being written, or a page to sign in on;
- **the computer the keyboard is connected to**, played by `../keyboard.mjs`: the same pinned HTTPS and `/v1/dictation` WebSocket as the real one, on this machine's loopback. The keyboard's own `KeyboardClient.kt` talks to it. It says what the lesson tells it to, when it tells it to.

So what is seen is the keyboard's own: every colour, word, state and gesture. What is made up is what was heard and what was written back.

## Using it

From `launch/video/`, with Node 24:

```sh
capture/phone-rig/build.sh              # the APK; again after the keyboard's code changes (a minute or two)
node capture/keyboard.mjs start         # the phone on: two minutes, or ten on a busy machine. No window, no sound card
node capture/keyboard.mjs shot x.png    # what is on its screen
node capture/keyboard.mjs stop          # always, at the end: it holds 4 GB of memory
```

How a lesson uses it is written at the top of `../keyboard.mjs`. A lesson that finds no phone on starts one and stops it when it ends (`JL_KEEP_PHONE=1` leaves it on).

The phone is the AVD `ky_pixel7` (Android 16, 1080×2400), read-only: what is installed or changed on it is gone when it stops, and the AVD is as it was. It is on port 5580 (`JL_PHONE_PORT` for another). Each time `openKeyboard` dresses it: light theme, English (US), 08:20 on a 24-hour clock, full battery, no notifications, no animations. The app is installed again only when the APK has changed.

- **Android's green mark** for an open microphone is off, because it comes and goes over the battery. A person does see it: `openKeyboard({ indicator: true })` keeps it.
- **A held key** takes 4 s to mean its other character here, not 0.4, so that a picture of a pressed key can be taken.
- **Google Voice Typing** is off, so the list the globe key opens has two keyboards in it. A person's may have three.
- **Android waits twenty times as long** as it would before it gives up on a program that does not answer. Without that, on a machine with other work on it, the phone kills its own status bar over and over and never finishes starting.
- **The caret** does not blink: a film of still pictures would have it in some and not in others.
- The keyboard's colours are Android's own palette, made from the phone's wallpaper, as they are for a person.
- `build.sh` works offline from what the app's build has left in Gradle's cache; `build.sh --online` where that is not enough. All output is in `~/.cache/jatayu-lessons/keyboard-rig`.

## What is true of the keyboard

Read from the code on 24 December 2026. `S` is `JatayuKeyboardService.kt`, `P` `KeyboardPad.kt`, `L` `KeyboardLayouts.kt` and `V` `KeyboardPrivacy.kt`, in `crates/jatayu-phone/android/src/main/java/app/jatayu/phone/`. `iS` is `KeyboardViewController.swift`, `iK` `KeyboardKeys.swift` and `iM` `KeyboardMicrophone.swift`, in `crates/jatayu-app/gen/apple/JatayuKeyboard/`. **Seen** means seen on the rig.

### Turning it on

In Jatayu on the phone, **Settings → Keyboard & voice → Jatayu keyboard** (`ui/src/components/settings/parts/KeyboardCard.svelte`, under `pages/KeysPanel.svelte:414`) lists three steps, ticked as they are done: "Turned on in the phone’s keyboards", "Connected to your computer", "Can use the microphone" (`KeyboardCard.svelte:23-48`). Its buttons are **Set up keyboard** (then **Reconnect keyboard**), **Keyboard settings** and, once connected, **Remove** (`:115-141`).

**Android**
1. **Keyboard settings** opens the phone's list, titled "On-screen keyboard" (`PhonePlugin.kt:1295`; seen).
2. Turn on **Jatayu keyboard**. Android asks twice, each answered **OK**: that a keyboard may be able to collect what is typed, as it says of every keyboard that did not come with the phone; and that after a restart it cannot start until the phone is unlocked (seen).
3. Back in Jatayu, a keyboard that is on is connected to the computer by itself (`crates/jatayu-app/src/phone/keyboard.rs:105-124`). **Set up keyboard** does it by hand and asks for the microphone (`:83-103`). The keyboard uses the app's permission and cannot ask for its own.
4. In any app, with the keyboard up, the button at the bottom right of the screen changes keyboard. On Android 16 it is a globe and one tap goes to the other keyboard (seen). Jatayu's own globe, beside the space bar, opens the list of them (`S:1006`; seen).

**iPhone**
1. **Keyboard settings**, then Keyboards: turn on **Jatayu** and **Allow Full Access** (`KeyboardCard.svelte:30`). Without Full Access it only types, and says "To dictate, allow Full Access: Settings → Jatayu → Keyboards" (`iS:413-415`).
2. Open Jatayu once to connect it (`iS:421-430`), and allow the microphone.
3. Hold the globe key in any app and choose it (`KeyboardCard.svelte:145-147`).

It is **not** for a phone that keeps its own vault: there it only types (`keyboard.rs:84-90`, `KeyboardCard.svelte:97-101`).

### What each button does

The bar over the keys has **Ask**, **Rewrite**, an Undo arrow when there is something to undo, and the microphone (`S:154-192`; `iS:167-194`). When there is something to say, words take the buttons' place (`S:474-506`).

| | |
|---|---|
| **Microphone** ("Dictate" to a screen reader) | Tap, talk, tap again (it is a square on blue, violet and pink while it listens). It is not held down. Bar: "Listening…", "Finishing…", "Writing it up…" (`S:575, 696, 611`). The words appear in the field as they are heard, underlined (`S:713-729`), and the written-up text takes their place: ums and false starts out, punctuation in (`S:825-847`). There is no preview |
| **Rewrite** | One thing: it improves the text. **There are no choices of tone or length** (`"action": "improve"`, `S:869`; `iS:648`). It takes what is selected or, with nothing selected, up to 500 characters before the cursor (`S:851-853`). Bar: "Rewriting…". The new text is shown over the bar with **Cancel** and **Replace** (`S:884-897`); nothing changes until Replace |
| **Ask** | Tap, say what you want, tap the square. It is **spoken**: there is nowhere to type it. Bar: "Listening for your request…", then your words, then "Thinking…" (`S:575, 806, 608`). The answer is shown with **Cancel** and **Insert** |
| **Undo** | Only an icon, after any of the three. A rewrite: the old text comes back. A dictation: the words are taken out, and what was selected before comes back; not the words as they were heard (`S:771-779, 956-973`). It goes as soon as a key is pressed (`S:803`) |

The preview shows four lines and ends the fourth with "…"; Insert puts in all of it (`S:198`).

### What it sends, and when

- **Opening it in a field**: a check that the computer is there (`list_tools`, no text), every time, except in private fields (`S:412-446`).
- **The microphone, Ask**: sound, only while the square shows (`S:634-675`), to your computer. When it ends, the words heard and the text around the cursor: up to 1,000 characters before it, 2,000 of a selection and 1,000 after (`S:535-540`). On Android also the name of the app (`S:828-831`); the iPhone sends none (`iS:620`).
- **Rewrite**: the text, and the same text around it (`S:861-872`).
- **What is typed is never sent.** Nothing goes until a button is pressed.
- It goes to **your computer only**, over a connection that knows the computer by its certificate (`KeyboardClient.kt:36-59`). The computer does the listening, and asks your Everyday model to write up a dictation or a rewrite (`crates/jatayu-service/src/domains/writing.rs:490-533, 553-567`) and the assistant to answer an Ask, so the words and the text around them do reach that model, wherever it is.
- The computer keeps each request in the vault's history of writing help (`writing.rs:511-533`). An Ask also stays as a conversation in the assistant's history (`crates/jatayu-service/src/agentwrite.rs:9-11, 163-166`).
- **Ask can only read.** It cannot send, change or delete anything, use the web or make a picture, and takes four steps at most (`agentwrite.rs:49-60, 157-159`). It never sees Money, Health, Files or Screen time (`agentwrite.rs:129-132`; `crates/jatayu-core/src/domain.rs:76`).
- The keyboard's key to the computer opens nothing but this, and removing the phone ends it (`crates/jatayu-server/src/auth.rs:768-822`; `crates/jatayu-service/tests/keyboard.rs`).

### What it never reads

In a private field it only types, and says so with a lock: **"Voice and Ask are off in private fields"** (`S:421-425`; `iS:404-411`; seen). The microphone goes too. Private is (`V:11-61`, Android):

- a password field;
- any field that opens on digits: numbers, telephone, dates;
- incognito tabs, and apps that ask not to be learned from;
- fields that ask for no microphone;
- a field whose hint, label or name says code, PIN, card number, CVV, IBAN, social security, recovery phrase and the like. English only.

On an iPhone: passwords, one-time codes, card fields and fields that open on digits (`iS:866-888`). iOS puts its own keyboard over passwords, telephone and card numbers, and does not say that a tab is private, so do not claim incognito for the iPhone (`docs/mobile.md`, "Private fields"). It is also off while the phone is locked: "Unlock this phone to use Jatayu" (`S:424`).

A field that says nothing about itself cannot be known for private. Say “password fields”, not “anything private”.

### Without the computer

The keys all work. The microphone, Ask and Rewrite do not: "Can't reach your computer" for four seconds, and then the buttons again (`S:450-461, 517-522`). With the vault locked: "Unlock the vault on your computer". If it goes while a dictation is being written up, the words as heard stay (`S:836-839`).

### Gestures

| | Android | iPhone |
|---|---|---|
| Move the cursor | Slide along the space bar, at once (`P:346-358`; seen) | Hold the space bar until the letters fade, then slide (`iK:342-347, 380-386`) |
| Numbers | Hold a letter of the top row (`P:314-321`, `L:59`; seen) | **No**: the 123 key only |
| Full stop | Space twice after a word (`S:314-327`) | The same (`iS:767-783`) |
| All capitals | Shift twice quickly (`P:430-441`) | The same (`iK:474-486`) |
| Delete | Hold: letters, one after another (`P:329-334`) | Hold: letters, then whole words (`iK:354-362`) |
| Wrong letter | Slide to the right one before letting go (`P:359-369`) | The same (`iK:387-396`) |

Sentences start with a capital by themselves (`S:369-373`). A space after a symbol goes back to letters (`P:410-415`); on an iPhone so does an apostrophe (`iK:454`).

### Limits

- **No autocorrect, no suggestions, no swipe typing, no emoji key**; the keys are English (`L:57-77`; `docs/mobile.md`).
- A dictation ends by itself after 15 seconds of quiet, or at three minutes (`crates/jatayu-service/src/speech/dictate.rs:37-39`). A short pause does not end it, as it can on the computer.
- Pressing a key, or touching the text elsewhere, stops the dictation: the words stay as they are and are not written up. "Stopped: the cursor moved" (`S:751-760, 798-804`).
- A request to Ask is not edited before it goes: what was heard is what is asked.
- Tapping Rewrite in an empty field: "Select some text, or put the cursor after it" (`S:854-857`).
- With nothing selected, a text of more than 500 characters is taken from the middle of a sentence, so select it (`S:852`; `iS:639`).
- The iPhone's microphone is a page inside the keyboard, which Apple does not promise will work; when no sound comes, the keyboard says so (`iM:1-9, 109-120`).
- It needs a speech model and an Everyday model on the computer (`docs/mobile.md`, `ui/src/help/voice.md`).

### Both phones

The same buttons, words and order, and nearly the same words in the bar. The differences are in the gestures above, Full Access, "Unlock this iPhone", and that an iPhone cannot open Jatayu from the keyboard, where Android's "Tap to open Jatayu and connect this keyboard" does (`S:426`, `iS:8-10`). The look differs: the iPhone's keys are Apple's. This rig films Android's only.

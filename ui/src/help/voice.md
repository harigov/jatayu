---
title: Voice and dictation
about: Talk to Jatayu, type by voice, and have things read aloud.
group: What Jatayu does for you
order: 6
related: assistant, ai-models, search-and-shortcuts, privacy
words: speech, microphone, speak, dictation, voice typing, speech to text, text to speech, read aloud, hands free, wake word, hey jatayu, siri, whisper
---

You can talk to Jatayu and hear it answer, type by speaking in any app, and have mail, stories and briefs read to you. Each needs a speech model, a voice, or both.

## What you need

| To                        | Set up in [Settings → Models](settings:models)    |
| ------------------------- | ------------------------------------------------- |
| Talk to Jatayu            | A speech model, a voice and a model for answering |
| Type by voice             | A speech model                                    |
| Call Jatayu by name       | The same, with a speech model on this computer    |
| Have something read aloud | A voice                                           |

On a phone that keeps its own vault, the phone’s own speech recognition and voice are used until you choose others.

Models that run on your computer keep the sound on it. With a provider, the audio or the words are sent there.

## Choosing your models

The quickest way is **Speech and voice together**, at the top of **Speech** in [Settings → Models](settings:models). Choose a **Size**, then press **Download** to fetch what is still missing. You can change the speech model or the voice afterwards.

| Size   | Speech model and voice                      | What it needs                                      |
| ------ | ------------------------------------------- | -------------------------------------------------- |
| Small  | TinyASR and Phonon                          | Any processor, and under half a gigabyte of memory |
| Medium | Cohere Transcribe Nano and Chatterbox Turbo | Best on a graphics card with 3 GB free             |
| Large  | Cohere Transcribe and Maya2                 | Best on a graphics card with 6 GB free             |

Medium and Large also suit a Mac with an Apple chip.

If you set a **Language**, a size picks what works in it. For French, Medium and Large speak with Zonos3-mini. For Telugu or Hindi, Medium is TinyASR and Zonos3-mini, and Large is TinyASR and Maya2.

- **TinyASR** hears one language at a time, out of 73, Telugu among them, and takes about 120 MB of memory. Choose your **Language** and download it. With no language chosen, it works out which of your downloaded languages you are speaking.
- **Cohere Transcribe** and **Nano** hear 14 languages. Telugu isn’t one of them.
- **Chatterbox Turbo** is one lifelike voice that can laugh and sigh when Jatayu answers you. It speaks English.
- **Zonos3-mini** speaks 43 languages in 27 voices, two of them Telugu and two Hindi. It doesn’t laugh. Choose a voice made for your language: it sounds best there.
- **Caramel-2** is a woman and a man who change their tone with what they say. It speaks English.
- **Maya2** speaks English and ten Indian languages, Telugu and Hindi among them, in ten voices that can laugh and sigh. It is the largest: it needs a graphics card to keep up with a conversation.
- **Parakeet**, **Whisper**, **Qwen3-ASR** and the voices **Phonon** and **Kokoro** are there to choose too.

**Phonon** and **Kokoro** speak English only. The first time a model runs on a graphics card, it can take up to half a minute to get ready. That happens once.

## Talking to Jatayu

In the assistant, press **Talk to Jatayu**, the microphone beside the message box. Stop talking for a moment and it answers; if you go on, it waits for the rest. Talk over an answer to interrupt it. Say you’re done, press **Esc** or choose **End voice chat** to stop. Some questions can be answered aloud with yes or no; others wait for your click or tap.

While your computer is locked, you can’t start talking to Jatayu, and locking it ends a conversation. In the phone app, a conversation goes on with the screen off. In a browser it stops when the screen locks.

To talk from any app, turn on **Talk to Jatayu from anywhere** in [Settings → Keyboard & voice](settings:keys). Then press **Ctrl+Alt+A** (**⌃⌥A** on a Mac). You can choose **Hold to talk** instead of pressing it on and off.

## Calling Jatayu by name

On a computer, turn on **Answer when you say “Jatayu”** under **Call by name** in [Settings → Keyboard & voice](settings:keys). Say “Jatayu” and what you want. The name is listened for on your computer, and nothing said without it is kept or sent. It never listens while your computer is locked. On Linux and a Mac it stops while another app uses the microphone, unless you turn off **Stop listening during calls**. On Windows, Jatayu can’t tell that yet, and the switch isn’t there.

## Typing by voice in other apps

On a computer:

1. Put the cursor where you want the words.
2. Press **Ctrl+Alt+M** (**⌃⌥M** on a Mac) and speak.
3. Stop talking for a moment, or press it again.

To pause and think without it finishing, set **Type it when you stop talking** to **Never** in [Settings → Keyboard & voice](settings:keys). It then waits for the key, for up to three minutes. With **Hold to talk**, it finishes when you let go.

**Clean up the text** removes ums and false starts and punctuates. It needs your Everyday model; turn it off to type your words exactly. On GNOME, **Type while you speak** needs the extension from [Settings → Screen time](settings:screentime). Log out and back in once. On Windows, a Mac and Linux with X11, words typed while you speak go in as you said them. Turn off **Type while you speak** there to have them cleaned up. If you hold the key to talk, only GNOME and a Mac type while you speak. On KDE and other Wayland desktops, words show in a corner and are typed when you finish. Your computer may ask once to allow the shortcut and pasting. A desktop that gives no system-wide key has no voice typing; see [keys that work in other programs](help:search-and-shortcuts#keys-that-work-in-other-programs).

On a phone, use the [Jatayu keyboard](help:voice#the-jatayu-keyboard-on-a-phone).

## The Jatayu keyboard on a phone

It has the keys you know, without autocorrect, suggestions or swipe typing, and adds three buttons that work in any app:

- **The microphone.** Tap it, talk and tap it again. Your words go in, tidied up.
- **Rewrite** improves what you selected, or what you just typed. You see the new text before you press **Replace**.
- **Ask** answers a question you say aloud, such as when you’re free on Thursday. Press **Insert** to put the answer in. It can only look things up, and never sees Money, Health, Files or Screen time.

To set it up, open [Settings → Keyboard & voice](settings:keys) on the phone, press **Set up keyboard** and allow the microphone. Then press **Keyboard settings** and turn on the Jatayu keyboard. On an iPhone, turn on **Allow Full Access** too. Then switch to it with the globe or keyboard button under the keys.

The three buttons need your computer to be on and reachable, with your vault unlocked. Nothing you type is sent until you press one of them, and in password fields all three are off.

## Listening

Choose **Listen** on a story in the [Feed](help:feed), **Listen** on a brief, or **Listen to this message** in [Mail](help:mail). **Listen to a summary** reads a short account of a conversation. In the player you can skip a sentence, change speed, set a sleep timer or press **Ask about this**.

## When it mishears you

- On a computer, under **Microphone** in [Settings → Keyboard & voice](settings:keys), record your voice and turn on **Only listen to my voice** to leave out other people and the television.
- **Stronger noise filter** helps in a noisy room.
- Add names under **Words to spell right** in [Settings → Models](settings:models). The Cohere speech models can’t be told them.
- To fix how Jatayu says a word, add it under **Pronunciations** there, or correct it while you talk.

These filters don’t affect meeting recordings. For those, see [Meetings](help:meetings).

## What Jatayu does here

It listens only when you start it, or for its name if you turn that on, and never while your computer is locked. A conversation is kept with your other chats. What you type by voice is saved in your vault. What’s sent to a provider is listed on the [privacy page](help:privacy).

## Questions

**Why does the shortcut do nothing?**
Your computer may not have accepted it. Set another in [Settings → Keyboard & voice](settings:keys).

**Why can’t I talk to Jatayu?**
Talking needs both a speech model and a voice. Also allow the microphone when asked.

**Can my phone use its own speech?**
Yes. Choose it under **On this phone** in [Settings → Models](settings:models). It applies to that phone only.

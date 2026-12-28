---
title: Search and shortcuts
about: Find anything, add things by typing, and work from the keyboard.
group: Start here
settings: keys
order: 3
related: home, mail, tasks, assistant
words: keys, hotkeys, command palette, quick add, find, cmd k, ctrl k, search operators, cheat sheet, keybindings
---

The bar at the top of the window finds things and does things. Type in it to narrow the list you’re looking at, to run a command, or to put something away before you forget it. Most of what you do often also has a key.

## Searching the app you’re in

Click the bar, or press **/** or **Ctrl+F** (**⌘F** on a Mac). What you type narrows the open app, and each app keeps its own search. **Esc** closes the list under the bar, a second press clears the search, and a third leaves the bar.

Home, Calendar, Health, Practice and Assistant have no list to narrow, so there the bar takes commands. On a phone, tap the search button, and **Cancel** to close.

## Finding a command

Press **Ctrl+K**, or **⌘K** on a Mac, and type what you want to do, such as “new note”, “lock” or “quiet hours”. Use the arrow keys and **Enter**. A page of [Settings](settings:general) comes up by the name of anything on it.

To open Jatayu with the bar ready while you’re in another program, press **Ctrl+Shift+Space**. Change that key in [Settings → Keyboard & voice](settings:keys).

## Adding things from the bar

Depending on what you type, the bar offers to:

- **Add a task**. It reads `#travel` as a tag, `!high` as priority, `~1h30` as the time it takes and `@fri` as the day.
- **Add a note**.
- **Log** a tracker, such as `mood 7/10`. A new name starts a new tracker.
- **Add an event**, when the words name a day or a time. Your AI provider reads the line, and the event is saved right away.
- **Add to** a shelf in the Library, which looks the title up.
- **Follow** a web address in the Feed.
- **Ask Jatayu**. This sends your words and what’s on screen to your AI provider.

## Searching mail

Plain words search your mail. You can also narrow it:

| Type               | To find                                                             |
| ------------------ | ------------------------------------------------------------------- |
| `from:ana`         | Mail from somebody (also `to:`, `cc:`, `subject:`)                  |
| `is:unread`        | Unread mail (also `is:read`, `is:starred`)                          |
| `has:attachment`   | Mail with a file (also `has:invite`)                                |
| `in:inbox`         | One folder (also `label:`, `category:`)                             |
| `after:2026-11-03` | Mail since a date (also `before:`)                                  |
| `newer_than:7d`    | The last 7 days (`m` for months, `y` for years; also `older_than:`) |

## Keys worth learning first

| Key                  | What it does                                                                                  |
| -------------------- | --------------------------------------------------------------------------------------------- |
| **Ctrl+K**           | Find a command                                                                                |
| **/**                | Search this app                                                                               |
| **C**                | Make something new                                                                            |
| **G**, then a letter | Go to an app: **M** Mail, **T** Tasks, **C** Calendar, **N** Notes, **J** Journal, **O** Home |
| **G** then **V**     | Open [Activity](help:activity)                                                                |
| **J** and **K**      | Next and previous in a list                                                                   |
| **E**                | Archive in Mail, complete in Tasks                                                            |
| **#**                | Delete                                                                                        |
| **Z**                | Undo, while Undo is offered                                                                   |
| **A**                | Ask Jatayu about what’s on screen                                                             |
| **Ctrl+\\**          | Show or hide the sidebar                                                                      |
| **Ctrl+,**           | Settings                                                                                      |
| **Ctrl+L**           | Lock this screen                                                                              |
| **Ctrl+Shift+L**     | Open [Sessions](help:sessions)                                                                |
| **Ctrl+Shift+D**     | Done with this step of a session                                                              |

On a Mac, use **⌘** where this says **Ctrl**. Single letters work only when you’re not typing in a field. Press **Esc** to stop writing first.

## Seeing every shortcut

Press **?**, or **Ctrl+/**, to open **Keyboard shortcuts**. It lists the keys that work on the screen you’re on, and **Find a shortcut** narrows the list. You can also point at many buttons to see their key.

**?** as a key opens shortcuts. The **?** button at the top right opens Help, as does **F1** (**⌘?** on a Mac). On a phone, **Help** is under **More**.

## Rewriting text in other programs

Select text in any program on your computer and press **Ctrl+Alt+Space** (**⌃⌥Space** on a Mac). Then choose, or press the number:

1. **Improve this**
2. **Correct grammar**
3. **Make it concise**
4. **Ask Jatayu** does what you wrote in the selection. Type what you want above your text, such as “make this firmer, and ask for a date”, and select both. One line on an empty page works too.

The new text replaces your selection at once. To go back, undo it in that program, with **Ctrl+Z** (**⌘Z**). What you select is sent to your AI provider, unless the model runs on your computer.

This needs a computer. On a phone, use the [Jatayu keyboard](help:voice#the-jatayu-keyboard-on-a-phone). A browser has no rewrite.

## Keys that work in other programs

On a computer, four keys work everywhere: opening Jatayu, writing help, voice typing and talking to Jatayu. Writing help, voice typing and talking each have a switch and a shortcut on their tab in [Settings → Keyboard & voice](settings:keys). To change a key, click the shortcut and press the new one. **Esc** cancels. Some Linux desktops keep these keys themselves, and you change them in the system’s keyboard settings.

On Wayland, these keys need a desktop that gives them, such as GNOME, KDE or Hyprland. Elsewhere there are no switches for writing help, voice typing or the talk key, and **Try it** still starts a conversation. To open Jatayu with a key there, add a system shortcut that runs the command shown in [Settings → Keyboard & voice](settings:keys). See [Voice and dictation](help:voice).

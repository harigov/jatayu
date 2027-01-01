# Settings: where things go, and how they are drawn

Status: built, December 2026.

Settings had grown to 26 pages in two groups. The search engine was the second
section of the third tab of Assistant, one kind of choice was a dropdown on one
page and buttons on the next, and a description was either an essay or missing.
This is the layout and the rules that replaced it. The list itself is code:
`ui/src/lib/settings/settings-map.ts` (groups, pages, tabs, old names, search) and
`settings-shown.ts` (which pages, tabs and sections a window offers).

## Adding a setting, in order

1. Choose its page from the table below. A new page or tab goes in
   `SETTINGS_PAGES`; a new page also needs its id in `SETTINGS_TABS` and its
   component in `settings-pages.ts`.
2. Draw it with a row from `ui/src/components/settings/`, in a
   `SettingsSection` with a title.
3. Add it to `SETTINGS_ENTRIES`, with the other words somebody would type. `at`
   is the section's title, letter for letter.
4. If only some windows have it, say so in `settings-shown.ts`: a page in
   `settingsTabShown`, a tab in `settingsPartShown` (the page filters its tabs
   with the same function), a section in `sectionShown`. Otherwise search
   leads to something that is not there.
5. If a page or a tab was renamed or moved, send the old name on in
   `settingsPlace`.
6. Look at it at phone width and on a desktop. From `ui/`,
   `node scripts/phone/check.mjs --apps settings` opens every page listed in
   `scripts/phone/scenarios/settings.mjs`; add `--desktop` for the second.

`settings-map.test.mjs` fails when an entry or a link names a page, tab or
section that does not exist. Nothing checks the rules on placing, controls and
words below: those are for whoever writes the change, and whoever reviews it.

## Where a new setting goes

| Group           | What it holds                                                                                        |
| --------------- | ---------------------------------------------------------------------------------------------------- |
| _(no heading)_  | The app itself: General, Appearance, Notifications, Keyboard & voice                                 |
| You             | Who you are and what you sign in to                                                                  |
| AI              | What several apps lean on: Models, Web search, AI features, the Assistant and its pages, Connections |
| Apps            | What one app does, in that app's page                                                                |
| Security & data | The lock, the devices, the copies, the way out                                                       |

- **By what it is about, not by who reads it.** The search engine is Web
  search's, though the assistant uses it most.
- **Something several apps rely on is not any one app's.**
- **Activity is for answering and looking back; Settings is for choosing.** No
  history on a settings page, no settings on Activity. Activity is a page of its
  own behind the bell, not in the rail, though the map still knows it (`elsewhere`)
  so that old links and search reach it. How long it is kept, and clearing it,
  are Settings → Security, section **Activity**.
- One home each. Another page that needs it gets a `LinkRow`, never a copy.
- A page with one tab to offer draws no strip. At most five tabs.
- A page is hidden only when nothing on it could be set here. Otherwise hide
  the rows that need what is missing. Say why only where somebody would look
  for it and find nothing (sharing on a phone, a password on a vault without one).

## One way to draw each kind

`ui/src/components/settings/`. A page needs no CSS of its own for any of these.

| Kind                                                | Component                                                           |
| --------------------------------------------------- | ------------------------------------------------------------------- |
| A titled card of rows                               | `SettingsSection` (`plain` when what is inside draws its own cards) |
| On or off                                           | `SwitchRow`, always. `mixed` when it covers several and they differ |
| One of a few                                        | `ChoiceRow`: it picks segments or a menu itself                     |
| One of a few, each with facts or buttons of its own | `PickRow` (engines, local models)                                   |
| Several of a list                                   | `.set-ticks`, under a `.set-group` label                            |
| A number                                            | `NumberRow`, with its unit; `live` on a page with a Save            |
| Words                                               | `TextRow`                                                           |
| A key or a password                                 | `SecretRow`                                                         |
| A list typed in one by one                          | `ListEditor`                                                        |
| Do it now                                           | `ActionRow`; `danger` asks first with `ConfirmDialog`               |
| Elsewhere                                           | `LinkRow`                                                           |
| To read                                             | `FactRow`                                                           |
| To copy into another service                        | `CopyRow`                                                           |
| A day or a time                                     | `DateField` or `TimeField`, never the browser's own                 |
| A thing you made (a template, a skill)              | `ThingRow`: press it to edit, the rest in its ⋯                     |
| Words most people skip                              | `Fold`: a line with a chevron, open in place                        |
| Rarely needed                                       | `Advanced`, last in its card                                        |
| Anything else                                       | `SettingRow` round it, or a `.set-pad`                              |

A row that depends on another is `child`, and is not drawn while the other is off.

## Words

- Sentence case. A label names the thing: "Lock after", "Safe websites".
- A hint is one line, 90 characters at most, and only when the label leaves a
  question. No hint repeats its label.
- Longer goes in the (i) (`info`), 45 words at most. Two or three plain sentences.
- What leaves the device, what costs money and what makes the vault less safe
  is in the hint, never only in the (i).
- No page intro: the line under the title is `about` in the map.
- "The assistant" or "Jatayu", not "it", in a label. No dashes as asides.

## Saving

A choice, a switch and a number save as they are changed; words save on leaving
the box. A Save (`SaveBar`, pinned, and drawn only while there is something to
save or to say) is only for fields that must be right
together: Models, Backup's destination, mail categories, Feed, Meetings, Mail
writing, a brief, a template, a routine, an account. A page does not mix the two,
except for a form inside a card with its own button.

The assistant's settings are one record spread over several pages. They are
changed only with `agent.change({ field })`, which puts one field on what is
stored; never with a page's copy of the whole.

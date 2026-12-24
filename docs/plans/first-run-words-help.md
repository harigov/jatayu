# The first run, the words, and help

Built on 2026-12-24, before the public announcement. The owner asked for three
things: a setup made for setting up, like a new Mac or Windows machine, and done
in ten minutes; one name for each thing, explained where it isn't obvious; and
documentation for every part of the app behind a **?**, which the assistant can
read too. Two outside reviewers read the plan twice. What was taken from them
and what was not is at the end.

This note replaces the flow in [onboarding.md](onboarding.md). The interview
and the setup record described there are still how they work.

## The first run

`components/onboarding/`, driven by `lib/onboarding/`. One frame (`Stage.svelte`)
for every screen: a mark, a title, a line, the choice, and a bar with Back, the
quiet way past, and one filled button.

1. **Value first.** A question is asked only when its answer makes the first
   morning better. Themes, devices, backup, feeds and the interview moved to
   **Get more from Jatayu** on Home (`lib/onboarding/more.ts`), each shown only
   while it would do something, with how long it takes.
2. **It is its own screens, over the same stores.** `lib/accounts/mailbox.svelte.ts`
   and `lib/models/connect.ts` hold what connecting a mailbox and a provider
   takes; the first run and Settings → Accounts both use them. Nothing from
   Settings is drawn inside setup.
3. **An address is asked for, not a provider.** `new-account.ts` works out who
   runs it, and shows that provider's way of making an app password.
4. **Consent is on its own screen, with the provider's name in it.** Connecting a
   mailbox grants nothing. "Let Jatayu work with your mail?" says what is sent
   and to whom, and sending stays the person's. Other AI tools get nothing from
   a newly added account until it is turned on in Settings → Accounts.
5. **One choice of provider sets every kind of work it can do**, and turns the
   assistant on. Choosing a second one goes back to the settings from before the
   first (`startFrom`).
6. **A recovery code for a personal vault**, not only a server's. The README used
   to say a password can't be recovered. A vault from before is offered a code
   once, on Home (`RecoveryOffer.svelte`).
7. **Setup can be run again** from Settings → General. It adds and removes nothing
   already there.

The order is password, recovery code, you, apps, accounts, AI, morning, goals.

What it can't promise: nobody has timed it with a real Gmail account and a new
OpenRouter account. **Outlook needs an app registered with Microsoft, and
changing a Google calendar needs one verified by Google.** Until the project has
its own, the first is put off to Home and the second is read-only.

## The words

[words.md](words.md) is the ruling: a voice, and one word for each thing.
`ui/scripts/words.mjs` takes every sentence out of the interface, and
`words.test.mjs` refuses the ones the guide rules out. Labels changed; ids,
routes, saved settings, shortcuts and stored values did not: the app called Tasks
is still `todo`, and Home is `overview`.

A word a newcomer can't guess has an (i), 45 words at most. There are few on
purpose: a better label comes first, then a line under the title.

## Help

- One Markdown file a page in `ui/src/help/`. The head says which app and which
  pages of Settings it is for.
- The interface reads them in `lib/help/pages.ts`; the assistant has the same
  files compiled in and searches them with `search_help`
  (`jatayu-assistant/src/tools/help.rs`). The ranking is written twice, once in
  each language: change both.
- The **?** opens on the page for what is on screen. F1 and ⌘? do the same,
  before the vault is open too. On a phone it is a row in More.
- `help.test.mjs` holds that every app and page of Settings has a page, that
  every link and "Settings → X" goes somewhere by its right name, and that
  plain questions find the page that answers them.
- **Change a feature, change its page.** The assistant answers from it.
- `privacy.md` has the one list of what leaves the computer. Other pages link
  to it.

## Taken from the reviews, and not

Taken: accounts before AI, so the brief has something in it; the consent screen;
saying a subscription is not an API key; a recovery code for everybody; Outlook
put off; quiet hours in the same breath as the brief; speech downloads off unless
asked for; fewer (i)s.

Not taken: leaving out the morning and goals screens (they are what make day two
different from day one), a dozen help pages instead of one for every product, and
calling Karma "Progress".

Left for later on purpose: rearranging Health, new toolbars for the brief and
the player, filters in Quick cleanup, and importers for other apps.

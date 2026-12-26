# Within reach: contacts, meals, sessions and wide screens

Built in December 2026, for 1.0.0-beta.4. Reviewed before it was built by two critics, one for the
product and one for the interface; what they changed is at the end.

Four things worked and were hard to use. Contacts from a phone were behind a switch three levels
down in Settings. A meal could be logged from one page of one app, in a form of nine fields that
knew packaged food and gave up on a photograph. Sessions opened in a drawer when everything else in
Tasks opens in the column on the right. And on a wide monitor some pages stood in the middle and
others against the left edge.

The test for each: **somebody who has never been told finds it where they already are, and the first
screen asks for one thing.**

## 1. Wide screens

**Fault.** Every page is a column in the middle of its pane (`--page-w`, 76rem), except those marked
`narrow` (46rem), which started at the *left edge of the wide column*, and pages of writing, which
started at the left edge of the pane. At 2560 pixels Medications, Conditions, Records and Practice
stood about 230 pixels left of the middle, and a note 800. The rule was written down ("never in the
middle: a title must not jump on the way from Home to Settings"), so everybody kept to it.

**Rule now.** *A page stands in the middle of its pane, whatever its width, and its title, its
buttons, its content and its foot share the same two edges.*

- `narrow` is a narrower column in the middle. `.column-page:has(.page-column.narrow)` sets `--page-w`
  to `--page-narrow`; the title row follows, because it takes its sides from `--page-pad`. `--page-end`
  is gone. This is one rule for every app, so Settings and the Assistant's lists come to the middle too.
- **Within one app a title doesn't move from tab to tab.** Health's Medications, Conditions and
  Records take the 76rem column of the other Health pages, and so do Lab trends and Screen time's
  Categories. In that column a form opened in the page stops at `--page-narrow`.
  - Medications: *Due today* and *Medications* across the whole column; *Timing slips* and *The last 30
    days* side by side where there is room for both.
  - Conditions: cards in a grid whose cards keep a sensible width, so one condition isn't a banner.
  - Records: rows, with provider, kind and date in line.
  - Practice is narrow, so it stays so, in the middle, its reading pages included. A decision under way
    is the one wide page: the situation stands beside its questions.
- **Writing** (a journal entry, a note, a proposed note) is a column of `--measure` in the middle of
  what is left of its pane once a side column is open. The row over it, the formatting bar and the
  word count stand on the same edges.
- On a phone nothing changes: every page is the width of the screen.

## 2. Sessions

**Fault.** "Sessions" in the Tasks sidebar was the only row that didn't open a page: it raised a pane
over the right edge, and the row wasn't shown as chosen. A saved session was looked at in one screen
and edited in another, with Cancel and Save; steps moved up one at a time, and the form showed six
controls a step.

**Now.**

- **Sessions is a page in Tasks**, like Goals and Experiments: under way, today, saved, ready-made.
  "Walk me through…" is the field at the top, **Start a clock** is there too, and + makes a new one.
- **A session opens in the column on the right**, as a task does, anywhere in Tasks: from the Sessions
  page, and from Start on a task in Today. Over it is one row: its name, **Start**, and a ⋯. In any
  other app there is no such column, and it opens in the pane over the right edge, which now holds one
  session and not the list. Only with Tasks turned off, where there is no page of them, is the list in
  the pane. On a phone it is a page of its own.
- **The column belongs to whatever was pressed last.** Pressing a task gives it the column, and the pill
  in the top bar keeps the session, with its step and its time. Pressing the pill brings it back.
- **Looking at a saved session and changing it are one screen.** Its steps are a list to read. The name
  is changed in place. Pressing a step opens that step's fields under it (how it's done, minutes, a break, ask);
  the others stay shut. Steps are dragged, or moved with **Move up** and **Move down** in the open step, or with Alt and the arrow keys. What sort
  it is and how many rounds are two quiet facts under the name. It is saved as you go, and what is taken out
  comes back with **Undo**. A new one isn't kept until it has a name and a step.
- **This time only.** A saved session's page changes the saved session, and says so. **Change today…** is
  for this time only, and is what a session under way offers. The two are never on one screen.
- A workout's steps are Health's: it is shown, and its ⋯ has **Edit in Health**. A ready-made or written-out
  one is shown with **Save to do again**.
- One under way says **Go on** in its row, and its ⋯ has **Edit** for what is saved.
- **The shortcut and the pill**: something under way opens where you are; nothing under way goes to the
  Sessions page.
- Escape shuts an open step, then the column. A session deleted on another device while it is open shuts
  its page and says so; one changed there is read again, unless something here is still unsaved.

One store and one set of screens: the column and the pane are two frames round the same component
(`SessionBody`), chosen by `sessions.docked`.

## 3. Meals

**Faults.** (a) One way in: Health, Nutrition, +. (b) The form asked meal, day, time and name before food.
(c) Food search is a table of ingredients and packaged products, so "Tandoori pizza" from the place on the
corner found nothing. (d) A photo failed for five separate reasons, all told as "Couldn't read the photo",
and then it was thrown away: only the Everyday model was asked, even one that can't see; an answer written as
text rather than through the tool was refused; "150 g" wasn't a number; HEIC wasn't decoded; nothing
recognised was an empty list.

**Now: say it or show it, then correct it.** One sheet, *Log a meal*, opened from anywhere, in three states.
**Save is in all three**: nobody waits for a model with a fork in their hand.

1. **Ask.** One box, *What did you eat?*, for words, a photo, or both. A phone has **Take a photo** and **Choose a
   photo** above it, and the keyboard waits; a computer takes a picture by paste, drop or **Add a photo**.
   - Before anything is typed: **Usual and recent**, the meals and foods you have at this time of day. A meal is
     logged by one press, with **Undo**.
   - While typing, your own foods come first, then **Add “tandoori pizza, 2 slices”** (*Jatayu estimates the
     foods and calories*), then the food tables. Enter takes the first row. So "oatmeal", logged forty times,
     costs no model and works on a plane.
   - **Look up a barcode**, by its number, and **Make a food** are at the foot. The phone's scanner reads only the codes for pairing, so scanning a packet is for later.
   - With no AI set up the same box is the food search, and the row is **Save “tandoori pizza, 2 slices”** with
     its calories to be added.
   - It says where the words and the photo go: *Jatayu sends this to OpenRouter.*
2. **Looking.** "Looking at your meal…", with the words and the photo on screen. **Cancel** goes back with both.
   **Save now** closes the sheet, and the foods are filled in behind it.
3. **Check.** The foods, each in the units people count in ("2 slices", with − and +; steps of 10 for grams; the number
   can be typed), with its energy, and the meal's calories, carbs, protein and fat.
   - Where Jatayu isn't sure, the row says why and offers what else it could be: **Chicken tikka pizza**,
     **Paneer pizza**. One press swaps it, with its numbers.
   - Under the list, *Fix or add anything…*: "it was paneer, and only one slice". It is estimated again from the words, the
     photo and what is on the list, which stays on screen, and what you corrected by hand is kept.
   - **Add a food** searches, for those who want the label, and offers the usual meals, whose foods it adds.
   - A photo can be added here too. **Add the foods in it** has Jatayu look at it; without that it is kept with the meal.
   - Meal, day and time are one line, guessed from the clock, or from when the photo was taken: **Dinner · Today, 7:40 PM**.
     Pressing it opens the fields. Name, note, supplements, and each food's numbers and vitamins are under **Details**.
   - A meal logged earlier opens here, with **Delete** in its ⋯.

**There is always an answer.** The model is told to give its best guess with the alternatives, never an empty list for
food. If the picture isn't food: "That looks like a laptop on a desk, not food. Try another photo, or say what you ate."
If no model can see pictures, the photo is kept, and the foods are estimated from the words, which *Check* says; with
no words, the box asks for them. With no signal the meal is saved as it stands.

**A meal with no foods yet** is one row in Nutrition with **Fill in the foods**, and the day says "1 meal isn’t counted
yet" beside its totals, there and on *Eaten today*, so that 433 of 2,000 calories is never read as the whole day.

**Asked in turn.** A picture goes to the Everyday model, then the Fast one, then the Deep one, passing over any known not to
see. The first of them being on this computer settles it: a picture is then never sent anywhere else. *Check* says who read
it. `seeing::ask` is the one helper; Files' descriptions and supplement labels use it. Lab pages and check-ins keep their one
model for now, since what they do on a refusal is deliberate.

**The way in.**
- **Log a meal** on the *Eaten today* card, which is there before the first meal of the day as well as after; on Health's
  Overview, whose + is a menu of **Log a meal** and **Add a reading**; and on Home, whose **Log** now offers a meal and a habit.
- *Log a meal* in the command bar, from anywhere.
- The assistant could already log a meal from words or a photo in a chat.

**Contract.** `estimate_meal { words, photo, change, items }` answers `{ name, saw, by, unseen, items: [{ item, choices }] }`.
`estimate_meal_photo` stays for older apps, answered by the same code. FoodData Central's survey foods (dishes as they are
eaten) are added to the search, for people with no AI.

## 4. Contacts from a phone

**Fault.** The switch was in Settings, Keeping in touch, Contacts on this phone. Nothing led there. And somebody who pairs a
phone with a vault on a computer, which is most people, never sees setup at all.

**Now**, one store (`phoneContacts`) and one component (`PhoneContactsRow`) in four places:

- **Setup, on a phone**: a row on the accounts screen, under the iPhone's calendars, with one line of why: *Birthdays, who to
  catch up with, and addresses when you write.* That screen is shown on a phone even if neither mail nor the calendar was
  chosen.
- **After pairing a phone**: *On this phone*, once: contacts, the iPhone's calendars, and health data.
- **Library, Contacts**, where people look for people: with none, the empty page is the offer; with some, a row in the ⋯.
- **Settings, Accounts**: a section, *On this phone*, with contacts and calendars. Settings search finds it by either.

Turning it on turns Library on, where Contacts is, and says so. Then it says how it stands: "243 people added", "12 people
added. This iPhone shares only some." with **Choose more people**, "There are no contacts on this iPhone", or that the phone
said no, with **Open iPhone settings** or **Open phone settings**. On a computer, and in a browser on a phone, the empty
Contacts page says how: "To add your phone’s contacts, open the Jatayu app on your phone and go to Library, then Contacts."

## 5. AGENTS.md

`AGENTS.md` sends an agent to the right document, and an agent in a hurry reads none of them. A section, **Patterns**, of about
fifty lines says what holds everywhere: where code goes, a page's edges, the column on the right, phones, asking a model, and a
table, "Before you write a … use …". `docs-paths.test.mjs` checks that every path in it exists. *Edges* in the design language
is rewritten, and old notes that say otherwise are marked.

## Platforms

| | Desktop (Linux, macOS, Windows) and web | Phone apps (iPhone, Android) | Phone, in a browser |
|---|---|---|---|
| Widths | the middle of the pane, from 900 px to an ultrawide | unchanged | unchanged |
| Sessions | a page and the right-hand column in Tasks; the pane elsewhere | a page, and a page of its own; the lock screen as before | as the apps, with no lock screen |
| Meals | paste, drop, or choose a file; a barcode by its number | camera and photo library; a barcode by its number; no keyboard until asked | camera and library through the browser |
| Contacts | a sentence that says how | the row; "some people" and refused states | the computer's sentence |
| HEIC | through the picture's preview, or a JPEG made by the webview where it can | the system hands over a JPEG | as the apps |

## What the reviews changed

Both found the same large hole: a paired phone never sees setup, so contacts would have stayed hidden from most people. Hence
*On this phone*. Both said Save must never wait, that a day with uncounted meals must say so, and that who a photo goes to must
be named. Both said to put every `narrow` page in the middle rather than keep two rules.

| Point | Kept | Not taken, and why |
|---|---|---|
| Pressing a usual meal | logs at once, with Undo | filling the list first: it doubles the presses of the commonest case, and the logged meal opens to be changed |
| Where a session docks | all of Tasks | only the Sessions page: Start on a task in Today would still raise a drawer, which was the complaint |
| Editing today or the saved one | two screens, each says which | one screen that decides by itself: it can't be seen which one is being changed |
| The food tables' dishes | kept in search | dropping them: they are the only dishes somebody with no AI has |
| Home's contacts card | dropped | |
| Logging from a sentence typed in the command bar | dropped; it collides with tasks | |
| A setup screen for contacts alone | dropped, for a row | |
| Start a workout under Health's + | dropped; Training has it | |

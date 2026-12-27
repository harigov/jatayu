# Jatayu launch film: storyboard v4 (checked against the code, Dec 26 2026)

Calm and unhurried. Real app screens from the mock build in the **Dusk** theme
(indigo glass, gold accent: on brand), fictional persona **Sam Weatherby**
(they/them, freelance illustrator, Lisbon; daughter Vera). One 16:9 cut, 3:24.
The 9:16 social cut is still v3's story and does not build on v4's scenes: it is
to be made again once this film is agreed (see the end).

**What v4 changes.** v3 told what Jatayu does and hardly where: nearly all of it
happened in one window on one computer. v4 is the same week and the same cast,
told on every screen Sam has. Each day is on another one, each one knows what the
last one did, and near the end the picture pulls back to show why: one computer
at home that stays on, and every screen open on it.

| | v3 | v4 |
|---|---|---|
| The assistant, introduced | "And one assistant who knows it all." | "And one assistant, on every screen." |
| Roll call | seven apps, two of them on a phone | three beats, all on the computer, so that the phone arrives on Monday |
| Monday, the podcast | on the computer | on the phone |
| Tuesday | the novel, on the computer | a swimming pool's page, in the browser; then the novel, on the iPad |
| Wednesday | nothing | a workout on the phone, then Health on the computer; Jatayu's keyboard in a messaging app |
| Thursday | the card, the notes, an email | the card and the notes |
| Friday | the call | the call, and the last look is at the phone, which begins the next scene |
| After Friday | "Private": the lock screen, three captions | "One home": the screens, the computer they open, the lock that closes them all |
| Pace | 16-frame crossfades, moves of about 0.8 s | a short dip to the film's ground between scenes, moves of 1.3 to 1.8 s, a rest between any two, and every caption still long enough to be read (`video/src/pace.ts`) |

v3's film felt slightly too fast, which made it odd. So everything that moves
takes longer, only one thing moves at a time, and what has to be read stands
still. The film is longer for it.

**The words on screen** are all in `video/src/captions.ts`, to be read as a set.
They were written with two other writers, Claude Fable and Gemini Neon, first
apart and then each over the other's, and then checked against what is true.

Cast: Jatayu (the assistant, voice "J"), Sam (voice "S"), Ana Ferreira
<ana@ferreira.example.com> (Sam's collaborator; Thursday 11:00 "Studio plans"),
Clara Mendes, host of the fictional podcast **Lantern** ("Old ideas for
modern lives"), episode "Seneca and the shortness of life"; Marta Quintela of
Tinta Press, whose picture book Sam is drawing; Inês Duarte
<ines@casaverde.example.com> of Casa Verde Studio, whose proposal is the second of
three.

Film week: Sat 5 Dec (opening), Sun 6, Mon 7, Tue 8, Wed 9, Thu 10, Fri 11.

---

## 1. Open: "Introducing Jatayu", then the morning brief, Saturday
- An intro card: "Introducing" / the gold wing and **Jatayu** / "A private
  assistant for everything you do." Held, then a slow dissolve.
- **Home** rises in, seen whole first: the brief is the wide card at the top, and
  it is being read aloud. J: "Good morning, Sam. Your morning's clear until one --
  a good time to finish the chapter four sketches." The camera settles on the
  headline, which is that sentence.
(True: the morning brief points a due task with no time set aside at a free
stretch: brief.rs. Listen reads a brief: help/briefs.md.)

## 2. Roll call: real apps you use yourself
One caption a beat, each over one real human action, on the computer:
- "Answer your mail." -- "A first look at chapter four" is opened, Marta's answer
  to the first of the sketches.
- "Plan your week." -- a block of time is dragged to its place. It is the week
  after the film's, so that nothing in it argues with Sunday's calendar.
- "Track your health, your money, your screen time." -- the three painted cards.
  Health is first and largest: v3 had one glimpse of it.
(Books and newsletters had a beat of their own here. It went, so that the three
that stay can be read: the podcast and the novel come later in the week.)
No real third-party brands on screen, and no real place anybody could go to.

## 3. The turn
The windows come together into one. "Everything you do, in one place." Sam presses
**Ask**, Jatayu's panel opens beside the mail, and: "And one assistant, on every
screen."

## 4. A week with Jatayu
A small gold day label on each.

**Sunday, on the computer -- the weekly brief.** Home, the weekly brief opened in
its card (**Read**).
J: "Four meetings this week -- Thursday's the big one, with Ana at eleven.
Wednesday evening is free: a good time for bike practice with Vera."
S: "Keep Wednesday evening for Vera." (their words are there to read, in their own
bubble from the panel)
→ "Bike practice with Vera" lands on Wednesday 17:30-19:00 in Calendar.
(True: the meeting count is in the digest; the weekly guidance asks for "time to
block for something with none"; keeping the evening is an offer, and the block is
made after Sam says yes: create_time_block. On Sunday the weekly brief takes the
morning one's place: help/briefs.md. v3's last sentence, about the car insurance,
is gone: Wednesday evening is what the rest of the week leans on.)
The four: Monday 11:00 "Cover review" (Marta), Wednesday 14:00 "Print proofs",
Thursday 11:00 "Studio plans" (Ana) and 15:00 the picture-book pitch.

**Monday, on the phone -- a podcast.** "On your phone, it knows your journal."
Lantern plays in the phone app. Podcast (Clara): "...people love to say the
Stoics were all about control--" Sam presses **Ask**; the episode pauses.
S: "Were the Stoics really all about control?"
J: "Mostly. Though Seneca leans more on time than control. You wrote about
Seneca and time in your journal last month."
(beside the phone: the journal entry, 9 Nov, "Seneca on time": "We guard our money
and give our time away to anyone who asks. I do it too.") S: "Hm. Bring that up
with Ana on Thursday." J: "Added. It'll be on your brief for Thursday." (beside
the phone: that line of Thursday's brief, "To raise: Seneca: time, not control,
with Ana", which is seen again on Thursday) (True: the assistant is told the
playing episode and position; journal full-text search; add_talking_point → "To
raise" on the next meeting with Ana. **Ask** on the player starts exactly this:
help/voice.md.)

**Tuesday, in the browser -- a swimming pool's page.** "In your browser, it knows
your week." The page of an invented pool has two lessons for children, Wednesday
5:30 pm and Saturday 10 am. In Jatayu's side panel beside it, typed: "Which of
these can we make?" Reply: "Saturday at 10. Wednesday at 5:30 is bike practice
with Vera." It is Sunday's block, made on another screen.
(True: the browser's side panel, with the page's name on the message box while the
page is shared: docs/design.md, "The drawer is the browser's own side panel"; what
it sends is in help/privacy.md. The panel's line
while it looks in the calendar really is "Looking through your notes…". It shows
**Choose** buttons and Jatayu presses none of them. NOT claimed: that it watches
the pages you visit.)

**Tuesday evening, on the iPad -- a novel.** "On your iPad, it knows the book."
The Hound of the Baskervilles, chapter II, in the book's own words (Project
Gutenberg no. 2852: capture/scenes/media-book.mjs). Typed: "Remind me who Mortimer
is." Reply: "Dr. Mortimer is a country doctor from Devonshire. He
brought Holmes the old Baskerville legend."
(True: the reader tells the assistant the page and block; search_document. On an
iPad the app is laid out as it is on a computer. NOT claimed: that it avoids
spoilers.)

**Wednesday morning, on the phone and then the computer -- a workout.** "It
remembers every set and what’s next." The last set of five on the phone, **Done**,
how hard it was, **Finish**. The computer comes forward with Health open on the
body, and what was trained lights up on it: "Then it shows you where the work
went." (True: help/sessions.md and help/health.md, "Workouts and your body". The
colours are the app's own estimate of what is tired and what is recovering, which
the help page calls a rough guide. NOT claimed: anything medical, or that it plans
the training for you.)

**Wednesday, 16:40, on the phone -- the keyboard.** "In any app, switch to
Jatayu’s keyboard." In a messaging app that is not Jatayu's, Marta: "Can I call you
on Friday morning?" Sam presses **Ask** on the keyboard and says it: "Am I free on
Friday morning?" The answer comes over the keys: "Sure, I’m free all
morning." **Insert** puts it in the message, and Sam presses the app's own Send.
(True, and why it goes this way: the keyboard can't see what the other person
wrote, so Sam says it; it puts words in the box and never sends them:
capture/phone-rig/README.md. Filmed with the real Android keyboard on an emulated
phone, and the label beside it says Android; the film's other phones are iPhones.
The square is pressed to end the listening, as on a real one. Nothing is on Friday
in any calendar the film shows.)

**Thursday, on the computer -- before the meeting.** The meeting card lands over
the drawing program, "Meeting · in 1 min", Ana Ferreira, Studio plans. **To
raise:** "Seneca: time, not control". "You asked on Monday. It remembered." Sam
presses **Start recording**: a meeting is never recorded by itself.
(True: the brief is prepared ahead and shown as the meeting starts, about a minute
before; raise_with tasks: help/meetings.md.)

**Thursday, 12:00 -- after.** The notes card: "Meeting notes", three action items,
✓ ✓ ✗, "All sorted · 2 added to your tasks". "It suggests what’s next. You
decide." (Meeting notes are off until you turn them on.)

**Friday -- out on a walk.** On the computer, before leaving, typed beside the
Proposals folder: "Every Friday at three, check new proposals in my
files against our budget and calendar, then call me."
Reply: "I’ll call you on Fridays at three."
At 15:00 the phone rings: the phone's own incoming call screen, drawn in no
maker's likeness, with **Jatayu** and "is calling", **Decline** and **Answer**.
Answered, Jatayu's app opens in the chat of that run, and the three proposals
stand beside the phone as it talks.
J: "I've read all three. The second fits the budget, but its timeline clashes
with your trip in March. Want me to ask them for April, and copy Ana?"
S: "Yes, do that."
J: "Drafted. You'll need to approve that on screen." and the card lands: who it
goes to, the whole message, "This sends something to someone else.", **Don't** and
**Send**. One tap.
"No message goes out without your **yes**."
(True: create_routine, call_me; a routine with "Call me with it" on rings the
paired phone: help/routines.md, push/calls.rs. On a call a yes that is heard never
sends anything, so the card waits for a finger: voice/confirm.rs. "Nothing leaves
without your yes" would be too wide: a question goes to the AI provider you chose
without one. Shortened: a real call begins "This is your New proposals." and ends
"Ask me anything about it, or say goodbye to hang up." NOT claimed: voice approval
of a send. The one exception to the line: a tool of somebody else's that you connect
yourself and set to "Send without asking".)

## 5. One home
It begins on Friday's phone, exactly where Friday left it. The picture pulls back:
a laptop, an iPad and a web browser stand round it, dark. The laptop wakes, a gold
line goes from it to each of the others, and they wake with the same chat on them.
- "One computer stays on. Every screen opens it."
- The browser window goes, the lines let go of the laptop and settle on a small box
  on a shelf, with the laptop, the iPad and the phone on it: "Your computer, or a
  small server at home."
- The pointer goes to **Lock** on the laptop, whose tooltip is the app's own, "Lock
  the vault everywhere", and every screen goes to the lock screen: "Lock it once.
  Every screen locks."
(True: "Your vault stays on one computer. A phone, a browser or a second computer
can open it from there... They don't keep a copy of the vault, so that computer has
to be on": help/devices.md. The server is the Docker image: README, "Self-hosting
with Docker". It does not open Jatayu in a web browser, only a computer does, which
is why the browser is gone by then. Locking signs every browser out and closes
every connected screen. NOT claimed, though it was in a draft: "Nothing on our
servers". There is one small server of the project's, the relay that passes
notifications and calls to the phone app; it is handed them encrypted for that
phone, and keeps and logs nothing: docs/relay.md. Left out for length, and said on
the website instead: away from home, and in a browser, it takes Tailscale. NOT
claimed: that it works with the computer off, that the devices hold a copy, or
that a chat moves from one screen to another as a lid closes.)

## 6. Close
"It knows you." / "**You hold the key.**" Then the end card: the Jatayu icon and
wordmark, landed on by the music's last chord; three pillars --
**An encrypted vault** ("Mail, notes and journal, locked with your key"),
**Free and open source** ("MIT license. No account, no tracking"), **Fully local,
if you want it** ("Use your own AI provider, or run AI on your computer") -- the
platforms as icons (macOS, Windows and Linux, which the releases have; under iOS
and Android "Soon": the phone apps aren't released), and the link,
**getjatayu.app**. No version is shown: a number would date the film. The card is
held as the last frame, with no fade to black: a player stops there.

## What stands beside a phone or an iPad
"Phone app coming soon" or "iPad app coming soon", for as long as the device is on
screen, in every scene. It comes off when the apps are released.

## What is staged
The screens are captures of the app on the mock backend; what is in them is Sam's.
Set by hand for the film: the pool's page and the browser window drawn round it,
the drawing program under Thursday's cards, the messaging app the keyboard is in,
the server and the shelf, Sam's workouts, and some controls that belong to the demo
or to another screen, hidden while filming. The setting up is not shown: installing
the extension, turning on the keyboard, connecting a phone.

## The social cut (9:16)
Not made for v4. `SOCIAL` in `video/src/timeline.ts` still has v3's lengths, and the
new scenes are laid out for 16:9 only. v3's social film stays the one to use until
this one is agreed.

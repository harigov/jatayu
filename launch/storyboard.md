# Jatayu launch film: storyboard v3 (checked against the code, Dec 24 2026)

Calm, cinematic, Apple-style, and snappy. Real app screens from the mock build
in the **Dusk** theme (indigo glass, gold accent: on brand), fictional persona
**Sam Weatherby** (they/them, freelance illustrator, Lisbon; daughter Vera).
2:45 main cut (16:9) and an 81 s social cut (9:16), paced for reading: voice
lines at natural speed, unhurried transitions (16-frame crossfades between
scenes, nothing under ~0.6 s inside them), each screen established wide before
any push-in, and whatever the assistant is asked about kept on screen beside
the conversation. Some screens are shown on a phone: Jatayu's own phone app,
which opens the vault on your computer (in testing, not released yet).

**What v3 changes.** The story, the cast, the voices, the music, the lengths
and the theme are v2's (Dec 5). Since then every page was redrawn
(`docs/plans/design-language.md`), some things were renamed
(`docs/plans/words.md`: Overview is Home, Todo is Tasks), and Matrix was taken
out: Jatayu has a phone app of its own that rings, with approvals as cards in
its chat. So every screen is shot again, and:

| Beat | v2 | v3 |
|---|---|---|
| Sunday, the insurance | "going by last year's payment" | a task due Thursday, "and no time is set aside for it" |
| Monday, Sam's question | "She says the Stoics were mostly about control. Is that fair?" | "Were the Stoics really all about control?" |
| Thursday, the card's caption | "It knows what's worth raising." | "It remembers what you wanted to raise." |
| Thursday, the email | at 16:20, in the middle of the pitch | at 16:40, after it |
| Friday, the ring | a call in a Matrix chat app | the phone's own incoming call screen: "Jatayu / is calling" |
| Friday, the talk | a drawn call screen with a waveform | Jatayu's phone app in the call's chat, captured, its bar "Speaking" |
| Friday, the yes | a chat message with a check mark under it | the approval card in the app: the whole draft, **Don't** and **Send**; one tap |
| Friday, J's last line | "...approve that in our chat." | "...approve that on screen." |
| Private, second line | "No Jatayu cloud." | "No data on our servers." |
| End card | github.com/harigov/jatayu, "MIT licence" | getjatayu.app, "MIT license" |

Everything else on screen says what it said. Where a beat below gives a reason,
it was read again in the code or the help pages today.

Page headline: **A private assistant for everything you do.** (the film's
opening line.)
Page subline (made literally true): Your mail, calendar, meetings, notes,
books, podcasts and health, all in one quiet place, and yours alone. It runs on
your computer, keeps your vault sealed with your key, and speaks up on your
terms.

Cast: Jatayu (the assistant, voice "J"), Sam (voice "S"), Ana Ferreira
<ana@ferreira.example.com> (Sam's collaborator; Thursday 11:00 "Studio plans"),
Clara Mendes, host of the fictional podcast **Lantern** ("Old ideas for
modern lives"), episode "Seneca and the shortness of life"; Inês Duarte
<ines@casaverde.example.com> of Casa Verde Studio, whose proposal is the second of
three.

Film week: Sat 5 Dec (opening), Sun 6, Mon 7, Tue 8, (Wed 9), Thu 10, Fri 11.

---

## 1. Open: "Introducing Jatayu", then the morning brief, Saturday
- An intro card: "Introducing" / the gold wing and **Jatayu** / "A private
  assistant for everything you do." Held, then a slow dissolve.
- **Home** rises in, seen whole first: the brief is the wide card at the top,
  painted for the hour, with its figures, the day's line of time and **Read**
  and **Listen**; it is being read aloud (the button says **Stop**, the player
  is in the app bar; under the cards, last night's sleep. The 9:16 cut films a
  narrower window, where the cards stand in one column). J: "Good morning, Sam. Your morning's clear until one --
  a good time to finish the chapter four sketches." The camera settles on the
  headline, which is that sentence.
(True: the morning brief points a due task with no time set aside at a free
stretch; brief.rs. Listen reads a brief: help/briefs.md. The digest is injected
at capture. Home no longer has a Brief page of its own; the card opens in
place.)

## 2. Roll call: real apps you use yourself (~7-27 s)
One caption per app, each over one real human action:
- "Read and write your mail." -- inbox scrolls, a conversation opens: "A first
  look at chapter four", Marta's answer to the first of the sketches, with the
  rest of them due on Friday. (It said all of them were in, the day before the
  morning brief asks Sam to finish them.)
- "Plan your days on a real calendar." -- an own event / time block is dragged
- "Notes from your meetings, written for you." -- a meeting note fills in. (It
  said "every meeting": meeting notes are off until you turn them on, and then
  Jatayu asks before it records, unless you tell it not to.)
- "Keep your files, and search inside your documents." -- Sam's folder of the
  book; "scarf" is typed into the search, and *Manuscript.pdf* comes up with the
  line it is in: page 13, "She tied the ochre scarf twice and ran to the boats."
  It is the scarf Marta asks about in the mail beat. (It said "inside every
  one": a photograph has no words to find, and an encrypted file is read only
  when you ask: help/files.md. The app shows the line and does not mark the
  word; the gold stroke under it is the film's own, as its pointer is. The app's
  third of a second between the last letter and the answer is kept.)
- "Listen to podcasts." -- on a phone: the Lantern episode plays, a finger
  drags the scrubber. "Phone app coming soon" stands by the phone as long as it
  is there, in both cuts, in Friday's small type
- "Read books and newsletters." -- the reader scrolls (no page curl: it is a
  scrolling column) through chapter I in the book's own words, from the same
  text as Tuesday's page, and comes to rest as its window does; the page stands
  still for half a second, and a newsletter opens in Feed
- "Track your health, your money, your screen time." -- Health on the phone (the
  same line by it; 18:40, a day's steps behind it), Money and Screen time on the
  desktop, each opening on its painted card
No real third-party brands on screen (inject fictional senders/merchants), and no
real place anybody could go to: Marta's signature is "Marta Quintela · Editor,
Tinta Press", where it once had a street and a number that Lisbon has.

## 3. The turn (~27-33 s)
The apps' windows slide together into one. Pause.
"Everything you do, in one place." / "And one assistant who knows it all."
(The rail down the side is today's: Home, Notes, Tasks, Calendar, Library,
Mail, Feed, Money, Screen time, Files, Health, Practice, Journal, Assistant.)

## 4. A week with Jatayu (~33-95 s). Small day eyebrow per beat.

**Sunday -- the weekly brief.** Home, the weekly brief opened in its card
(**Read**).
J: "Four meetings this week -- Thursday's the big one, with Ana at eleven.
Wednesday evening is free: a good time for bike practice with Vera. And your
car insurance is due on Thursday."
S: "Keep Wednesday evening for Vera."
→ "Bike practice with Vera" lands on Wednesday 17:30-19:00 in Calendar.
(True: the meeting count is in the digest; the weekly guidance asks for "time
to block for something with none", and the brief sees active goals ("Vera
rides without stabilisers", Family) and a task with no time set aside; keeping
the evening is an offer, and the block is made after Sam says yes --
create_time_block. The insurance line comes from a task, "Pay the car
insurance", due Thursday 10 December; the digest lists what is due on each day
of the week, and a brief is asked to say when a deadline has no time set aside:
brief/prompt.rs. On its day, Sunday, the weekly brief takes the morning one's
place: help/briefs.md.)
On screen the brief says "Your car insurance is due on Thursday, and no time is
set aside for it.", and the task is in the calendar shot after it, on Thursday
and under To schedule. It said "going by last year's payment" before: no brief
reads Money or a past payment.
The four: Monday 11:00 "Cover review" (Marta Quintela of Tinta Press, whose
picture book Sam is drawing), Wednesday 14:00 "Print proofs", Thursday 11:00
"Studio plans" (Ana) and 15:00 the picture-book pitch. The calendar in the roll
call shows the same week, with Tuesday clear and Wednesday evening still empty:
it comes before this scene, so Vera's evening is not on it yet. Friday has no
time set aside on it either, since Friday's own brief finds the day free.

**Monday -- a podcast conversation (voice).** Opens on Lantern playing in Feed
(no standalone artwork card: we're not selling Lantern); the episode stays in
frame beside the conversation.
Podcast (Clara): "...people love to say the Stoics were all about control --
what you can change, what you can't. But I think that's only half the story--"
Voice mode starts; the episode pauses (real: voice.start pauses the player).
S: "Were the Stoics really all about control?"
J: "Mostly. Though Seneca leans more on time than control. You wrote about
Seneca and time in your journal last month."
(flash: the journal entry, 9 Nov, "Seneca on time")
S: "Hm. Bring that up with Ana on Thursday."
J: "Added. It'll be on your brief for Thursday."
(Sam's question was "She says the Stoics were mostly about control. Is that
fair?". Clara has just said that is only half the story, so it gave her the
opposite of what she said. This one asks about what she did say.)
(True: the assistant is told the playing episode + position, what_was_said
reads the transcript; journal full-text search; add_talking_point → "To raise"
on the next meeting with Ana. **Ask about this** in the player starts exactly
this: help/voice.md. Don't show a what_was_said tool card: its label reads
"Whatted was said".)

**Tuesday -- a novel, in chat.** The Hound of the Baskervilles in the reader,
shown first and kept in frame, the Jatayu rail beside it. Typed: "Remind me who Mortimer is."
Reply streams: "Dr James Mortimer -- the country doctor from Devonshire who
brings Holmes the old Baskerville legend, and asks his advice after Sir
Charles's death."
(The page is the book's own opening of chapter II, word for word from Project
Gutenberg's text, no. 2852: capture/scenes/media-book.mjs. The answer said he
asks Holmes "to look into" the death; in chapter III he says that he does not
desire that, and asks what to do with Sir Henry.)
(True: the reader tells the assistant the page and block; search_document.
NOT claimed: spoiler safety -- it does not exist.)

**Thursday -- before the meeting.** The meeting card (the mini window),
"Meeting · in 1 min", Ana Ferreira, Studio plans. **To raise:** "Seneca: time,
not control -- from Monday". **Worth covering:** "Ana is waiting on your reply
about the spring schedule". Caption: "It remembers what you wanted to raise."
(True: the brief is prepared ahead and shown as the meeting starts, about a
minute before; raise_with tasks; open loops: help/meetings.md. The caption was
"It knows what's worth raising.", beside a point Sam had asked for on Monday:
it remembered that one, it did not choose it. The card is held 0.8 s longer in
the film, 0.7 s in the social cut, as the new caption takes longer to read.)

**Thursday -- after.** The notes card: "Meeting notes", Action items (all
Sam's own), click ✓ ✓ ✗, "All sorted · 2 added to your tasks".

**Thursday -- the email.** At 16:40, the picture-book pitch over at 16:30 (it
was 16:20, with Sam at their mail in the middle of it). Ana: "Lovely chat
today! When can we pick this up next week -- and what was that Seneca thing?"
Sam types in the rail beside the conversation: "Draft a reply: two times next
week, the Seneca point, and a link to the letter." The draft appears under it,
marked "Drafted by Jatayu. Check it before sending." (v2's screen said "Drafted
by the assistant -- review before sending"): two free times from the calendar,
the point in a sentence, a link to Seneca's Letter 1, "On saving time" (the
letter is real; the site it is linked at, openletters.example, is made up).
(True via the assistant: memories, talking points, calendar, web, draft_reply.)

**Friday -- out on a walk.** Before leaving, typed in the rail beside the
Proposals folder: "Every Friday at three, read the new proposals in my files,
check them against our budget and my calendar, and call me with what you find."
Reply: "I'll call you on Fridays at three." The folder is seen first, whole;
then the camera goes in until the request, the routine made ("New proposals")
and the reply fill the frame, marked in gold, and they are held for four
seconds: it is what makes the phone ring afterwards make sense.
(create_routine, call_me. The request was "At three, read the three
proposals...". A routine in the app repeats and there is no run-once,
crates/jatayu-core/src/routine.rs, so that would have rung every week unasked:
now it is asked for every week. A routine's instructions are the person's own
words, so the run's chat on the phone begins with the same sentence.)

Later, on the walk, the phone rings: the phone's own incoming call screen,
drawn in no maker's likeness, with **Jatayu** and "is calling" under it, and
**Decline** and **Answer**, as the app's own buttons are named. Under the day
label, from the first ring to the end of the scene: "Phone app coming soon",
because all of it happens in an app that is not released yet, and a tag on the
end card is too late to say so. When the phone comes back to the middle the two
lines move left, out of its way, to the closing line's left edge.
Answer, and Jatayu's phone app opens in the chat of that run: what it was
asked, "4 steps", and what it found, with the bar at the foot saying
"Speaking". The three proposals float beside the phone as it talks.
J: "I've read all three. The second fits the budget, but its timeline clashes
with your trip in March. Want me to ask them for April, and copy Ana?"
S: "Yes, do that." -- it appears in the chat, the reply is drafted, and as J
says "Drafted. You'll need to approve that **on screen**." the card lands: who
it goes to, the whole message, "This sends something to someone else.",
**Don't** and **Send**, and the bar "Waiting for your tap". The phone comes
closer and stands still to be read. One tap on Send, the ring going out from
the finger while it is down and over when it lifts: the card becomes the line
that says it was sent.
Caption: **"No message goes out without your yes."** (It was "Nothing is sent
without your yes.", which is too wide: a question goes to the AI provider you
chose without one.) The card says who and what and nothing more: the draft's
fingerprint is no longer written on it (tools/mail.rs, `send_draft_card`).
(True, and why it changed: a routine with "Call me with it" on rings the
paired phone: help/routines.md. The ring is the phone's, CallKit on an iPhone
and a full-screen call notification on Android, and the words it is given are
"Jatayu is calling": push/calls.rs. Answering opens the app in the run's
conversation with voice mode already going: phone/calls.svelte.ts. On a call a
yes that is heard never sends anything (`voice_approves` is false away from the
computer), so the card waits for a finger; the sentence the app says then is
fixed, "You'll need to approve that on screen.": voice/confirm.rs, which is why
J's line changed. "In our chat" was the Matrix version's sentence.
Shortened: a real call begins "This is your New proposals." and
ends "Ask me anything about it, or say goodbye to hang up."; the film keeps the
middle. Needs the phone app, notifications on for it and "Let Jatayu call me",
and the assistant let into Files, which its routines then are too:
tools/files.rs `check_may_read`. NOT claimed: voice approval of a send.)

## 5. Private
Click Lock → the lock screen (Jatayu's mark, "Jatayu is locked") → the password typed →
Unlock → Home. Captions:
"Your mail, notes and journal are kept on your computer, sealed with your key."
"No account. No telemetry. No data on our servers."
"Bring your own AI -- or run every model on your own machine."
(The first line was "Your vault lives on your computer, sealed with your key.":
nobody has said by then what a vault is, and the film has just shown files,
which are in an ordinary folder and are not sealed unless you choose it:
help/files.md. The new one says what is. The password typed has fifteen dots,
as a real one might; the app takes no fewer than eight.
The second line was "No Jatayu cloud." There is now one small server of the
project's, the relay that passes notifications and calls to the phone app. It
is handed them encrypted for that phone, and keeps and logs nothing:
docs/relay.md, help/privacy.md, "no Jatayu account and no Jatayu server that
holds your data". The new line is true to the letter with the relay counted.)

## 6. Close
**The assistant who knows you, always beside you.** Then the end card: the
Jatayu icon and wordmark, landed on by the music's last chord; three pillars --
**An encrypted vault** ("Your mail, notes and journal, sealed with your key"),
**Free and open source** ("MIT license"), **Fully local, if you want it**
("Bring your own AI, or run every model on your machine") -- the platforms as icons (macOS, Windows and
Linux, which the releases have; under iOS and Android, as large as their names,
"Soon": the phone apps aren't released), and the link, **getjatayu.app**. No
version is shown: it is 1.0.0-alpha.14 today, and a number would date the film.
(The first and third pillars were "Private and encrypted" and "Fully local".
Said flatly, neither is so by default: the assistant uses the AI provider you
choose. The second lines were true; now the titles are too. The third's second
line was "Run every model on your own machine": the social cut has no Private
scene, and said nowhere that the assistant needs an AI of your own or a model
on your machine.)
The chord rings under the whole card and dies away with it. In the score as it
was made it fell silent in a second, before the name and the address were
there, and the film felt over too soon: `video/scripts/music-fit.mjs` lays the
score to the timeline and holds its last chord on.

## Social cut (81 s, burned-in subtitles)
Opening brief, roll call (fast), the turn, podcast, Mortimer, meeting card
with approvals, Friday call + "No message goes out without your yes.", close.
It starts Friday on the phone already ringing. There is no desk before it, so a
line over the ring says what the call is: "Every Friday at three, it reads your
new proposals and calls you.", in Thursday's place and size, gone as the three
proposals come up. Then the same three phone screens as the film: the ring, the
chat, the card. "Phone app coming soon" stands on top of the phone and goes
where it goes, never in the top 250 px, where the apps that show such films put
their own controls, until the closing line needs the place. J's last line there
is burned in above the phone, so that the card it speaks of is not covered.
Both that line and the closing one begin under those 250 px, as the turn's two
do, and **Send** stays above the bottom 300, which the same apps cover.

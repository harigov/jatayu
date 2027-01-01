---
title: Practice
about: Remember what you learn, and rehearse hard talks before they count.
group: Apps
app: practice
order: 15
related: assistant, notes, library, ai-models
words: flashcards, anki, deck, import, set of cards, spaced repetition, quiz, study, revision, memorize, learning, role play, mock interview, rehearse, teach
---

Practice is where you go to answer something. A **card** is a short thing worth remembering for years. A **case** is longer: a decision, a hard conversation, or teaching something back. There are no levels or streaks. If it isn’t in the app bar, turn it on in [Settings → General](settings:general).

**Overview** shows what to do today, what’s under way and your topics. The sidebar lists the topics, with how many cards each has for today.

## Making cards

- In Practice, press **New** and choose **Card…**, or press **C**.
- Select text in a note or a Feed story, or in a reply from the assistant, and choose **Keep in Practice**.
- Make a whole set on one subject, or bring in a deck you already have.
- To make cards or cases from a chapter, choose **Import…**, then **From a book or file in Files…**.

A card you write or keep can be asked the same day. Cards read from a chapter or a cards file wait until you press **Begin**. So do cards offered after a case or Find my gaps.

## A set of cards

Choose **Set of cards…** from **New**, or ask Jatayu for one in the assistant.

1. Say what you want to learn. You can add what you already know, how many cards (from 5 to 300, or **Jatayu decides**), a topic, and what to work from: **What Jatayu knows**, **The web** (with web search on), or **A book or file**. Press **Plan the set**.
2. Look at the plan: parts, with one line for each card. Change any line, or say what should be different and press **Plan again**. Lines you wrote or changed stay. Then press **Write** (the button says how many).
3. Jatayu writes the cards and checks them.
4. Look them over. The ones to check come first. **Edit** or **Leave out** any, pick a pace, and press **Add**. You can **Undo**.

It takes a few minutes. You can leave, and a notification says when the set is waiting for you. To skip the plan, turn on **Write the cards without showing me the plan**. **More like these…** on an added set starts another.

From the web or a file, a card keeps the words it rests on and links to where they were read. Only the first part of a very long file is used, and the page says so.

Your Deep model plans and checks, and your Everyday model writes. Without a Deep model, Everyday does it all, and the set will be better with one.

## Bringing in a deck

Choose **Import…** from **New**, or use [Settings → Import & export](settings:data). Choose or drop a file, or paste a list, one card to a line. It takes:

- an Anki deck (.apkg or .colpkg). In Anki, choose File → Export and leave “Include scheduling information” checked;
- a spreadsheet saved as CSV or TSV.

You see the cards before anything is added: choose decks or columns, a topic, how you answer and a pace. At most 10,000 cards come in at once. Pictures, sound and tags come along. So does when each card is next due, and cards suspended in Anki come put away.

Cards that hide part of a picture, pictures from the internet and SVG drawings don’t come. Formulas are shown as typed. Bringing in a deck sends nothing anywhere.

Bring the same or a newer deck into the same topic and its cards get the new words, except ones you changed. What you know of them stays. To take out everything that came in together, open the ⋯ over the topic’s cards and choose **Remove** with its name. The cards go to [Recently deleted](settings:trash).

## Topics

A topic groups cards and cases, and says what good looks like to you and which skills its cases are judged on. **Teach me** opens the assistant on it. **Pause** stops its cards being asked, except when you start them from the topic. Deleting a topic moves it and everything in it to [Recently deleted](settings:trash), where they can be restored together.

A topic’s cards can be searched and filtered. **Select cards** lets you put away, move or delete several at once.

## Pace

A session asks up to five cards, at most two of them new. To get through many cards, press that line on the topic’s page and choose **A daily pace**: **New cards a day** and **At most in a day**. What is due comes first, and new cards wait while a day is full. A session is then up to 20 cards.

## Doing a session

Press **Start**. The cards you’re most likely to have forgotten come first, unless a day can’t hold them all; then the ones you’re likeliest to still know go first.

How you answer is set for each topic, under **Edit…**:

- **Say or type it:** press **Check**, or **Show answer**. A grade may be proposed. Choose **Missed**, **Partly** or **Got it**, then **Next**. Turn on **Spelling counts** if a misspelling should count against you.
- **Think, then turn it over:** press **Show answer**, then a grade, which moves on. A deck’s new topic starts this way.

On a keyboard, **Space** shows the answer of a turned card, **1**, **2** and **3** grade, **Enter** moves on, **P** plays the sound again and **Z** takes back the last grade. **Undo** does the same. On a phone, once the answer shows, swipe the card right for **Got it** and left for **Missed**.

**Is this right?** under an answer has your Deep model look at the card again. It says why the card stands, or offers it put right for you to use or leave.

A grade sets when the card returns: later when you got it, sooner when you missed. A card you wrote or kept moves from recalling to explaining and using as it grows familiar. Cards from a deck or a set are asked as written.

## Stuck cards

A card missed four times in a row is stuck and isn’t asked; a card from a deck or a set, eight times. It usually asks too much at once. **Rewrite** it, **Split** it, **Put away**, **Delete** it or **Keep going**.

## Cases

From **New**, choose **Case…** on **Overview**, or **Decision…**, **Conversation…** or **Teach it back…** on a topic’s page.

- **A decision to make:** ask about the situation to uncover facts, then press **Give my answer** and **Get feedback**.
- **A conversation to have:** Jatayu plays somebody who wants something.
- **Teach it back:** Jatayu plays a beginner who keeps asking why.

End a talk with **End and get feedback**. The feedback goes skill by skill, quotes your words and offers stronger ones. **I disagree** stops a point being noted as a weak spot.

Making a case takes a minute or two, and so does marking it. You can leave, and a notification says when it’s ready.

## Find my gaps

Choose **Find my gaps…** and name a subject. Questions come in parts, easier ones first, and two misses in a part end it. Each part ends as **Solid**, **Shaky** or **Not reached**, with cards offered for the shaky ones.

## What Jatayu does here

Jatayu writes questions for a card you write or keep, soon after you add or begin it. It also writes cases, checks answers, plays the other side and notes weak spots on a topic, which you can edit. Writing and marking cases use your Deep model. Checking answers and playing a case use your Everyday model. The text of your cards, cases and answers goes to your AI provider.

When you ask in the assistant, Jatayu can list topics and cards, add cards and cases, start a set of cards, and record how you answered a card. It can’t open or mark a case.

## Questions

**Can I practice without an AI provider?**
Cards, yes: press **Show answer** and grade yourself. Decks need none. Sets, cases and checking need a model.

**Why are no new cards appearing?**
Without a pace, no new cards come while 35 or more are due. With one, they wait while what is due fills the day. Cards waiting to be begun need **Begin**.

**Can a case do anything on my computer?**
No. The role played in a case has no access to your files, mail or anything else.

**Who decides when a card comes back?**
A fixed schedule, not AI. It aims for you to still remember the card when it returns.

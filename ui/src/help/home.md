---
title: Home
about: Your day on one page, made of cards you choose and arrange.
group: Apps
app: overview
order: 1
related: briefs, karma, tasks, journal
words: overview, dashboard, today page, widgets, start screen, tiles, landing page, custom card, html, css, quote, artwork, decorate
---

Home is one page of cards showing your day: the brief, today’s events and tasks, mail that needs a look, and your habits. The cards draw on your other apps, so there is nothing to fill in here. You decide which cards are on it and where they sit.

## Get more from Jatayu

After setup, a list called **Get more from Jatayu** sits at the top of Home. It holds the setup steps you left for later and a few things worth doing in the first week, each with the minutes it takes. Choose a row to start it. Most rows go once you have chosen them, and **Hide** puts the whole list away.

## Answering what’s waiting

When Jatayu has a suggestion or a question, **Needs you** appears above the cards. Nothing suggested happens until you accept it.

- The check accepts. The cross opens a menu: **Just dismiss**, **Not now**, **Wrong time** or **Never suggest this**.
- Select a row to open it in its app.
- A line marked **Noticed about you. Is it true?** takes a check or a cross.
- **Show all** opens the rest. **Handled** takes you to [Activity](settings:activity).

Suggestions expire after a week at most.

## Adding a card

1. Press **Add a card** in the bar, or right-click the page (on a phone, press and hold it) and choose **Add a card…**.
2. Pick a card.
3. Choose the card it should go in front of, or **At the end**.

You can add the same card twice, for example to follow two trackers.

## Arranging cards

Press **Arrange this page**. On a computer, drag cards, set each one’s width to **Narrow**, **Half** or **Full width**, or remove it. Press **Done** when you’re finished. On a phone, drag a card by its handle, or move it with the up and down buttons, then tap **Done**.

Right-click a card, or press and hold it, to change which tracker or stock it shows, its **Time range**, or to **Remove from this page**. The title of a card about another app opens that app.

**Restore default cards**, in the **⋯** menu, puts the first page back. An **Undo** button shows for a few seconds. Your layout is kept in your vault, so your phone shows the same cards in the same order.

## Making a card of your own

A custom card shows whatever you like: a quote, a poem, a picture, a drawing. It works on Home and on the **Overview** of Health, Mail, Feed, Money and Screen time.

1. Press **Add a card**, then **New custom card**.
2. Describe it and press **Ask Jatayu**, or start from **Quote**, **Picture** or **Blank** and change the HTML. Its CSS goes in a `<style>`. The preview shows it as you type.
3. Press **Save**, then choose where it goes.

- **Insert picture…** adds a picture from [Files](help:files).
- To show a different one each day, put them all in one element with `data-show="daily"`.
- Colors and typefaces follow your theme when you use `var(--fg)`, `var(--accent)`, `var(--font-read)` and the like.
- Scripts, links and pictures from the internet don’t work in a card.

To change one, right-click it, or press and hold it, and choose **Edit card…**. **Delete** there takes it off every page. You can restore it from [Recently deleted](settings:trash). Your cards stay under **Your own** in **Add a card**, even when they are on no page.

## Logging a habit

Press **Log** in the bar, or **C**. With Health on, choose **Log a habit…** (or [**Log a meal**](help:health#logging-meals-and-mood)). Then type what you did: “swim 60min”, “mood 7/10”, “floss”. A line under the field says what will be saved before you press **Enter**. A new name starts a new tracker. On the **Today’s habits** card, one tap checks off a yes or no habit.

## Looking at other weeks

When a card about your week is on the page, the bar gets **Previous week**, **Next week** and **Today**.

## When a card stays empty

Some cards need something first:

- **Weather** needs **Where you live** in [Settings → About you](settings:profile).
- **Brief** needs [briefs](help:briefs) set up.
- Cards about areas need areas. See [Goals and plans](help:goals).
- Cards about an app show nothing until that app holds something.

## What Jatayu does here

Jatayu writes the brief and the **One thing to try** card, and leaves its suggestions under **Needs you**. You can also ask it to change the page: “put the weather first”, “take Snoozed mail off Home” or “put a quote of the day at the top”. Turn the assistant off in [Settings → Assistant](settings:assistant).

## Questions

**Does removing a card delete anything?**
No. A card only shows what an app holds.

**Why is Needs you missing?**
It shows only when something is waiting.

**Why is there no brief?**
Set up briefs first, then press **Make one now** on the card. [Briefs](help:briefs) has the rest.

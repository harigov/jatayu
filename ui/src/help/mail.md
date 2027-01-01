---
title: Mail
about: Every inbox in one place, sorted so what matters comes first.
group: Apps
app: mail
settings: sorting, writing
order: 2
related: calendar, assistant, privacy, notifications
words: email, inbox, gmail, outlook, spam, junk, unsubscribe, snooze, undo send, newsletter, block sender, labels, filters
---

Mail brings your existing accounts together and keeps a copy with your vault, so you can read and search offline there. Phones, computers and browsers connected to it keep no copy. Add an account in [Settings → Accounts](settings:accounts); [Getting started](help:getting-started) shows the steps for each provider. From a phone, a browser or a connection that may not change where data goes, an account’s server settings are shown but can’t be changed.

## Finding what matters

Tabs over the Inbox split it into categories, after **All**. **Priority** is mail where somebody needs something from you. The others are **People**, **Newsletters**, **Promotions**, **Notifications** and **Other**, with more under **More categories**.

Jatayu files new mail by rules as it arrives. With **Sort mail** turned on in [Settings → AI features](settings:ai), a model finishes the job. To move one conversation, right-click it, or press and hold it, and choose **Move to category**. Write your own categories in [Settings → Mail](settings:sorting); Jatayu sorts by the name and description you give each one. Your own categories fill only with a Sorting model, set in [Settings → Models](settings:models); the Fast model uses the standard ones.

With sorting on, the top of the Inbox also shows **Your turn** (replies and invitations you owe) and **Follow up** (mail of yours nobody answered).

On a phone, tap **Overview** above the list for your mail’s front page. On a computer it’s what you see with no conversation open.

## Archive, snooze and trash

- **Archive** (**E**) takes a conversation out of the Inbox and keeps it.
- **Snooze** (**H**) hides it until the time you pick. Only Jatayu knows, so other mail apps still show it.
- **Trash** (**#**) moves it to your account’s Trash. **Delete forever** removes it from your account too and can’t be undone.

After archiving, snoozing, trashing, blocking or marking spam you have ten seconds to press **Undo** (**Z**). On a phone, swipe a conversation right to mark it read or, further, to snooze it, and left to archive or trash it. In **Follow-ups**, a swipe right takes it off the list. With a conversation open, swipe its subject for the next one or the one before.

## Writing and sending

Press **C** for a new message. Drafts save as you type. After **Send** you have five seconds to **Undo**.

A message that another AI tool asked to send waits as a draft, with **Send** and **Dismiss** under it, until you choose. If the tool changes it afterwards, you are asked to look again.

**Send later** offers times such as **Tomorrow morning**, or **Pick date and time…**. Waiting messages are listed under **Scheduled** in the account’s folders, where you can edit or cancel them. A phone that keeps its own vault sends a scheduled message when Jatayu next runs, so it can be late. A message that couldn’t be sent waits in the **Outbox** with **Try now**, **Edit** and **Discard**.

Pressing a web link in a message opens your browser, and an email address opens a new message. A window of another app on its own hands the address to your system’s mail app. Phone numbers linked inside a message do nothing. Jatayu can’t yet be the app your device opens for email links: copy the address into a new message.

On a phone, **Share** on an attachment saves or sends it. Jatayu can’t print or export a message, or save all its attachments at once.

## Screening new senders

Turn on **Hold mail from new senders in the Screener** in [Settings → Mail](settings:sorting). Mail from people new to you then waits in the **Screener** until you choose **Allow** or **Block**. With **Sort mail** on, mail that looks urgent still gets through unless you turn off **Let urgent mail from new senders through**. Screened mail still reaches your provider’s inbox, so other apps show it.

## Stopping unwanted mail

- **Unsubscribe** asks the sender to stop. Some only allow it on their website, which opens in your browser for you to finish.
- **Block** sends their mail to Trash, now and in future. Conversations you replied to or starred stay.
- **Quick cleanup**, in the list’s **⋯** menu, lists who sends the most so you can deal with many senders at once.

## Pictures in messages

Pictures from the web stay hidden, which stops senders learning that you opened a message. Press **Show** for one message, or **Always from this sender** or **Always from this domain**.

**Show pictures from established companies** in [Settings → Mail](settings:sorting) is off in a new vault. With it on, pictures from well-known companies load by themselves, and the sender can tell that you opened the mail. Jatayu asks your AI provider about each company once, sending only its domain.

## What Jatayu does here

When you connect an account, Jatayu asks **Let Jatayu work with your mail?** Without your yes you can still read, send, search, snooze and unsubscribe. **Allow** turns on:

- **Sort mail**, with follow-ups
- **Summaries** of long conversations
- **Writing help**: suggested replies, **Write with Jatayu**, and ways to improve what you wrote

**Draft replies ahead** stays off unless you turn it on.

With a Fast model set up, suggested replies are written as mail arrives, so they’re there when you open the conversation. Choose whether they use your calendar, and your notes and tasks, in [Settings → Mail writing](settings:writing).

Suggested replies learn how you write from the replies you send. To see, change or stop that, open [Settings → Memory](settings:memory) and choose **What Jatayu has learned**.

When you ask Jatayu in a chat to tidy your mail, it does. If it has read something somebody else wrote and you didn’t ask, it shows a card before it moves mail to Trash or Spam, snoozes it, or files a sender. See [what it asks first](help:assistant#what-it-asks-first).

Jatayu never sends a reply on its own; you press **Send**. Change these in [Settings → AI features](settings:ai) and [Settings → Mail writing](settings:writing). See [what leaves your computer](help:privacy#what-leaves-your-computer).

## Questions

**Where did a conversation go?**
Look in **Archive**, **Snoozed**, **Screener**, **Spam** and **Trash**. Check the other category tabs and whether a filter is on.

**Why are there no follow-ups?**
Turn on **Sort mail** in [Settings → AI features](settings:ai), check **I understand** under the account’s **AI access** in [Settings → Accounts](settings:accounts), and set up a model in [Settings → Models](settings:models).

**How do I search for something old?**
Use words such as `from:`, `subject:`, `has:attachment` or `before:`. **Search further back** looks at older mail.

**Why does Jatayu say “Sign in again”?**
The account’s provider no longer accepts the sign-in. Open the account in [Settings → Accounts](settings:accounts) and sign in again.

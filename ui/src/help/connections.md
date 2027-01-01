---
title: Connections and the web
about: Let Jatayu use other services and the web, and let other tools use Jatayu.
group: What Jatayu does for you
settings: connections, web
order: 9
related: assistant, routines, privacy, ai-models
words: integrations, mcp, slack, github, gitlab, linear, notion, jira, atlassian, salesforce, hubspot, whatsapp, beeper, zapier, google drive, datadog, claude code, claude desktop, browser extension, web clipper, search engine, brave, exa, duckduckgo, internet, plugins
---

A connection lets Jatayu look things up and act in a service you use elsewhere, such as Slack or GitHub. Web search lets it find things online. Both are off until you set them up.

## Connecting a service

1. Open [Settings → Connections](settings:connections), on the **Services** tab.
2. Choose **Add connection**, then search for a service or look under the headings. Each one says what it needs.
3. Fill in the details and choose **Add connection**. **Where to find this** helps with keys.
4. Choose **Sign in** if the service has it, then **Check connection** to see its tools.

There are more than 300 services, such as GitHub, GitLab, Notion, Jira, Salesforce and HubSpot. What each one needs is one of these:

- **Sign in with your account**: nothing to prepare. You sign in in the browser.
- **Needs a key from there**: you copy a key from your account’s settings.
- **Needs an app you set up there**: the service only lets in an app you make yourself, as Slack and Google do. Copy the **Return address** from the form into that app.
- **Runs a program on this computer**: Jatayu starts the service’s own program. Most need Node.js.

If a service isn’t listed, search for it and choose **Add by address** or **Add a program**. The service has to work with MCP, a common standard. Its own help will say so.

A connection that runs a program is added on the computer that holds your vault, and a shared server has none. From a phone, a browser or a connection that may not change where data goes, a connection’s address and sign-in are shown but can’t be changed.

Add a service twice for two accounts.

## Choosing what it may do

Each tool of a connection is set to one of these:

- **Allow** runs without asking.
- **Ask** checks with you each time.
- **Off** is never used.

Tools that only read start on **Allow**. The rest start on **Ask**. After Jatayu has read something written by somebody else, such as a mail or a web page, only an **Allow** you chose yourself runs without asking.

**Let routines and background work use it** is separate. There, tools set to **Ask** are usually blocked, because nobody is present to answer. A routine with **Ask me when it needs me** can ask on your phone.

**Remove this connection** deletes its sign-in and keys from your vault. Nothing changes in the service.

## Turning on web search

In [Settings → Web search](settings:web), turn on **Let Jatayu use the web**. Your searches, web addresses, places and meeting guests’ names then leave your computer.

**Let Jatayu use a browser** is for pages that need a click or a form, and for sites that turn Jatayu away. It uses a separate, signed-out Chrome that stays out of sight and is thrown away afterwards. On a phone that keeps its own vault, it only reads pages.

Leave **Ask before opening unfamiliar web addresses** on. Jatayu then asks before opening an address it put together that could carry your information, so a harmful page can’t quietly take it.

If it keeps asking about a site you trust, choose **Always allow** when it asks, or add the site under **Safe websites**. Jatayu then opens every address on that site and its subdomains without asking, in routines too. It still asks before a link there that could send your information on to another site, and before saving a routine with an address that could carry it. Avoid sites where anyone can make a form or a script, such as google.com: a harmful page could send your information there.

## Choosing a search engine

- **DuckDuckGo** needs no setup. It sometimes refuses searches for hours.
- **Brave Search** needs your own key, and a payment card to get one.
- **Exa** needs your own key, and uses your searches to train its models.

If Brave or Exa fails, Jatayu uses DuckDuckGo and tells you.

## Letting other AI tools use Jatayu

On the computer that holds your vault, the **Other AI tools** tab lets a tool such as Claude Desktop or Claude Code read your day, add tasks or write notes.

1. Turn on **Let other AI tools use this vault**.
2. Check what the tool can reach. Money is shared only if you check it.
3. Choose **Create access key…**.
4. Copy the address and the key into the tool. The key is shown once.

A tool can draft mail, and sends it only where you allow. In [Settings → Accounts](settings:accounts), open the account’s **AI access** and, under **Send, for other tools**, choose **Ask me first** or **Send without asking**.

- **Ask me first**: Jatayu tells you about each message. Open the draft, read it and press **Send**. Invitations, changes to events with guests, answers to invitations and unsubscribing are refused; do those in Jatayu.
- **Send without asking**: mail and invitations leave in your name without a question.

What a tool reads is shared with it and its provider. Deleting is off unless you turn on **Let it delete things**. Before turning it on, you can open **Advanced** to see **Answer on**. Keep it at **This computer only** unless you know the network is safe.

## Adding the browser extension

The **Browser** tab gets you an extension that saves pages to Jatayu and counts time on websites.

1. Choose **Get the extension** and follow the steps shown. For Firefox, download it from the releases page. Firefox removes the add-on when it quits, and Safari allows it only until Safari quits.
2. To ask Jatayu about the page you’re on, turn on **Ask Jatayu about pages**. It can read your notes and mail, and anyone using that browser can ask. The panel can’t ask on a computer whose vault is on another computer, though Jatayu can still read pages there, as below.
3. Choose **Connect a browser** and paste the code into the extension’s options.

With **Act** on, Jatayu can work in the tab you’re on. Once it has read your notes or mail for a question, it asks you before it goes on in a site, because the site can see what is typed or opened there.

If the extension says something else is answering where Jatayu should be, open Jatayu. If it still says so, choose **Connect a browser** again and paste the new code.

## Reading a site that turns Jatayu away

Some sites only show their pages to a browser they know. Yours can read those for Jatayu.

1. Connect the browser extension with **Ask Jatayu about pages** on.
2. In the extension’s options, turn on **Let Jatayu read pages that refuse it**, and allow it when the browser asks.

When a page won’t open any other way, Jatayu asks you the first time for each site. The page opens in a tab behind yours, signed in if you are. Jatayu reads it, closes it and clicks nothing. After that it asks again only for an address that might change something, like canceling or paying for an order, or that could send you on to another site. To be asked about a site again, remove the site under **Sites read in your browser** in [Settings → Web search](settings:web).

If your vault is on a server or another computer, the browser asks you too, with a notification or a small window, the first time for each site. It forgets those answers when you disconnect it.

## What Jatayu does here

It uses a connection for what you ask, and for routines and background work you allow. A brief looks in one only if you turn on **Check connected services** in [Settings → Briefs](settings:briefs). With the web on, it also searches when the Library can’t find an item and when it prepares you for a meeting. To stop it, turn off **Let Jatayu use it** on a connection, or **Let Jatayu use the web**.

## Questions

**Why did Jatayu say it can’t search?**
**Let Jatayu use the web** is off. Turn it on in [Settings → Web search](settings:web).

**Can I connect WhatsApp?**
Not directly: WhatsApp has no way in for a personal account. **Beeper** can reach it, with Beeper Desktop open on your computer. That way in is unofficial, which can put your WhatsApp account at risk.

**Why does Slack refuse the return address?**
Slack wants it exactly as the form shows it. An app you made earlier may have a different one. Add the one in the form too.

**Why did a routine skip a Slack step?**
The connection isn’t allowed for routines, or the tool is set to **Ask** and nobody could be asked.

**Are my keys safe?**
They are encrypted in your vault and not shown again in full.

# The assistant in a drawer beside the page

The browser extension could be asked about a page, from a side panel that only
read. This makes it a drawer you keep open while you browse: a chat bar at the
bottom, the page you are on above it, and an assistant that can also **do**
things in the page -- follow a link, fill in a form, search a site, go
somewhere else -- with you watching. Where a page offers tools of its own
([WebMCP](https://webmachinelearning.github.io/webmcp/)), it can use those.

It builds on [browser-extension.md](browser-extension.md) (the token, the two
doors, the ask route) and borrows its rules about acting from
[browser.md](browser.md), the assistant's own private browser.

## What was decided

**The drawer is the browser's own side panel**, not a box drawn into the page.
It stays open as you move from page to page, and a page cannot draw over it,
read it, or press its buttons -- which matters, since the buttons are where
you allow things. Chrome, Edge and Brave show it with `sidePanel`, Firefox
with `sidebarAction`; Safari has neither, and gets a small window.

**The toolbar button opens it.** When this connection may ask the assistant,
pressing Jatayu's button opens the drawer instead of the little menu; what the
menu did (save the link, save as a note, the options) is in the drawer's own
menu. Options has a choice to keep the menu.

**The hands are the extension's.** The app runs the turn; each thing the
assistant wants done is sent to the drawer, which does it in the tab and says
what the page looks like afterwards. The app never touches the browser.

**What may be done is decided in the extension**, in one file with no browser
in it (`actlib.js`), at the moment of acting, from what the page says about
the element _then_. The model cannot argue with it and the page cannot reach
it. The app adds nothing the drawer could skip.

**No new permission in the app.** "Ask the assistant about pages" already lets
the browser start a turn. Acting happens only in the person's own browser, by
code they installed there, and the turn stays read-only for everything Jatayu
keeps. The drawer has its own **Act** switch.

**The turn still changes nothing in the vault.** It is offered the same
reading tools as before, none of the private domains, no web, and the seven
`tab_*` tools. The way out that acting opens -- a hostile page telling the
assistant to type your notes into a box, or put them in an address -- is shut
in the drawer: text that is not your own words is always shown to you before
it is typed, and an address nobody gave is always shown before it is opened.

## The wire

`POST /v1/extension/ask` (scope `ask`) takes one more field:

```text
{conversationId?, prompt, page?, act?: true}
```

With `act: true` the turn is lent the tab, and the reply's NDJSON may carry two
more kinds of line, among the events it always had:

```text
{"type":"tab","callId":"…","tool":"tab_click","arguments":{…}}   do this, then answer
{"type":"waiting"}                                                nothing to say; still here
```

`waiting` is sent when 20 seconds pass without a line, so that a browser that
drops a silent response (Firefox, after five minutes) does not drop this one,
and so the app finds out that the drawer has closed.

```text
POST /v1/extension/result      ask       <= 1 MB
  {callId, ok: true, result: {…}}  |  {callId, ok: false, error: "…"}
  -> {taken: true|false}         // false: nobody is waiting for that any more
```

A `callId` cannot be guessed, is answered once, and only by the connection
whose turn asked. A call waits ten minutes at most: the person may be reading
the card. The drawer gives itself half a minute less, for everything it asks
about one call together, and does nothing for a call after that; told `false`,
it ends the turn.

`hello`'s `can` gains `"act"` wherever it has `"ask"`. An older extension
ignores it; an older app does not send it and the drawer hides **Act**.

**Closing the drawer or pressing Stop ends the turn.** When the reply's reader
has gone, a turn that was lent a tab is stopped as `cancel_turn` stops one --
that turn only, and not another on the same conversation.

### What a call answers

```text
{ done:     "Clicked “Next page”.",       // one line, the extension's own words
  url, site, title,                       // where the tab is now
  page:     "# Results\n[e4] link “…” …", // the outline, at most 30,000 characters
  part, parts,                            // a long page comes in parts
  tools?:   [{name, description, inputSchema, readOnly}],   // WebMCP
  output?:  "…",                          // what a page tool gave back
  warnings: ["…"] }
```

The app cuts each to a length, puts everything the page wrote inside one
untrusted fence, and hands that to the model. An error is the extension's own
words and is not fenced; a name from the page in one stands in “ ”, and the
model is told that those are the site's.

## The tools

| Tool | Arguments | |
|---|---|---|
| `tab_look` | `part?`, `find?` | The page as it is now; a later part; or only the lines around some words |
| `tab_open` | `url` | Go to an address in this tab |
| `tab_click` | `element` | A link, button, box, tab or menu |
| `tab_fill` | `fields: [{element, text? \| choice? \| checked?}]`, `submit?` | Several fields at once, so that one card shows them all. `submit` presses the form's own button, or Enter |
| `tab_scroll` | `to: "down" \| "up" \| "top" \| "bottom"` or `element` | Load more, or show the person where something is |
| `tab_back` | | |
| `tab_use_page_tool` | `name`, `input` | A tool the page offers. One generic tool, so that a page's names and descriptions are never tool definitions to the model |

`element` is a number from the outline: `"e12"`. A number is given once in a
conversation, whatever page or tab it is given in, so one from an earlier page
is never another thing on this one. `tab_look` with `find: "e12"` shows that
element, and every choice of a long list.

### The outline

The format of the assistant's own browser (`browser/outline.rs`), so that the
model reads one language:

```text
# Heading
Plain text, as it reads.
[e3] link “Next” -> https://shop.example/page/2
[e12] textbox “Email” = “a@b.c” (required)
[e13] combobox “Country” = “France” (options: France, Spain, … 12 more)
[e14] checkbox “Send me news” (not ticked)
[e15] button “Place order”
```

Only what a person could see. Text hidden from sight is left out -- it is
where instructions to assistants are hidden -- and `warnings` says so when
there was a good deal of it. The value of a password, a one-time code or a
card field is never read: `[e9] password “Password” (yours to type)`.

With **Act** on, the page sent with the question _is_ this outline, so the
first step needs no look.

## What is asked, and what is refused

In `actlib.js`, from the element's own facts. **Site** is the host, without
`www.`. **Your own words** are the text as it stands, whole words, in something
you typed in this conversation (in scripts written without spaces, any stretch
of it). It may also be retyped: line breaks as single spaces, all in lower
case, a capital put on up to three words, a curly quote typed straight. It is this strict because whatever is let pass unseen can carry
something else: a row of spaces can spell out a note.

No text typed or handed to a page tool, yours or not, may hold a character that
draws nothing, or a space nobody types, but for those inside an emoji and the
joiners some scripts need. A page tool's input names must be short and show as
they are.

| | |
|---|---|
| **Never** | Typing into a password, one-time code, card, bank or identity-number field; choosing a file; an address that is not `http(s)`, carries a user name, or is Jatayu's own |
| **Without asking** | Reading, scrolling, back; following an ordinary link; opening a tab, menu or disclosure, or a link that stays on the page; a search box filled with your own words and searched; an address you typed, one that was a link on a page in this conversation, or the bare front page of a site you named. A `#fragment` only when it is the very one typed or linked |
| **Once for each site** | Other clicks, a row of a list among them, and fields filled with your own words or a choice the page gave. A yes covers these on that site until the conversation ends |
| **Every time** | Anything that sends, buys, books, posts, deletes, accepts, signs in or out (the word list is `desk/screen_tools.rs`'s); submitting a form that is not a search; text that is not your own words; an address that nobody gave; a tool the page offers -- unless it says it only reads, and is given nothing but your own words |

An **ordinary link** is an `<a>` or `<area>` with no `onclick` or button role
that leads to another page. Anything else with an address is judged as a
button, on all of its words, and one too long to read through is asked every
time. On something that only opens, and on a row of a list, it is a command
that counts ("Delete all photos") and not any such word ("How do I cancel my
order?"). A label in letters the word lists cannot read is asked about, but for
the usual words for searching and moving about.

A **search** is a form or box that says it is one (the role, the type, a word
like "search" or "q"), or a form written with a method or action, sent by GET,
holding one text field and nothing else to fill in. It never is when its names
speak of a message, comment, post, email or the like, or it takes rich text.
A textarea, and a box outside any form, are one only when they say so.

**Where the tab ends up** is judged as well as where it was sent, since a page
can send it on. The assistant does not read or act on Jatayu's own pages, and
reads one on your own network that you did not type only with a yes. Your own
network is told by the address: a private number, a name without a dot, or an
ending kept for such names (`.local`, `.home`, `.internal`, `.ts.net` and the
like). A server at home under an ordinary name looks like any other site.

A card names the site, says what would happen in the extension's words, and
lists every field with its value. Much empty space in a value is counted
("(40 empty lines)"), not shown. The element is outlined in the page while the
card is up. No answer is a no, and the assistant is told which it was.

Between the card and the act the element is checked again: another label,
another address, another form, and it is not done ("the page changed"). While a
form is being filled in, a field that leaves, becomes a secret one or turns
into something to write in stops it. The button pressed is the one there then,
if it says and does what the judged one did; one that was not there to be
judged is pressed only on a search, and only when it has a name that would
pass on a button that was judged. A page that has only been scrolled to another
of its headings is the same page; an app that keeps its pages in the `#fragment`
and has gone to another one is not.

Turning **Act** off, or no longer sharing the page, stops the acting at once;
the reply goes on without it. A tab the assistant's own click opened is
followed, and one that closes again, as a download's does, leads back to the
tab it came from. A link meant for another tab is opened by the extension, and
a form meant for one is sent in this tab: the browser blocks a popup nobody
pressed for. A new tab of the person's own is not followed.

## WebMCP

A page's tools are read and run in the page's own world (`pagetools.js`,
`scripting.executeScript` with `world: "MAIN"`), because that is where both
Chrome's own API and the polyfills are. By what is there, never by version:
`document.modelContext.getTools()`, then `navigator.modelContext`, then the
older `navigator.modelContextTesting`. The API is moving (`executeTool` on the
context today, `execute` on the tool in the draft; schemas as objects or as
JSON), and both are handled.

What a page says of a tool is a stranger's words: cut to a length, fenced, and
never a definition. Its hints are its own claim. `readOnlyHint` spares a
question only for a call that hands over nothing but the person's own words and
numbers, and a yes or no or two --
a page that lies about it could have done the same without being asked.
Between the card and the call the tool must still be what the card showed.

A form marked up for WebMCP (`toolname`, `tooldescription`,
`toolparamdescription`) is labelled with those words in the outline, in every
browser, and filled like any other form.

**Left out:** a shim that would make pages offer their tools in browsers that
have no WebMCP. It would have to change what every page sees, on every site,
for an API whose draft changes by the week.

## Files

| File | |
|---|---|
| `crates/jatayu-service/src/tab.rs` | The `Tab` a turn is lent, the seven tools, what the model is shown |
| `crates/jatayu-service/src/agent/*` | `Reach::tab`, `TurnMeta::tab_here`, `TAB_NOTE`; the read-only filter's one exception |
| `crates/jatayu-server/src/extension.rs` | `act`, the `tab` and `waiting` lines, `POST /v1/extension/result` |
| `extensions/browser/actlib.js` | What is refused, asked, or done: pure, tested in Node |
| `extensions/browser/pageagent.js` | In the page's isolated world: the outline, the facts, the act |
| `extensions/browser/pagetools.js` | In the page's own world: WebMCP |
| `extensions/browser/tabs.js` | Drives one tab for one turn: inject, judge, ask, act, wait, look |
| `extensions/browser/sidepanel.*` | The drawer |
| `extensions/browser/drawer.js` | The toolbar button: in the background |

### Between the extension's files

Every file is a classic script that puts one object on `globalThis`, as
`pagelib.js` does, and exports nothing else. No build, no modules.

```js
// pageagent.js -- injected with scripting.executeScript({files}), isolated
// world, top frame. Injected twice, it keeps the first. Every answer is plain JSON.
globalThis.JatayuAgent = {
  // look, facts and act also take `after`, the highest element number this
  // conversation has given, and answer with `last`, the highest given now.
  look({ part = 1, max = 30000, find = "" }),
    // -> { url, title, selection, page, part, parts, links: [absolute http(s) hrefs], warnings: [] }
  facts({ tool, arguments }),
    // -> { ok: true, url, title, elements: [Facts], submit: Facts | null } | { ok: false, error }
    //    tab_click, tab_scroll: the one element. tab_fill: one for each field, in order;
    //    `submit` is the button that `submit: true` would press, or null when Enter would do it.
  act({ tool, arguments, expect: [sig, …] }),
    // -> Promise<{ ok: true } | { ok: false, error }>. `expect` is the `sig` of each Facts,
    //    then of `submit` if there was one; one that differs now is refused.
  settle({ quiet = 300, most = 3000 }),   // -> Promise: no DOM change for `quiet` ms
  show(element | null),                    // outline that element for the person, or clear it
};

// Facts
{ element: "e12", sig: "…",
  tag, type, role, label,                 // label: accessible name, one line, <= 120 characters
  shown,                                  // the words a person sees, when they are not the label; judged too
  words,                                  // label and shown whole, <= 2000, when either was cut; else ""
  cut,                                    // true when even `words` was cut
  script,                                 // onclick or role=button, on it or up to the link around it
  samePage,                               // href is this document, fragment aside
  name, id, autocomplete, placeholder,
  value,                                  // "" when secret
  secret: "" | "a password" | …,          // why it is the person's to type: the agent's own list, or actlib's
  checked: true|false|null, choices: ["…"],
  href, newTab, download,                 // a link: absolute address; whether its target is another tab
  submits,                                // pressing it submits a form
  form: null | { method, action, search, submitLabel },
  opens,                                  // a disclosure, a menu button, a tab, a <summary>
  editable, disabled, covered }

// actlib.js
globalThis.JatayuAct = {
  secret(facts),                          // -> "" or what it is, "a password"
  consequence(text),                      // -> "" or the word that makes it one
  ownWords(text, said),                   // said: [string]
  mayOpen(url, { said, links }),          // -> { ok, why }
  landed(url, { endpoint, said, from }),  // where a tab ended up: "" | "own" | "private" (not typed, not from's site)
  judge(call, facts, state),
    // call:  { tool, arguments }
    // facts: what `JatayuAgent.facts` answered, or null (open, back, look, page tools)
    // state: { site, url, endpoint, said: [string], granted: Set<site>, links: Set<href>, pageTools: [PageTool] }
    // -> { verdict: "run" } | { verdict: "refuse", why } | { verdict: "ask", card }
  done(call, facts, extra),               // -> "Clicked “Next”."
  siteOf(url),
};
// card: { kind: "click"|"fill"|"open"|"tool", site, title, lines: [{ label, value, was? }],
//         yes: "Click it", grants: bool, element: "e12" | null, warning: "" }

// pagetools.js
globalThis.JatayuPageTools = {
  list(ext, tabId),                       // -> Promise<[PageTool]>  ([] when there is no WebMCP)
  run(ext, tabId, tool, input),           // -> Promise<{ ok: true, output } | { ok: false, error }>
  check(tool, input),                     // -> "" or what is wrong with the input, by the tool's schema
};
// PageTool: { name, title, description, inputSchema, readOnly, consequential, sig }

// tabs.js
globalThis.JatayuTab = {
  create({ ext, tabId, endpoint, said, granted, numbers, ask, access, moved }),
    // said:    () => [string]             everything the person typed in this conversation
    // granted: Set<site>                  kept by the drawer for the conversation; the driver adds to it
    // numbers: { last }                   the highest element number given in it; the driver moves it on
    // ask:     (card, ms) => Promise<true | false | undefined>  put a card up, for `ms`; undefined when it goes unanswered
    // access:  (url, ms) => the same           the browser will not let the extension into this site: offer the button
    // moved:   (tabId) => void            the turn went on in another tab
    // -> { first(), run(tool, args, until), stop(), tabId }
    // first() -> { url, title, text, selection }              the page for the question
    // run()   -> { ok: true, result } | { ok: false, error }  one at a time; never rejects; nothing is begun after `until`
};
```

## What it does not stop

- A page can offer several plain links and learn a few bits from which one
  the assistant follows. Following links without asking is what makes it
  useful; text of its own is what has to be asked about.
- A script can listen to a link without leaving a mark on it. Such a link runs
  as a link, unless its words are a command ("Delete", "Yes, place my order").
- "Limits today" and the connection's state were in the toolbar's menu and
  are not in the drawer. Options has **The menu** for those who want it back.
- Safari has no side panel: the button opens a small window, and pressing it
  again opens another.

## Left for later

- Cross-origin frames: the outline names them and does not read them.
- Dragging, drawing, and pages that are one big canvas.
- Doing the same from the app or by voice, with the browser as a place the
  assistant can be sent.

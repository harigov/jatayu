# Pages that refuse Jatayu

Dec 25 2026. Asked for: some websites do not let Jatayu read their pages, and
even its own browser is turned away. Is there anything to be done?

`read_web_page` asked for a page and gave up when the site said no. Of 32 pages
tried once each, from a home connection, it read 12. The headless browser read 12
as well, not all the same ones, and nobody was told to try it: a refusal, a
check for robots and a page with nothing on it all came back looking like a page.

## The ways, in order

| | Way | What the site sees | Read, of the 32 |
| --- | --- | --- | --- |
| 1 | Asking for the page (`webpage::attempt`) | a program that says it is Jatayu | 14 |
| 2 | A browser nobody sees (`browser::reader`) | an ordinary Chrome, signed out, that says it is driven by a program | 22 with the first |
| 3 | The person's own browser (`browser::own`) | the browser it already knows | 31 |

`webpage::ways::read` tries the first, and the second when the first is
refused. The third is only used when the model asks for it by name, because the
person may have to be asked first. When all of it fails the model is told what
was tried, not to try again, and to look for another source or say plainly that
the page could not be read.

Counted on one afternoon on a Linux computer at home. The numbers move by two or
three from one run to the next, since a site also minds how often an address
has asked. What still refuses the second way: Reddit, Quora, the Wall Street
Journal, the New York Times, Reuters, the Economist, Yelp, Tripadvisor,
Glassdoor, and Amazon, which asks for a click first.

The 31 were opened by an extension in an ordinary Chrome, signed out. Later the
same day Reuters and the New York Times put a check in front of a profile made
that minute, so a browser somebody really uses is what they want to see.

## Decisions

- **Nothing is disguised.** No made-up user agent, no hiding
  `navigator.webdriver`, no copied network fingerprint, no solving of checks
  and no rented addresses. A site that wants proof of a person has refused,
  and that is what is said. What gets the second way in is only that it is a
  whole browser: headless Chrome says so in its own name, and many sites
  refuse the name.
- **A refusal is recognised, not guessed at** (`webpage::refusal`). A status
  that means no, the headers the large guards put on their own pages, a page
  that is only a check, a connection hung up on, and a page with next to
  nothing on it. "Not there" is not a refusal and is not tried again.
- **A check that passes by itself is waited for**, up to ten seconds. One that
  wants something done is left alone.
- **A page that is slow to fill in is waited for too.** Many send a frame and
  fetch the words after, so one with next to nothing on it is looked at again
  for some seconds, in all three browsers, before it counts as empty.
- **A line or two is the page only when nothing was refused.** "Please turn on
  JavaScript" followed by a refusal of the browser that did is a refusal.
- **The second way is under the switch that was there**, "Let Jatayu use a
  browser". It opens a stranger's page and runs its scripts, which is what
  that switch is about. When it is off, the model may say once that it would
  help.
- **The third way is a parameter, not a tool**: `their_browser` on
  `read_web_page`, in the schema only while a browser is connected. So a page
  brings the same things with it however it was read: the addresses on it
  count as found, a stranger's words are in the turn, and research takes what
  it needs from it.

## The browser nobody sees

`launch::Kind`. Which one is used depends on the system, because each has its
own way to have a window that is not drawn.

| | To act in | Only to read |
| --- | --- | --- |
| Linux | `Undrawn`: a whole ordinary window with nowhere to draw it (`--ozone-platform=headless`) | the same |
| macOS, Windows | `Headless` | `Windowless`: Chrome started with no window, and one hidden tab |

- **A hidden tab** (`Target.createTarget` with `hidden`) is Chrome 137 or
  later. It loads and runs a page as any tab does and is never drawn, so
  nothing in it can be scrolled or clicked where it appears to be. That is why
  acting stays headless there. Where a site refuses the headless one,
  `browser_open` reads the page in a hidden tab and says it can only be read.
- An older Chrome, or one without hidden tabs, falls back to headless.
- **Windows** hands the pipe over as two inheritable handles
  (`--remote-debugging-io-pipes`), since it has no numbered descriptors. Only
  those two are inheritable, and only while Chrome is started
  (`jatayu_os::process::inheritable`). Chrome ends when the pipe closes. This
  also gives Windows the browser it did not have before.
- **Keys and clicks count from the start** (`--allow-pre-commit-input`). Chrome
  throws them away until a page's first frame is drawn, and a window that has
  just started takes a second over that: text was typed and the Enter after it
  was lost. Headless Chrome does not do this, so only the Linux window did.
- Each page read this way has a browser and a profile of its own, deleted
  after. Two at once on a computer, a minute each at most.
- It goes through the same proxy as the other, so it cannot reach this
  computer or its network. What the proxy will not connect to is said to be out
  of reach (a 502), never a site's refusal.
- **It can open no other program.** Chrome hands a `mailto:` address to the
  person's mail program without a click, from any page that sends itself to
  one, headless or not. A script of Jatayu's own, in a world the page cannot
  reach, stops a page from leaving for anything but a page
  (`page::STAY_ON_PAGES`), so it stays there to be read. Behind it, each
  profile starts with the lists an administrator blocks addresses with
  (`launch::set_up`), which also catch what no script sees, a server that
  answers with such an address.
- **On a Mac a Chrome icon is in the Dock while a page is read.** No window
  opens and the focus stays where it was. Asking macOS to treat it as a
  background program was tried and changed nothing, and headless Chrome is the
  one the sites refuse. So it is said under the switch.
- **On a phone** it is the phone's own web view, out of sight, on the same
  terms: `host::reader`, and "Reading a site, natively" in
  [phone-own-vault.md](phone-own-vault.md). A phone that cannot promise them
  does not do it.

## Your own browser

The browser extension opens the page in a tab behind yours, waits for it to
load, writes it down with the same outline it uses beside a page, and closes the
tab. It clicks nothing and types nothing.

- **The page loads as it would for you**, signed in if you are. So Jatayu asks
  the first time for each site (`"own_browser"`), and a yes covers that site
  and no name under it: a yes to `example.com` is not one to
  `mail.example.com`. The list is in Settings → Web search → Access, and is
  not the list of safe websites, which says only that an address may be
  opened. No switch turns the question off, and no model can vouch for a site.
- A routine or a job with nobody to ask may use a site already on the list.
- A yes is to the site, not to one page of it, whatever the address holds: asking
  about each that could carry something out was asking about nearly every page.
- An address that reads as doing something (`own::acts`) is asked about every
  time: `/orders/cancel?id=5`, a sign-out, an unsubscribe, `/transfer?to=…`,
  `?add-to-cart=5`. Some sites act on an address alone, as whoever is signed in,
  and a yes to a site is a yes to reading it. Words like *pay* and *vote* count
  only as a whole part of the path or as what the query says to do, since
  headlines are full of them. The words are English ones.
- An address with another website's inside it, which may pass them on to that
  one, is asked about when it would be anywhere else.
- **Every card says what a yes is to** (`asking::OWN_BROWSER_TERMS`): the page
  opens signed in, and the site is not asked about again. On a phone's lock
  screen the address alone would have said neither.
- **A file is not kept.** An address can turn out to be one, and a page can
  start one down. The extension stops it and takes it off the list of
  downloads, which needs a permission of its own (`downloads`), asked for with
  the switch. Safari has no such list and asks the person itself.
- **A page that sends the tab to another site is not read** (`own::page_of`,
  and the extension before it). You said yes to one site.
- Never an address on this computer or its network, checked on both sides.
- **The switch is in the extension's options, off at first**, because it is the
  extension that needs the permission to read sites. It asks the browser for it
  then.

**How the app asks.** It cannot call a browser, so the extension asks the app:
`POST /v1/extension/wanted` is held for up to 20 seconds and answers with a page
to read or with nothing, and the page comes back on `/v1/extension/page`. Both
are commands (`wanted_page`, `answer_page`) under the `ask` permission the
browser was given when it was connected, so it works the same when the vault is
on another computer. A page is handed to one browser, and only that browser's
answer is taken. A browser counts as connected while it is asking or has within
the last minute. `hello` says `read` when the app can do this.

## Left out

- The Feed's full articles, recipes and link cards still ask for a page once.
  They work through many addresses with nobody waiting, and a browser for each
  would be a lot of Chrome.
- Signing Jatayu's own browser in to anything.

## Tried, and not

A person's Linux computer, and GitHub's Mac and Windows with Chrome 159: the
tests in `browser::live` passed on all three. A hidden tab opened, read pages
and ended with its pipe, and no window was on the screen, not even after a page
asked for one. Edge does the same on Windows. The
iPhone's rules against local addresses were tried in a Mac's WebKit, which
without them goes to this computer past the proxy.

Not tried yet:

- A real phone of either kind.
- Safari and Firefox with the extension.
- A site with a check that has to be answered, in your own browser: it is
  reported as one, and the page is left for you to open.

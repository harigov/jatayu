# Links and videos, in a conversation and in what you write

Dec 25 2026. Asked for: that the assistant find YouTube videos and share them
when that helps, and links to products and articles, in one general way; and
that a video play in the chat itself. Then, while it was being built: that a
video play in notes, the journal, events, goals, projects and tasks too, which
is [further down](#videos-in-what-you-write).

Two tools, and one kind of card:

- **`web_search`** has a `kind`. `videos` searches YouTube and says who made
  each video and how long it runs. Anything else that can be found and shown
  needs nothing new here: a page is a page.
- **`show_links`** takes up to six addresses, each with a title and a few words
  on why, and draws them with the reply. It works out what each address is
  worth asking for. A video gets a player; a page gets its picture, and its
  price when the page states one.

## Who decides what

| Question                         | Answered by                                                                |
| -------------------------------- | -------------------------------------------------------------------------- |
| Whether a card would help at all | the model, from the tool's description and one line of the prompt          |
| What a page is called            | the model, since it knows why it chose the page; a video uses its own name |
| Whose site it is                 | the address, never the model or the page (`links::site_of`)                |
| What it costs                    | the page's structured data, and only when there is one price for one thing |
| Whether a video plays here       | YouTube, asked about that video as the card is made                        |

## Reusable pieces

| Module                                              | What it does                                                                                              |
| --------------------------------------------------- | --------------------------------------------------------------------------------------------------------- |
| `jatayu_core::websearch::videos`                    | YouTube's addresses, its results page and its answer about one video: all parsing, no network             |
| `jatayu_core::websearch::links`                     | what a page says about itself (`page_card`), whose site an address is, whether two addresses are one page |
| `jatayu_core::agent::LinkCard`                      | the card, stored on the tool's message with its picture as a blob                                         |
| `jatayu_core::websearch::video_book`                | what YouTube said about each video met before, kept in the vault                                          |
| `jatayu_service::links`                             | `show_links` and `video_card`: fetching, the picture, what the model is told                              |
| `ui/src/lib/video/youtube.ts`                       | which addresses are a video, held to the same table as the Rust (`video-addresses.json`)                  |
| `ui/src/lib/video/player-page.ts`                   | the page a video plays in, and stopping and pausing it                                                    |
| `ui/src/components/video/VideoCard.svelte`          | the player: a picture until Play                                                                          |
| `ui/src/components/video/VideoLinks.svelte`         | the players for whatever a plain text links to: `<VideoLinks {text} />` under any field                   |
| `ui/src/lib/editor/video-links.ts`                  | the same in the editor, under a link on its own line                                                      |
| `ui/src/lib/assistant/links.ts`, `LinkCards.svelte` | the cards in a conversation, and their line of facts                                                      |
| `jatayu-server/src/routes/video.rs`, `site/watch/`  | the two pages a video plays in, below                                                                     |

**Adding another kind of player** (Vimeo, a podcast) is a `provider`: an
address rule beside `videos::video_at`, a branch in `links::card`, one in
`playerUrl`, one in `video.html`, and one in `site/watch/watch.js`. A version of the app that does
not know a provider draws an ordinary link.

## Videos in what you write

| Where                                                                                                                                 | What plays                            |
| ------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------- |
| A note, a journal entry                                                                                                               | a link on a line of its own           |
| A task's, project's, time block's or Library item's notes; an event's description; why a goal matters, what done looks like, its plan | any link, up to four, under the field |

- **Drawn, never stored.** In the editor it is a decoration, not a new kind of
  block. A device that had not been updated would have opened a note with a
  block it did not know as an empty one, and could have saved it so. The
  assistant, exports and search see the link that was written.
- **On its own line**, because a link in a sentence is a reference, and a
  player in the middle of a paragraph is an interruption. Plain fields have no
  such lines to speak of, so there any link will do.
- **YouTube is asked once** what a video is called and for its picture, and
  the answer is kept (`video_book`, sealed like everything else, the last four
  hundred). It is one record and not a field on each task, note and event,
  since the same video is linked from several and none of them owns it.
- **Not for words somebody else wrote.** An event you did not make draws its
  player without asking, and YouTube hears of it when you press Play.
- **Typing does not stop it.** The player keeps its key through an edit
  elsewhere in the note.
- **Projects had nowhere to see their notes** outside a tooltip. They are now a
  quiet field on the project's page.

Mail is left alone: a message is somebody else's page, and its links open in
the browser as they always have.

## Why a video plays in a page of the website

YouTube has refused, since late 2025, to play in a page that does not say
which site it is on ("error 153"), and [its rules](https://developers.google.com/youtube/terms/required-minimum-functionality)
ask for that. The app's windows on Linux, a Mac and an iPhone are at
`tauri://localhost`, which a browser never puts in a `Referer`. So the player
is inside `https://getjatayu.app/watch/`, which is a website.

The window does not frame that page itself. Whatever a window's `frame-src`
names, any frame in it may go to, and an infographic is a frame holding a page
the model wrote: it could have sent itself to `getjatayu.app/watch/?` followed
by everything it was drawn from. So there is one more page, the app's own
(`jatayu://video/`, or `/web/video` over web access), whose policy is the only
one that names the website. It passes on a video's id and where to start, and
does nothing in a frame without an origin, which is what an infographic's is.

| Page                                  | Whose       | May frame                                 |
| ------------------------------------- | ----------- | ----------------------------------------- |
| the window                            | the app     | the app's own pages                       |
| `jatayu-server/src/routes/video.html` | the app     | `https://getjatayu.app/watch/`            |
| `site/watch/`                         | the website | `https://www.youtube-nocookie.com/embed/` |

Tried and left out:

- _Framing YouTube directly._ It works on Windows, Android and the web app, and
  shows error 153 everywhere else.
- _A page served by the app at `http://localhost`._ It opens a port on every
  computer for one feature.
- _Fetching the video ourselves._ It is against YouTube's terms, and breaks
  every few weeks.

The video is named after the `#`, which no browser sends, so the website is
never told what anybody watched.

## What leaves the computer

- Searching for videos sends the words to YouTube. If YouTube does not answer,
  the search engine in Settings is asked for its pages about videos instead.
- Showing a card asks for that page once, and for its one picture. Some shops
  (Amazon is one) answer a program with an empty page. For those the title and
  the site go to the same picture search `search_images` uses, and a picture is
  taken only if the search says it is on that very page.
- All of that is done when the card is made. Reading the conversation later,
  on any device, asks nobody for anything.
- A video linked in something you wrote is asked about once, by its id.
- Pressing Play loads the website's page and YouTube's player.

## The rule about made-up addresses

A card fetches its page, so its address could carry words out, as
`read_web_page`'s could. It is held to the same rule (`fetch_question`), and
refused rather than asked about: nobody needs a question about a card, and the
model can still write the address in its reply, where it is opened only if
somebody presses it. A video is never held back, because all that can be sent
is eleven characters, to YouTube.

What was shown is told to the model beside the person's next message, so
"open the second one" means something. It is not put in the assistant's own
earlier reply: a model copies what it sees itself having written.

## Where it is not offered

Jobs, whose answer is a note; replies the panel draws on their own; the
browser extension's drawer, which draws only words. In a spoken conversation
it is offered, and the model is told that the cards are in the conversation for
later and that the person may have only its voice.

## Not done

- No Amazon search of its own. A web search finds the page.
- A price is as old as the message. The card does not check it again.
- No player for a video linked in mail, or for any site but YouTube.
- Real phones, a Mac and Windows have not been tried.

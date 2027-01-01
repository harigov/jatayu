# What a finger does on a phone

Dec 31 2026. Asked for: "review all the screens and interactions on mobile and see
if we're using/supporting proper mobile gestures like slide left/right, pinch to
zoom, etc. In some screens, I noticed that the interactions don't work and make it
appear non-native."

Every screen was read for it, app by app. What was wrong was the same few things in
many places:

- **A drag that did nothing.** Rows with HTML's `draggable` took the long press and
  then lost the finger: tasks, the board, Up Next, a session's steps, cards on Home.
  Events could not be moved or drawn. Order was changed by pressing ↑ and ↓.
- **A swipe where other apps have one, and here only a ‹ and a ›**: days, weeks,
  months, stories, conversations, briefs.
- **A swipe on some lists and not others.** Mail and Tasks had it; Notes, Files,
  the Feed, Money, medicines and the rest did not.
- **Pictures that could not be looked at closely.** Only Files had a viewer, and a
  pinch in it did nothing. In the app, a pinch zoomed the app.
- **Sheets, the player and the viewers** closed only from a button.
- **The look of a mouse.** A tapped row kept its hover colour; charts read out a
  value only under a pointer.
- **Wide mail** ran off the side of the screen.

## What was decided

- **Shared parts, and one owner for a touch.** Written one at a time, a page's swipe,
  its rows' swipes, a chart's and the way back all answer the same drag. So each
  gesture is one part in `ui/src/lib/ui`, and the first that is sure takes the touch
  (`takeTouch` in `finger.ts`). Innermost wins; the screen's left edge belongs to the
  way back before any of them.
- **Never the only way.** A gesture presses a button or a menu's row that is there.
  Where there was none (moving a task, putting a list in order) the arrows and the
  menu stay beside the drag.
- **A swipe deletes only what can be brought back**, and says which as it goes. Where
  the app asks first, the swipe asks too. Nothing that is gone for good is on a swipe.
- **Held, then moved.** A list has to scroll, so a task or an event is picked up by
  holding it. The menu that a long press always opened comes when the finger lifts
  without having moved.
- **Handles for lists put in order by hand.** A row that is swiped and held already
  has no third thing left, and a handle says that it can be moved.
- **The app is not zoomed, what is in it is**, in the phone app. In a phone's browser
  the page still zooms, which is how some people read.
- **`:hover` is rewritten, not removed.** `scripts/touch-hover.mjs` turns every one
  into “while pressed” on a touched screen as the styles are built, so that nobody has
  to remember to. A mouse on a tablet or a touch laptop still hovers.
- **Back goes over steps too**: the questions of the interview, a folder in a folder.
  Layers that close together are one step of the browser's history: closed one by one,
  a step was lost and the next Back did nothing.
- **Right-click on a set in a workout opens a menu.** It used to delete the set, with a
  mouse as with a finger.

## Left out, and why

- **Pinching a message.** It is in a sandboxed frame, which keeps its touches to
  itself. Letting it run a script to pass them on is not worth what the sandbox is
  for. Wide mail is fitted to the screen, with a button for its full size.
- **Dragging across photos to pick many, and a quick scroller by month.** Worth doing,
  each on its own.
- **A slider through a PDF's pages.**
- **An event's top edge, and dragging it to another day.** A phone shows one day, and
  the menu and the form move it.
- **Tapping the phone's own status bar to go to the top.** The page's title does it. An
  iPhone tells only a page that scrolls as a whole.
- **Choosing what a swipe does.** One setting for each list is a page of Settings
  nobody asked for. If one is, `SwipeRow`'s callers are the place.

## Checked

`ui/scripts/gestures.test.mjs` holds the rules: how far, how fast, who wins.
`ui/scripts/phone/gestures.mjs` makes the gestures with real touches in Chromium, at
a phone's size. What it cannot say is how they feel in the hand, or what an iPhone's
WebKit does with them: those want the phone.

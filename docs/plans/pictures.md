# Pictures for the assistant

> **Delivered.** This is the record of what was decided and why; the code is
> `jatayu_service::pictures`, `Turn::pictures` and `replay` in
> `jatayu_service::agent`, `Incoming::Showed`, and the composer in
> `ui/src/components/ChatThread.svelte`.

Somebody can send the assistant a picture -- a receipt, a plant, a
screenshot of an error -- from the composer (the paperclip, a paste, or a
drop) or from their phone app, and ask about it.

## Decisions

- **Kept for as long as the conversation is.** The owner expects something like a
  hundred pictures a year. At a few hundred kilobytes each once made small,
  that is tens of megabytes a year in the sealed blob store, which is not
  worth a retention policy. A picture is deleted when its conversation is:
  garbage collection then finds nothing referring to it.
- **Made small once, on the way in.** `pictures::prepare` turns a picture
  the right way up, fits it inside 2048 pixels (the box OpenAI fits every
  picture into before looking at it), and encodes it again -- always, so
  a photograph's location and camera never reach the provider, or the
  vault. It is a JPEG if it came as one, and otherwise whichever of PNG and
  JPEG is smaller: a screenshot stays a sharp PNG, and a photograph saved as
  a PNG becomes a JPEG. Only the small copy is kept; the original the
  composer uploaded is collected like any unreferenced blob.
- **Refused, not kept as it came.** Unlike a cover, a picture that cannot be
  read (HEIC, SVG, not a picture) or is over 32 MB is refused, with a
  sentence, while the person is still choosing what to send -- the provider
  would only refuse it later. At most four go with one message.
- **On the message, not in a table of their own.** `Message.attachments` is
  the journal's own `Attachment` type, inside the sealed payload, so there
  is no schema step. Garbage collection walks it through
  `AgentStore::attachment_blob_refs`; without that walk the first sweep after
  a day would take every picture out of every conversation.
- **Shown again for three of the person's messages, then named.** Every
  turn replays the thread, and a picture costs a thousand tokens or so on
  every turn it is shown in. The picture's own message and the person's next
  two carry it (`PICTURE_TURNS`); after that the model is told that a
  picture by that name was sent there and is no longer shown, and to ask
  for it again if it needs it. Each picture shown counts as 4,000
  characters against the history budget.
- **A turn that shows a picture is held to the rules for one that has read
  mail.** A picture is often a screenshot of somebody else's words, and a
  model that has read them may have been told what to search for or which
  page to open. So while any picture is in what the model is shown, a web
  search or a fetch of an address stops to ask first (`mail_read_this_turn`).
  Nothing read off a picture becomes a trusted address either: provenance
  still comes only from what the person typed.
- **A model that cannot see says so.** The usual providers' refusals
  (OpenAI, OpenRouter, LM Studio, vLLM) are read by `llm::refused_pictures`
  and become "the model the assistant runs on cannot look at pictures".
  Some local servers drop the picture silently instead, and nothing can tell
  that from an answer. There is no "can see" setting per tier: the refusal
  is the signal.

## From the phone

A picture with a caption is a turn at once. One without is held for what is
said next (`PICTURE_WAIT`, a minute): a phone more often sends the photo and
then the question than both together. Further pictures sent meanwhile are
gathered with it; if nothing is said, they are answered on their own. A
command while pictures wait sends them first. A picture never answers a
waiting question -- it is the owner moving on. The vault's copy is the only
one kept.

## Testing

- `pictures.rs`: sizes, the EXIF block gone, PNG kept for a screenshot,
  refusals.
- `tests/chat.rs` in the service: a picture reaches the model as an
  `image_url` part, is shown for three turns and then named, the rail's
  `prepare_picture` → `send_message` path, refusals before anything is
  written.
- The conformance suite: a picture in a conversation survives garbage
  collection, and goes once the conversation does.

## Not done

- The assistant looking at pictures already in the vault (a journal photo, a
  mail attachment, a cover). OpenAI's chat completions refuse a picture in a
  tool's result, so this needs the picture sent as a message of its own, or
  described by a separate call, and mail's access gate in front of it.
- PDFs and other documents.
- Nov 2026: Tauri's own drag-and-drop (`dragDropEnabled`) is switched off, so
  a file dropped from the desktop reaches the page's `drop` event -- mail's
  compose sheet wanted it. Nothing listened for Tauri's drop events. A drop
  onto the composer here is still untried in the real app.

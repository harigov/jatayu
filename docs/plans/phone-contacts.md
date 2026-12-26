# The people already on your phone

Since `within-reach.md` (section 4), the switch is in Settings → Accounts → **On this
phone**, not Keeping in touch, and the same row is offered in setup, after pairing a phone
and on an empty Contacts shelf. Turning it on turns Library on.

December 2026. Follows `iphone-calendars.md` (the pattern this copies) and
`keep-in-touch.md` (what it is for). The person asked for their phone's contacts in
the Library, as the start of keeping in touch.

## What was decided

- **One switch, on the phone**, in Settings → Keeping in touch → **Contacts on
  this phone**: **Add them to Contacts**. The system's question comes only after it is
  turned on. On an iPhone they may choose only some people; those are the ones that come.
- **Both phones.** iPhone reads `CNContactStore`; Android `ContactsContract`, with
  `READ_CONTACTS`.
- **The phone sends; nothing asks it.** Read-only: nothing is written to the phone.
- **A person is an item on the Contacts shelf**, like any other, with
  `source: "phone"`. They can be edited, deleted, given a circle. No second address book.
- **It adds and fills in; it never takes away or writes over.** For each contact:
  1. known already (its phone id is in the vault's list): a field still as the
     phone last sent it takes the phone's new value; a field the person changed or
     cleared is theirs and stays;
  2. not known, but surely somebody on the shelf (same email, same telephone, or the
     same whole name when that is one person): that card, with only its empty fields
     filled;
  3. otherwise a new card.
- **"Surely" is strict**, because two people merged into one card is harder to
  notice than one person on two cards:
  - a card another of the phone's contacts already went to takes a second only
    when their names share a word, so two people on a home's one number stay two;
  - the same whole name is not enough when both have an email or a number and
    none of them is the same;
  - telephone numbers of nine digits or more match on their last nine; a shorter
    one must match digit for digit, and one under six (an extension) matches nobody.
- **A value taken off the phone stays on the card.** It may be the only place it
  is written down.
- **Somebody they deleted stays deleted.** The list keeps the phone id of a card
  that has gone, and what it said, so a contact whose id changed is recognised.
- **Removed from the phone: the card stays.** It may have a history by then.
- **The list is in the vault** (`PhoneBook`, one sealed record), not on the
  phone: a phone paired again, or a second phone with the same address book, adds
  nobody twice.
- **Only people.** A contact with no personal name (a company, a voicemail
  number) is left out.
- **What comes:** name, nicknames, emails, telephones, company, address, website,
  birthday, dates (anniversary). **Not** notes (Apple needs a permission for
  those; they are private) and, for now, not pictures.
- **A shelf full of numbers is not a circle.** A card from the phone with no
  circle and no days set is **not** somebody Jatayu writes birthday suggestions
  about, and gives way when a first name in the journal could be them or somebody the
  person did put in a circle (`keepintouch::kept_close`).
- **Then choose who matters.** **Choose who to keep in touch with** lists everybody
  without a circle, with a search and a circle beside each name, saved as it is chosen. It opens
  from Settings, and from the Contacts shelf, on a computer as well.
- **Turning it off keeps the cards**, and offers to remove the ones it added that
  nobody has touched: no circle, no history, nothing changed. They go to Recently
  deleted, and turning it on again brings them back.
- **Two phones, one list.** Removing takes away every phone's untouched cards, since
  two phones may both have a person. The list counts the times (`cleared`), every report
  says the count, and a phone that is still on sends its people again when it has moved.
- **A new name is not a new person.** Android writes the name of a contact kept only
  on the phone into its `LOOKUP_KEY`, so that part is left off and the phone's own id
  put in front. Linking two contacts still changes the key; then an email, a number or
  the name finds the card. The other way round, those ids start again when a phone's
contacts are cleared and read back in: an id whose name shares no word with the last,
and who is reached some other way, is somebody else and is looked for afresh.

## The shape of it

Native, through the `jatayu-phone` plugin. Three commands, both phones:
`contacts` → `{ access }`; `contactsAllow` asks and → `{ access }`;
`contactsRead` → `{ contacts: PhoneContact[] }`. `access` is `granted`,
`limited` (iOS 18, some people chosen), `ask` or `denied`. At most 20,000 contacts;
text at most 500 characters a field, 20 values a list.

```ts
interface PhoneContact {
  id: string            // CNContact.identifier | LOOKUP_KEY, or {ANDROID_ID}:{account}r{contact}
  name: string          // the whole name, as the phone shows it. Never empty
  nicknames: string[]
  emails: string[]
  phones: string[]
  company: string
  address: string       // one address, lines separated by \n
  url: string
  birthday: string | null   // "1984-03-09", or "03-09" with no year
  dates: { label: string; date: string }[]   // the same two forms
}
```

Service, scope Library, refused to anything but a phone (`phonecal::phone_of`):

- `record_phone_contacts { contacts: PhoneContact[] }` →
  `PhoneContactsReport { added, updated, unchanged, skipped, cleared }`. At most 500 a
  call; an empty one only asks for `cleared`; `idle`.
  `NOT_FOUND` when there is no Contacts shelf.
- `remove_phone_contacts {}` → `{ removed }`: the untouched ones, and forgets them.

Vault: `Vault::record_phone_contacts(&[PhoneContact], now)`,
`Vault::remove_phone_contacts()`; `LibraryStore::phone_book / put_phone_book`,
singleton table `phone_book`, AAD `jatayu.phone_book.v1`. Types and merging in
`jatayu-core/src/phonebook.rs`.

App shell (`phone/contacts.rs`, `phone/contacts_shell.rs`, `phone.json`'s `contacts`):

- `phone_contacts()`, `phone_contacts_allow()`, `phone_contacts_keep(on, remove)`,
  each → `PhoneContactsStatus { available, access, on, count, lastAt, lastError }`.
- `ContactsConfig { on, sent, count, cleared, last }`: `sent` is a digest of everything
  last accepted. A sync reads, and sends only when the digest or `cleared` differs, in calls
  of 500.
- A new pairing turns it off and says so, like calendars. A restored copy clears `sent`.

Facts: `email` and `phone` hold several, separated by `, `; `aliases` and
`key_dates` one to a line; a birthday with no year goes in `key_dates` as
`Birthday: MM-DD`; the new card's status is `active` ("In touch").

## Not done

Pictures. Writing back to the phone. An address book on a computer or in an
account (Google Contacts, CardDAV).

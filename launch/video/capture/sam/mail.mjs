// Sam's mailbox for the lessons: a freelance illustrator's week, put in place
// of the demo's filler. Two accounts: Studio (writing help on) and Personal.
//
// A lesson that wants one more conversation adds it with `rewrites` or passes
// its own list to `mailbox()`. Every person and company here is invented.

const P = {
  me: ['Sam Weatherby', 'sam@studio.weatherby.example.com'],
  petra: ['Petra Raman', 'petra@tidewick.example.com'],
  marcus: ['Marcus Webb', 'marcus@riversidemarket.example.com'],
  sofia: ['Sofia Alonso', 'sofia@ledgerandlark.example.com'],
  ana: ['Ana Ferreira', 'ana@ferreira.example.com'],
  tom: ['Tom Fenwick', 'tom.fenwick@example.com'],
  nadia: ['Nadia Osei', 'nadia@oseimaps.example.com'],
  yuki: ['Yuki Tanaka', 'yuki.tanaka@example.com'],
  dad: ['Dad', 'dad@weatherby.example.com'],
  harold: ['Harold Finch', 'harold@boatclub.example.com'],
  harbour: ['The Harbour Review', 'newsletter@harbour.example.com'],
  sketch: ['The Morning Sketch', 'hello@morning-sketch.example.com'],
  shortlist: ['The Short List', 'daily@shortlist.example.com'],
  northwind: ['Northwind Outfitters', 'offers@northwind.example.com'],
  pine: ['Paper & Pine', 'shop@paperandpine.example.com'],
  transit: ['Lisbon Transit', 'noreply@transit.example.com'],
  folio: ['Folio', 'notifications@folio.example.com'],
  papelaria: ['Papelaria Central', 'shipping@papelaria.example.com'],
  ledgerly: ['Ledgerly', 'receipts@ledgerly.example.com'],
  // New to Sam: who the Screener holds.
  elena: ['Elena Duarte', 'elena@casadolivro.example.com'],
  growth: ['Kyle Barrow', 'kyle@barrow.example.com'],
  prints: ['Bright Prints', 'hello@brightprints.example.com'],
}

const list = (site) => ({ links: [`mailto:unsubscribe@${site}?subject=unsubscribe`, `https://${site}/unsubscribe?u=8f2c41`], oneClick: true })

/** hoursAgo is from the lesson's "now" (Monday 7 December, 08:20 unless it
 *  says otherwise). A message is [who, hoursAgo, text]; paragraphs are split
 *  by a blank line. */
export const THREADS = [
  {
    id: 'th-cover', subject: 'The cover: which one do we take forward?', category: 'priority', follow: 'reply', unread: true,
    messages: [
      ['petra', 96, 'Hi Sam,\n\nSales meets on Monday morning. Can you send three cover ideas for The Lantern Keeper before then? Rough is fine.\n\nPetra'],
      ['me', 74, 'Hi Petra,\n\nHere are three: A is the lighthouse at night, B is the girl holding the lantern, C is the map.\n\nSam'],
      ['petra', 70, 'These are lovely, thank you. One question from Sales: can B work without the gold foil? Foil adds six days at the printer.\n\nPetra'],
      ['me', 66, 'It can. I’d swap the foil for a warm yellow, and it would still glow on the shelf.\n\nSam'],
      ['petra', 0.5, 'Hi Sam,\n\nGood news: the whole room picked B, the girl with the lantern, without the foil.\n\nCould you send the finished cover by Thursday at noon? The printer locks the file on Friday. The title needs to sit a little higher, and please leave 12 mm for the spine.\n\nAre you free for a short call on Wednesday at 3 to go over the spine?\n\nPetra'],
    ],
  },
  {
    id: 'th-stall', subject: 'Can you confirm the market stall by tonight?', category: 'priority', follow: 'reply', unread: true,
    messages: [['marcus', 11, 'Hi Sam,\n\nStall 14 is yours for Saturday the 19th if you want it. It’s the corner one by the café, 40 euros for the day.\n\nI need a yes or a no by tonight so I can tell the organizers.\n\nMarcus']],
  },
  {
    id: 'th-licence', subject: 'License terms need your sign-off before Friday', category: 'priority', attachments: [['license-terms.pdf', 'application/pdf', 214000, 'pdf']],
    messages: [
      ['sofia', 40, 'Hi Sam,\n\nThe terms for the calendar prints are attached. Two years, Europe only, and you keep the originals.\n\nCould you sign before Friday?\n\nSofia'],
    ],
  },
  {
    id: 'th-tiles', subject: 'Sunday at the tile museum?', category: 'important', account: 'personal',
    messages: [['ana', 14, 'There’s a new show on until January. Shall we go on Sunday at 11, and get lunch after?\n\nAna']],
  },
  {
    id: 'th-photos', subject: 'Photos from the weekend', category: 'important', account: 'personal', unread: true, starred: true, attachments: [['ferry-sunset.jpg', 'image/jpeg', 2400000, 'image']],
    messages: [['tom', 20, 'The one on the ferry came out best. The rest are in the shared album.\n\nTom']],
  },
  {
    id: 'th-schedule', subject: 'Re: the picture book schedule', category: 'important',
    messages: [
      ['me', 52, 'Hi Yuki,\n\nChapter four is sketched. Chapter five starts next week.\n\nSam'],
      ['yuki', 45, 'Perfect, that keeps us on track. No rush on five before the holidays.\n\nYuki'],
    ],
  },
  {
    id: 'th-dad', subject: 'Flights for Christmas', category: 'important', account: 'personal',
    messages: [['dad', 60, 'The Wednesday one gets in at 4. I’ll pick you up. Bring the drawings!\n\nDad']],
  },
  {
    id: 'th-invoice', subject: 'Invoice 0142 for the map illustrations', category: 'important', box: 'sent', follow: 'nudge',
    messages: [['me', 8 * 24, 'Hi Nadia,\n\nInvoice 0142 for the four maps is attached. It’s due on December 1.\n\nThank you,\nSam', 'nadia']],
  },
  { id: 'th-harbour', subject: 'The week in five stories', category: 'newsletter', unread: true, list: list('harbour.example.com'), letter: true, messages: [['harbour', 3, 'A port that runs on tides, the last lighthouse keeper in Porto, and three more long reads for your weekend.']] },
  { id: 'th-sketch', subject: 'One drawing a day: hands', category: 'newsletter', unread: true, list: list('morning-sketch.example.com'), letter: true, messages: [['sketch', 2, 'Today: how to draw a hand holding something. Start with the thing it holds.']] },
  { id: 'th-short', subject: 'Seven links for Monday', category: 'newsletter', unread: true, list: list('shortlist.example.com'), letter: true, messages: [['shortlist', 1.6, 'A better way to mix greens, why old maps are wrong on purpose, and five more.']] },
  { id: 'th-north', subject: 'Up to 40% off, this weekend only', category: 'promotion', unread: true, list: list('northwind.example.com'), letter: true, messages: [['northwind', 26, 'Jackets, boots and everything between. Ends Sunday.']] },
  { id: 'th-pine', subject: 'New papers for winter', category: 'promotion', unread: true, list: list('paperandpine.example.com'), letter: true, messages: [['pine', 31, 'Cold pressed, 300 gsm, in four new whites.']] },
  { id: 'th-order', subject: 'Your order has shipped', category: 'notification', messages: [['papelaria', 18, 'Two brushes and a pad of cotton paper are on their way. They should arrive on Tuesday.']] },
  { id: 'th-folio', subject: 'New comment on your portfolio', category: 'notification', unread: true, list: list('folio.example.com'), messages: [['folio', 22, 'Somebody left a comment on “Lantern, study 3”.']] },
  { id: 'th-receipt', subject: 'Receipt for your payment', category: 'notification', messages: [['ledgerly', 50, 'You paid 12.00 euros for Ledgerly Solo. Thank you.']] },
  { id: 'th-transit', subject: 'Line 28 runs late on Tuesday', category: 'notification', messages: [['transit', 28, 'Track work between Graça and Estrela until 10:00.']] },
  { id: 'th-elena', subject: 'A mural for our bookshop?', category: 'important', unread: true, messages: [['elena', 5, 'Hello Sam,\n\nI run Casa do Livro in Setúbal and saw your lighthouse drawings. Would you paint one wall for us in spring?\n\nElena Duarte']] },
  { id: 'th-kyle', subject: 'Quick question about your website', category: 'other', unread: true, messages: [['growth', 30, 'I can get you to page one in 30 days. Worth 15 minutes?']] },
  { id: 'th-prints', subject: 'Your art on mugs', category: 'other', unread: true, messages: [['prints', 47, 'We print on 60 products. Reply YES to start.']] },
  { id: 'th-boat', subject: 'Boat club dinner, Thursday at 8', category: 'important', box: 'archive', account: 'personal', messages: [['harold', 80, 'Usual table. Tell me if you’re bringing somebody.\n\nHarold']] },
  { id: 'th-contract', subject: 'The Lantern Keeper: signed contract', category: 'important', box: 'archive', attachments: [['lantern-keeper-contract.pdf', 'application/pdf', 380000, 'pdf']], messages: [['petra', 30 * 24, 'Hi Sam,\n\nSigned by both of us and attached. The second payment is due when the cover is delivered.\n\nPetra']] },
  { id: 'th-spam', subject: 'You have won a parcel', category: 'other', box: 'spam', messages: [['prints', 90, 'Claim it now.']] },
]

/** Who writes a lot and is never read: what Quick cleanup finds. Each is this
 *  many older messages, a conversation apiece. */
export const NOISE = [
  ['northwind', 'promotion', ['Last chance: 30% off', 'New in: rain jackets', 'We miss you', 'Free shipping ends tonight', 'The boot edit', 'Two for one on socks', 'Your size is back', 'Extra 10% today', 'Autumn, sorted', 'The weekend sale'], 2.2],
  ['shortlist', 'newsletter', ['Seven links for Friday', 'Seven links for Thursday', 'Seven links for Wednesday', 'Seven links for Tuesday', 'Seven links for last Monday', 'The best of November', 'Seven links for a rainy day', 'Seven links, late edition'], 1.4],
  ['pine', 'promotion', ['A brush for every wash', 'Paper of the month', 'Inks are back', 'Gift cards, by email', 'The studio sale'], 4],
  ['folio', 'notification', ['Somebody liked “Harbor at six”', 'Your weekly numbers', 'Three new followers', 'Somebody saved “Lantern, study 2”', 'Your weekly numbers', 'Finish your profile'], 3.1],
]

/** The code that puts it in the demo's mailbox, added to the end of
 *  `mock-mail.ts` as it is served. */
export function mailbox({ threads = THREADS, noise = NOISE, more = [], screener = ['elena', 'growth', 'prints'], tidy = true } = {}) {
  const all = [...more, ...threads].map((t) => ({ ...t, messages: t.messages.map(([who, h, text, to]) => ({ from: P[who] ?? who, h, text, to: to ? (P[to] ?? to) : null, me: who === 'me' })) }))
  let day = 6
  for (const [who, category, subjects, every] of tidy ? noise : [])
    subjects.forEach((subject, n) => all.push({ id: `th-${who}-${n}`, subject, category, unread: true, letter: true, list: list(P[who][1].split('@')[1]), messages: [{ from: P[who], h: (day + n * every) * 24, text: subject, to: null }] }))
  return `
;(() => {
  const T = ${JSON.stringify(all)};
  const ME_ = { studio: addr('Sam Weatherby', 'sam@studio.weatherby.example.com'), personal: addr('Sam Weatherby', 'sam@weatherby.example.com') };
  ME.name = 'Sam Weatherby';
  seed.threads.length = 0; seed.messages.clear(); seed.bodies.clear(); seed.threadMailboxes.clear(); seed.attachments.clear(); seed.recentActions.clear(); drafts.length = 0;
  const esc = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;');
  for (const t of T) {
    const account = t.account === 'personal' ? FASTMAIL : GOOGLE;
    const me = ME_[t.account === 'personal' ? 'personal' : 'studio'];
    const other = t.messages.find((m) => !m.me)?.from;
    const parts = [];
    const ids = t.messages.map((m, i) => {
      const id = 'msg-' + t.id.slice(3) + '-' + (i + 1);
      const from = m.me ? me : addr(m.from[0], m.from[1]);
      if (!parts.some((p) => p.email === from.email)) parts.push(from);
      const last = i === t.messages.length - 1;
      const to = m.me ? addr(...(m.to ?? other ?? ['Nadia Osei', 'nadia@oseimaps.example.com'])) : me;
      const text = m.text.split('\\n\\n');
      seed.messages.set(id, {
        id, accountId: account, threadId: t.id, messageIdHeader: id + '@example.com', date: iso(m.h), from, to: [to], cc: [], bcc: [], replyTo: [],
        subject: i === 0 ? t.subject : 'Re: ' + t.subject.replace(/^Re: /, ''),
        snippet: (text.find((p) => !/^(Hi|Hello)\\b.{0,20},$/.test(p)) ?? text[0]).replace(/\\n/g, ' ').slice(0, 120),
        flags: { seen: m.me || !t.unread || !last, answered: false, flagged: !!t.starred && last, draft: false, deleted: t.box === 'trash' },
        labels: [], hasAttachments: !!t.attachments && last, size: 5200, category: t.category,
        pack: { account, pack: 'pack-' + account, offset: 0, len: 0 }, invite: null, ...(t.list ? { unsubscribe: t.list } : {}),
      });
      const words = text.map((p) => '<p>' + esc(p).replace(/\\n/g, '<br>') + '</p>').join('');
      seed.bodies.set(id, t.letter ? '<div style="max-width:560px;margin:0 auto"><h1 style="font-size:28px;line-height:1.2;margin:8px 0 14px">' + esc(t.subject) + '</h1>' + words + '</div>' : words);
      if (t.attachments && last) seed.attachments.set(id, t.attachments.map(([filename, mimeType, size, preview], index) => ({ index, filename, mimeType, size, contentId: null, inline: false, available: true, ...(preview ? { preview } : {}) })));
      return id;
    });
    const last = seed.messages.get(ids.at(-1));
    // A conversation only Sam has written in is shown under who it went to.
    if (t.messages.every((m) => m.me) && t.messages[0].to) parts.splice(0, parts.length, addr(...t.messages[0].to));
    seed.threads.push({
      id: t.id, accountId: account, subject: t.subject, participants: parts, lastDate: last.date, messageCount: ids.length, unreadCount: t.unread ? 1 : 0,
      category: t.category, snoozedUntil: t.snoozed ?? null, snippet: last.snippet, starred: !!t.starred, hasAttachments: !!t.attachments, invite: null, sortedAs: null,
      ...(t.follow ? { followUp: { kind: t.follow, message: last.id, since: last.date } } : {}),
    });
    seed.threadMailboxes.set(t.id, [mailboxId(account, t.box ?? 'inbox')]);
  }
  window.__jlUnread = () => seed.threads.filter((t) => (seed.threadMailboxes.get(t.id) ?? []).some((id) => id.endsWith('-inbox'))).reduce((n, t) => n + t.unreadCount, 0);
  // Who Sam has never heard from.
  mockScreenerSeeded = true;
  mockScreenerState.waiting = ${JSON.stringify(screener.map((s) => P[s]))}.map(([name, email], i) => ({ account: GOOGLE, email, name, reason: 'new', since: iso(5 + i * 20), letThrough: false }));
})();
`
}

/** What Jatayu answers in Mail, for the conversations above. */
export const ANSWERS = {
  glance: async (a, was) => {
    const g = await was()
    return 'unreadMail' in g ? { ...g, unreadMail: window.__jlUnread() } : g
  },
  suggest_replies: async (a, was) => {
    const say = {
      'th-cover': [
        ['Yes to both', 'Hi Petra,\n\nWonderful news. You’ll have the finished cover by Thursday at noon, with the title higher and 12 mm for the spine.\n\nWednesday at 3 works for me.\n\nSam'],
        ['Later on Wednesday', 'Hi Petra,\n\nWonderful news. The cover will be with you by Thursday at noon. Could we make the call 4 o’clock on Wednesday?\n\nSam'],
        ['Ask about the title', 'Hi Petra,\n\nWonderful news. Before I finish it: how much higher should the title go?\n\nSam'],
      ],
      'th-stall': [
        ['Yes, I’ll take it', 'Hi Marcus,\n\nYes please, I’ll take stall 14 on the 19th. Thank you for holding it.\n\nSam'],
        ['Not this time', 'Hi Marcus,\n\nNot this time, but thank you for asking. Please think of me for the spring market.\n\nSam'],
        ['Ask about setup', 'Hi Marcus,\n\nI’d like it. What time can I set up, and is there power?\n\nSam'],
      ],
    }[a.id]
    if (!say) return was()
    await new Promise((r) => setTimeout(r, 500))
    return { suggestions: say.map(([label, text]) => ({ label, bodyText: text, bodyHtml: text.split('\n\n').map((p) => `<p>${p}</p>`).join('') })) }
  },
  needs_reply: async (a, was) => (['th-cover', 'th-stall'].includes(a.id) ? { needed: true } : was()),
  summarize_thread: async (a, was) => {
    await new Promise((r) => setTimeout(r, 400))
    if (a.id !== 'th-cover') return was()
    return { summary: 'Petra’s team picked cover B, the girl with the lantern, without gold foil. They need the finished file by Thursday at noon, with the title higher and 12 mm left for the spine. Petra asks for a call on Wednesday at 3.' }
  },
  draft_with_ai: async (a, was) => {
    await new Promise((r) => setTimeout(r, 400))
    if (!/set up|spring/i.test(a.instruction ?? '')) return was()
    const text = 'Hi Marcus,\n\nYes please, I’ll take stall 14 on Saturday the 19th. The corner by the café is a good spot. What time can I set up in the morning, and should I bring my own table?\n\nSam'
    return { bodyText: text, bodyHtml: text.split('\n\n').map((p) => `<p>${p}</p>`).join('') }
  },
  improve_writing: async (a, was) => {
    await new Promise((r) => setTimeout(r, 400))
    if (a.mode !== 'shorter' || !/stall 14/.test(a.text)) return was()
    const text = 'Hi Marcus,\n\nYes please to stall 14 on the 19th. What time can I set up, and do I need a table?\n\nSam'
    return { bodyText: text, bodyHtml: text.split('\n\n').map((p) => `<p>${p}</p>`).join('') }
  },
}

/** This part of Sam's life, as `index.mjs` gathers it. */
export const part = (o) => ({ append: { 'mock-mail.ts': mailbox(o) }, answers: ANSWERS, rewrites: [] })

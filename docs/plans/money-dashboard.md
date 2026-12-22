# Money: a page of cards, charts, subscriptions, stocks, company results

Branch `money-dashboard-stocks`. Asked for on Dec 21 2026:

1. The charts a money app is expected to have, on a page of cards the person
   and the assistant can both arrange, from the one library of cards, so any
   of them can also go on the Overview.
2. Subscriptions found by themselves, easy to see and to deal with.
3. Stocks: follow them, and own some.
4. A followed company's quarterly results in the Feed, to read, listen to, or
   have summarised.

Hari's answers: daily (end-of-day or delayed) prices are fine; holdings are
typed in by hand for now, Plaid's holdings may come later; the order above.

## What is already laid (do not change these shapes; ask)

Everything below compiles with stub bodies. Fill bodies in; the public
signatures are the contract.

- **Records** (`crates/jatayu-core/src/money/stocks.rs`, `subscriptions.rs`):
  read both files whole before starting. Shares are millionths, prices are
  ten-thousandths of the main unit, values and costs are minor units.
- **Storage**: schema step **10** (`stock_book`, `subscription_book`,
  `stock_prices`), the `MoneyStore` methods and their SQL are written.
- **Vault doors**: `vault/stocks.rs`, `vault/subscriptions.rs` (stubs).
- **Commands**: `domains/stocks.rs`, `domains/moneyhome.rs` (written; they
  call the vault and the service modules below).
- **Service modules** (stubs): `money/prices.rs`, `money/stocks.rs`,
  `money/subscriptions.rs`, `news/earnings.rs`.
- **Change kinds**: `Kind::Stock` (`stock`), `Kind::Subscription`
  (`subscription`), scope Money, no `RecordKind`.
- **Feed**: `SourceKind::Earnings`; `news/refresh.rs` calls
  `earnings::fetch` and stores the items it answers with.
- **Boards**: `BoardId::Money`; `moneyBoard` in `board.svelte.ts`; the cards
  `money*` and `stock*` in `WIDGETS`, with the needs `moneyHome` and `stocks`
  (both self-loading); `Subject` gained `'stock'`; `PanelBody` routes to
  `MoneyPanel`, which hands `stock*` cards to `StockPanel`.
- **UI contract**: `types.ts` mirrors, `api.ts` calls, and two store
  skeletons, `lib/moneyhome.svelte.ts` and `lib/stocks.svelte.ts`, whose
  public names are fixed.

## Outside services

**Prices: Twelve Data**, `https://api.twelvedata.com`, the person's own free
key (8 credits a minute, 800 a day; one symbol's daily series is one credit
whatever its length). Checked by hand on Dec 21 2026:

- `GET /time_series?symbol=AAPL&mic_code=XNGS&interval=1day&outputsize=N`,
  header `Authorization: apikey <key>`. Answer:
  `{"meta":{"symbol","interval","currency":"USD","exchange":"NASDAQ","mic_code":"XNGS","type":"Common Stock"},"values":[{"datetime":"2026-12-21","open":"336.20001",...,"close":"342.010010","volume":"38697300"}, ...newest first],"status":"ok"}`.
  Numbers are strings. Closes are split-adjusted by default.
- `GET /symbol_search?symbol=apple&outputsize=10`, no key needed. Answer:
  `{"data":[{"symbol":"AAPL","instrument_name":"Apple Inc.","exchange":"NASDAQ","mic_code":"XNGS","instrument_type":"Common Stock","country":"United States","currency":"USD"}, ...],"status":"ok"}`.
- Errors come as `{"code":401,"message":"...","status":"error"}`, sometimes
  with HTTP 200, so read the body's `status` and `code` as well as the HTTP
  status. 401 bad key, 404 unknown symbol, 403 not on this plan, 429 too many.
  Never show the provider's own message: it may quote the key.
- Some exchanges price in hundredths: currency `GBp`/`GBX`, `ZAc`, `ILA` are
  pence, cents, agorot: divide by 100 and call it `GBP`, `ZAR`, `ILS`.

**Company results: the SEC**, free, no key. It answers 403 ("Undeclared
Automated Tool") to a client that does not say who it is, and its policy asks
for a contact in the `User-Agent`. A bare product name is refused; whether
`http::USER_AGENT` (a product and a `+https://` address) is always enough is
not certain. So the person may give an email address, which follows it after a
space. At most 10 requests a second; ask one at a time, 200 ms apart.

- `https://www.sec.gov/files/company_tickers.json`:
  `{"0":{"cik_str":320193,"ticker":"AAPL","title":"Apple Inc."}, ...}` (~790 KB;
  tickers write `BRK-B` where a broker writes `BRK.B`).
- `https://data.sec.gov/submissions/CIK0000320193.json` (ten digits, ~160 KB):
  `filings.recent` is parallel arrays: `form`, `items`, `accessionNumber`,
  `primaryDocument`, `filingDate`, `reportDate`, `acceptanceDateTime`
  (`2026-11-02T21:30:23.000Z`), newest first.
- An **earnings release** is form `8-K` whose `items` include `2.02`. The text
  is its press release, exhibit 99.1:
  `https://www.sec.gov/Archives/edgar/data/320193/000032019326000024/0000320193-26-000024-index.html`
  has a table (`class="tableFile"`) with columns Seq, Description, Document
  (a link), Type; take the first row whose Type starts `EX-99`.
- A **report** is `10-Q` or `10-K` (a foreign company: `20-F`, `40-F`, and `6-K`
  is left out); its document is
  `https://www.sec.gov/Archives/edgar/data/<cik>/<accession without dashes>/<primaryDocument>`,
  up to ~10 MB of iXBRL.

## Rules

- **Privacy.** A symbol goes to the price provider and a company number to the
  SEC. Share counts, costs, alerts and which are owned never leave the vault,
  never reach a log or an error. The key: one sealed secret
  (`PRICES_KEY_OWNER_KIND`), read only through `Vault::prices_access`, sent in
  a header only, never in a URL, a log or a message. The SEC contact: an
  email address the person may give (`StockBook::results_contact`), sent to
  the SEC in the `User-Agent` and nowhere else; never logged, never in an
  error, never exported.
- **Bank text is a stranger's words** wherever a model reads it, as today.
- **Totals never mix currencies.** Count the main currency; name the others.
- **Integers for money**, `i128` for the multiplication in between.
- Everything is quiet when offline: the last prices stay, with their day.

## Rules for every agent

- Work only in `~/.cache/ky-worktrees/money`. Edit **only** the files in your
  row. Anything needed elsewhere goes under "Cross-asks" in your report.
- **No builds, tests, type checks, linters or formatters**: no `cargo`, `npm`,
  `npx`, `node` (not even `node --check`), `svelte-check`, `eslint`,
  `prettier`. The supervisor runs them once everyone is done. Write tests
  where your row says so.
- No git command that changes anything. Reading `git diff`/`git log` is fine.
- No network requests: what the services answer is written above.
- Read the signatures you code against before using them. Match the code
  around you, its comments included: plain sentences on *why*.
- Words people see: plain, short, sentence case, no jargon.
- Final report: files changed, what each does, anything unfinished,
  cross-asks, what to check in a browser or against a real service.

## Ownership

| Agent | Owns |
|---|---|
| A subscriptions and reports | `jatayu-core`: `money/subscriptions.rs`, `money/recurring.rs`, `money/report.rs`, `vault/subscriptions.rs`; `jatayu-vault/tests/money_subscriptions.rs` (new) |
| B stocks core | `jatayu-core`: `money/stocks.rs`, `vault/stocks.rs`, `vault/money.rs` (net worth only), `store/conformance/money.rs`; `tests/pinned_strings.rs` (three new aad labels, the key's owner strings); `jatayu-vault/tests/stocks.rs` (new); `jatayu-transfer/src/parts/money.rs` + `tests/money.rs` |
| C prices and notices | `jatayu-service`: `money/prices.rs`, `money/stocks.rs`, `money/subscriptions.rs`, `money/mod.rs`, `money/refresh.rs` (one call), `domains/money.rs` (one call after an import), `domains/stocks.rs`, `domains/moneyhome.rs`, `tests/stocks.rs` (new) |
| D company results | `jatayu-service`: `news/earnings.rs`, `news/refresh.rs`, `domains/news.rs`, `tests/news_earnings.rs` (new); `ui/src/lib/feed.ts`, `ui/src/components/AddSource.svelte`, `SourceSettings.svelte`, `ui/scripts/feed.test.mjs` |
| E assistant | `jatayu-core/src/agent/tools/stocks.rs` (new), `tools/money.rs`, `tools/mod.rs`, `tools/kits.rs`, `tools/boards.rs`; `jatayu-service/src/agent/{turn,gate,confirm,summary}.rs`; `jatayu-vault/tests/tools/money.rs`, `jatayu-vault/tests/drafting.rs` |
| F chart components and Money cards | `ui/src/components/`: `MoneyPanel.svelte`, new `charts/*.svelte`; new `ui/src/lib/moneyhome.ts`, `ui/scripts/moneyhome.test.mjs` |
| G stores, mock, Money page | `ui/src/lib/`: `moneyhome.svelte.ts`, `stocks.svelte.ts`, `live.svelte.ts`, `money.svelte.ts`, `money.ts`, `mock-money.ts`, `mock-stocks.ts` (new), `mock-feed.ts` (an Earnings source); `components/MoneyView.svelte`, `MoneyNav.svelte`, `MoneyOverview.svelte`; new `ui/scripts/stocks-store.test.mjs`, existing money/live tests |
| H stocks and subscriptions screens | `ui/src/components/`: `StockPanel.svelte`, new `MoneyStocks.svelte`, `StockSheet.svelte`, `MoneySubscriptions.svelte`, `MoneySettingsPanel.svelte`, `WidgetCard.svelte`, `AddWidgetDialog.svelte`; new `ui/src/lib/stocks.ts`, `ui/src/lib/subscriptions.ts`, `ui/scripts/stocks.test.mjs`, `ui/scripts/subscriptions.test.mjs` |

## A -- subscriptions and reports

- `recurring.rs`: split `detect` so the series themselves can be had, stopped
  ones included (`pub(crate) fn series_of(txns, today) -> Vec<Series>` with the
  member transactions, cadence, whether it is still going); `detect` keeps its
  exact behaviour and tests. Judge a price change properly: a steady run at one
  amount followed by a steady run at another (up or down by any amount, at the
  same cadence) is one series that changed price, not two and not none.
- `subscriptions::report`: money out only; not excluded; not in a transfer
  category. It is a subscription when the person confirmed it, or its category
  is named Subscriptions, or the payee is one of a built-in list of well-known
  ones (streaming, music, software, cloud storage, news, gyms, AI tools: about
  eighty lower-case fragments matched on whole words), or its charges are the
  same amount to the cent at a monthly, quarterly or yearly cadence and its
  category is not one a person cannot simply cancel (rent, mortgage, loans,
  insurance, utilities, taxes, childcare, tuition: match the starter category
  names in `money::defaults`). A well-known payee needs only two charges.
  Marks win over all of it: dismissed stays listed as dismissed.
- `amount` is the newest charge; `previous_amount`/`changed_on` the last change
  of price; `monthly`/`yearly` normalise by cadence with integer rounding
  (weekly x 52 / 12, biweekly x 26 / 12). `next` is `None` when stopped.
- Totals: found or confirmed, still going, main currency.
- `news`: `new` (is_new, state Found; id `new:<key>`), `price up` (only up; the
  change within 45 days; not dismissed or cancelled; id
  `up:<key>:<changed_on>`), `charged after cancel` (id
  `after:<key>:<that day>`). A change of price downwards is not news.
- Vault: marks under `edit_locks.subscriptions`; `take_subscription_news`
  notes as told in the same step, primes silently, caps both lists.
- Reports: `daily`, `merchants`, `category_months` as pure functions beside the
  existing ones, counted by the same `Counter`, so every chart agrees with the
  month's own figures; refunds come off; transfers never count.
- Tests beside the code for every rule above, and vault tests with a real
  store for marks, telling once and hidden accounts.

## B -- stocks core

- Every body in `money/stocks.rs` and `vault/stocks.rs`. `value_of` in `i128`.
  `validate`: symbol 1 to 20 of `A-Z 0-9 . - : /`; exchange at most 10
  alphanumerics; shares 0 to 10^15; cost and alerts positive and at most
  10^15; `alert_above` over `alert_below` when both; `MAX_STOCKS`.
- `row`: change against the close before the last. `portfolio`: holdings in
  the main currency; `cost`/`gain` over holdings whose cost is known.
  `history`: carry the last close over days with none; nothing before the
  first close; at most one point a day.
- `put_stock` per its doc; it also refuses a `held_in` that names no account.
  Changing an alert clears that side's `told_*`.
- **Net worth**: `Vault::money_net_worth` adds `stocks::history` (main
  currency, `held_in` is `None`) to `assets`. No new field. Whatever else
  states net worth in Rust (grep `net_worth(`) must agree.
- Conformance: round trips of the three records, replace, delete, absent.
- The key's door: as `plaid_access`, trimmed, 8 to 200 characters.
- Export (`jatayu-transfer`): `money/stocks.csv` (symbol, exchange, name,
  currency, shares, cost, held since, follows results) and
  `money/subscriptions.csv` (payee, currency, verdict, day). Never the key.

## C -- prices and notices

- `prices.rs`: the shared-client rules of `money/plaid.rs` (no redirects,
  timeouts, size cap, no body in a log). Parse decimals exactly, without
  floats, to ten-thousandths. `with_base` only under `#[cfg(test)]`.
- `money/stocks.rs`: a supervised loop like `money::refresh`. It does nothing
  without a key, or when this process may not write. First fetch 1300 days;
  after that 30, merged by day; when an overlapping close differs by more than
  1% (a split) fetch the whole history again. One request at a time, at most
  seven a minute, at most 700 a day counted in memory. Due again 6 hours after
  a success (so about four times a day), backoff 15 minutes doubling to a day,
  a day for an unknown symbol, and everything waits a minute on
  `TooMany { today: false }` and until the next UTC midnight on `today: true`.
  A bad key stops the pass and is said once per unlock. The first answer fills
  an empty `currency` (and `exchange`); an empty `name` from `search` on the
  same symbol and exchange.
- Alerts after each new price: at or past the alert and not told: a notice
  ("Apple reached $350", body with the price and the alert), `Scope::Money`,
  key `money:stock:<id>:above`, `for_user()`; note it in `told_above`. Clear it
  when the price is back across.
- One `Kind::Stock` change with no id after a pass that stored anything.
- `wake`, `refresh_now` (respects the minute's limit by waiting; answers an
  error a person can act on when there is no key).
- `subscriptions::check`: `take_subscription_news`, one notice each (at most
  three, then one that counts the rest), key `money:subscription:<id>`. Call
  it after a background or pressed sync that added anything, and after an
  import.
- `delete_stock` must also call `earnings::sync_source`.
- Tests with a local listener, as `plaid.rs`'s own tests do.

## D -- company results

- `earnings::fetch`: for each followed stock with no `cik`, look it up once a
  turn from `company_tickers.json` (never when all have one) and store it
  through `update_stock_book`; one that is not there is skipped quietly. Then
  each company's submissions; the newest **three** earnings releases and the
  newest **two** reports; fetch documents only for filings not stored
  (`vault.news_key` on the identity against `vault.story_keys`), at most
  twenty documents a turn. A company that fails does not cost the others;
  answer an error only when every one failed. Raise `Kind::Stock` if a `cik`
  was learned.
- Titles: "Apple (AAPL): results for the quarter to 26 September 2026" from
  the report nearest the release when known, else "Apple (AAPL): results, 2
  November 2026"; "Apple (AAPL): quarterly report to 27 June 2026"; "annual
  report". `published` is `acceptanceDateTime`; `url` and `identity` the
  document's address; `author` the company.
- Content: the release's HTML, through the Feed's own sanitiser (it already
  runs on `Incoming.content`; keep tables). A 10-Q or 10-K is far too long:
  keep only Management's Discussion and Analysis (from the heading of that
  item to the next item's heading, skipping the table of contents' mention),
  drop `ix:header` and hidden elements, cap at 200 KB of HTML; when it cannot
  be found, content is a sentence and the link.
- The extra fetches go through a client held to `sec.gov` hosts, https, size
  capped (15 MB for a report), no redirects off `sec.gov`.
- `sync_source`: when any stock is followed and there is no Earnings source,
  make it: title "Company results", `images: false`, retention 400 days read
  and unread, `automation.summarize: Some(true)`; then refresh it when a
  followed stock has nothing stored yet. When none is followed any more, leave
  the source and its stories; it simply finds nothing new.
- Unfollowing the source in the Feed (`delete_news_source` in
  `domains/news.rs`) turns "follow results" off on every stock.
  `add_news_source` cannot make one: it is made from Money.
- The schedule: an Earnings source is asked at most every six hours.
- UI: the source's label, icon and kind word ("Company results"), listed with
  feeds; its settings say the companies are chosen in Money.
- Tests: the filing lists, the exhibit table, the MD&A cut, against small
  fixtures you write by hand in `tests/fixtures/news/`.

## E -- assistant

- New `tools/stocks.rs` (`Domain::Money`): `list_stocks` (read: prices, day's
  change, holdings, totals), `stock_history` (read: closes, thinned to at most
  60 points, with high, low and change), `save_stock` (write: add or change by
  symbol or id: shares, total cost or average price, held since, alerts,
  follow results; absent fields and `null` keep what is stored, only the
  word `none` clears),
  `remove_stock` (destructive). A new one is priced within minutes: say so in
  the answer, and never invent a price.
- `tools/money.rs`: `list_subscriptions` (read), `mark_subscription` (write;
  the verdict words, plus `clear`), `spending_by_payee` (read: a range).
  Payees stay untrusted text, as in the neighbours.
- `tools/boards.rs`: a card that asks for a `stock` takes a stock's id or its
  symbol. Money's page in the descriptions and aliases.
- Kits: words that point at Money now include stock, stocks, shares,
  portfolio, ticker, investments, subscription(s), net worth, earnings.
- `turn.rs`: the new writes raise `Kind::Stock`/`Kind::Subscription`; stock
  writes from a turn must also wake prices and `earnings::sync_source` (find
  where a turn's writes are announced and call it there).
- The gate: money reads taint the turn as today; the destructive list, the
  tool summaries, the MCP rule (`money` by name) all cover the new tools.
- Results: point the assistant at the Feed for them in `list_stocks`'
  description ("their results arrive in the Feed's Company results source").

## F -- charts and Money's cards

Read `ui/src/components/{ColumnChart,ShareBar,Meter,StatTile,HealthLine,KarmaHeatmap}.svelte`
and `FeedPanel.svelte` first; the house style is theirs: no pie and no donut;
a stacked bar with a keyed list for parts of a whole, at most six segments and
"N others"; an entity's own colour; words in text colours; thin marks, 4px
rounded data ends, hairline axes; label only the peak and the last point; real
SVG or CSS, no chart library. They should be handsome: soft gradient under a
line, a crosshair with a reading on hover, focus and touch, a gentle draw-in
that `prefers-reduced-motion` turns off, right in light and dark and at 320px.

Shared components, props fixed (H uses the first two):

- `charts/LineChart.svelte`: `{ points: { day: string; value: number }[]; color?: string; height?: number; format: (v: number) => string; compare?: { day: string; value: number }[]; compareLabel?: string; baseline?: 'zero' | 'fit'; label: string }`
- `charts/Sparkline.svelte`: `{ values: number[]; color?: string; width?: number; height?: number; label?: string }`
- `charts/StackedColumns.svelte`, `charts/FlowDiagram.svelte` (income left,
  categories and "Saved" right, curved bands; when more went out than came in,
  a "From savings" source), `charts/DayHeatmap.svelte`, `charts/PairedColumns.svelte`.

`MoneyPanel`: one branch per `money*` card, each asking `moneyHome` for the
parts it draws on mount, with a loading, an empty and an error state in words;
no title of its own (`WidgetCard` draws it). Clicks open the thing: a category
or a payee its transactions, an account its page, a subscription the
Subscriptions pane. Compose `money`'s public methods for that after
`app.goTo('money')`; report what is missing. The pure rules (pace, savings
rate, flow, heat levels, top six and others) go in `lib/moneyhome.ts`, tested.

## G -- stores, mock, Money's page

- Both skeleton stores, on `feedhome.svelte.ts`'s pattern: shared reads,
  generations, nothing after a lock, cleared by `app.onLock`, quiet refresh.
- `live`: `stock` refreshes `stocks` and the net-worth parts of `moneyHome`;
  `subscription` and every bank kind refresh `moneyHome`; when a store has read
  nothing, do nothing.
- `MONEY_VIEWS` gains `subscriptions` and `stocks` after `budget`, with labels
  and icons. `MoneyView` draws `MoneySubscriptions` and `MoneyStocks` (agent H
  writes them, no props) and gives Stocks an "Add a stock" and an "Update
  prices" action, Overview an "Add a card" and an "Arrange this page" action
  (copy `HealthView`). Add `stocks` open/adding state H needs to `money`:
  `money.stockOpen: StockId | null`, `money.stockAdding: boolean`,
  `openStock(id | null)`, `addStock()`; and `money.showTransactions({ category?, account?, query?, month? })`,
  which goes to the pane with those filters and nothing else set.
- `MoneyOverview`: what needs you (as today, only when something does), then
  `<BoardGrid board={moneyBoard} bind:adding visible={...} />`. Hide stock cards
  while no stock is followed, and cards with nothing to draw, unless
  arranging. A vault with no account keeps today's welcome.
- Mock: rich data for every new command: two years of seeded transactions with
  real-looking subscriptions (one new, one gone up, one cancelled and charged
  since), eight stocks (five owned) with a year of plausible closes from a
  seeded generator, a key that is set, search over thirty companies.

## H -- stocks and subscriptions screens

- `MoneyStocks`: the portfolio's value, gain and line at the top when any is
  owned; the list (name, symbol, price, day's change, sparkline, value), sorted
  by value, change or name; an open stock beside it with its line (1M, 3M, 1Y,
  5Y), year high and low, holding, alerts, "Follow results", edit and remove. No
  key: say what it is for, where to get a free one
  (`https://twelvedata.com/pricing`) and a field to paste it into. Say how old
  a price is when it is not today's.
- `StockSheet`: search as you type (debounced, stale answers dropped), or type
  a symbol; shares and what was paid (total, or a price each); held since;
  "already counted in" an account; alerts; follow results.
- `MoneySubscriptions`: monthly and yearly totals; what is worth a look (new,
  gone up with old and new price, charged after cancelling); the list with next
  date, yearly cost and Keep, Not a subscription, I cancelled it (undoable from
  the same row); stopped, cancelled and dismissed ones folded below.
- `StockPanel`: the five `stock*` cards, using F's `LineChart` and `Sparkline`.
  Up and down are shown by a sign and an arrow as well as a colour.
- `WidgetCard`/`AddWidgetDialog`: the `stock` subject picker, as the tracker's.
- Settings: the prices key beside the Plaid keys, with remove; what is sent to
  whom, in one sentence.
- `lib/stocks.ts`: format and parse shares and prices (no float drift), change
  words, sorting. Tested. `lib/subscriptions.ts`: sections, sentences. Tested.

---
title: Money
about: Your accounts, spending, budgets and subscriptions in one place.
group: Apps
app: money
settings: money
order: 13
related: privacy, assistant, feed, goals
words: bank, banking, finance, budget, plaid, net worth, expenses, transactions, stocks, shares, subscriptions, mint, ynab, csv, ofx, quickbooks
---

Money shows what is in your accounts, what went through them and what you meant to spend. Accounts come from a bank you connect, or you keep them by hand. It can only read: nothing here can move money. If it isn’t in the app bar, turn it on in [Settings → General](settings:general).

## What Plaid is and what it costs

**Plaid** is a company that connects apps to banks. Jatayu uses your own Plaid account, so your bank data goes from Plaid to you. Plaid is free for ten bank sign-ins. You don’t need it if you import statements instead.

## Connecting a bank

Connected banks must be in the US or Canada.

1. Create a Plaid account, and copy the client ID and secret from **Developers → Keys** on Plaid’s site.
2. In [Settings → Money](settings:money), paste them, choose **Production** for real banks, and press **Save keys**.
3. In Money, press **Connect a bank**.
4. Sign in on the Plaid page that opens in your browser. Your bank password never reaches Jatayu, and the window closes when you’re done.

Jatayu asks for up to two years of history, which can take a while to arrive. After that, banks sync every six hours while your vault is unlocked. **Sync now** fetches sooner.

## When a bank stops updating

A bank shows **Sign in** in the sidebar when it wants you to sign in again. Nothing syncs from it until you choose **Sign in again**. Also check that syncing isn’t paused, your Plaid keys are still saved, and your vault is unlocked.

## Keeping an account by hand

Under **Accounts**, choose **New account**. Then **Import a statement…** reads an OFX, QFX or CSV file from your bank, up to 5 MB. For a CSV, check the columns in the preview before you import. Importing the same or an overlapping statement adds nothing twice.

## Categories and rules

Jatayu files each transaction by your choice first, then your rules, then the bank’s own label. No AI is used for this.

- Choose a category on a transaction. **Always put … in …** makes a rule from it.
- **Leave out of reports and budgets** is for transfers between your own accounts.
- On a phone, swipe a transaction right to select it, and left to leave it out of reports. Swipe **Budget** or **Reports** to change the month.
- A transaction from a bank can’t be deleted, because the next sync would bring it back. Leave it out instead.

A sync can change the bank’s date, amount or description. It never changes your category, note or name for the payee.

## Budgets

Under **Budget**, press **Set budget** beside a spending category and type a monthly amount. Transfers and income aren’t counted.

Budgets and totals are in your main currency only. It starts as the one most of your accounts use, and stays that once you set a budget. Change it in [Settings → Money](settings:money); budgets you have set are not converted.

Money keeps ordinary currencies, not crypto. You can’t add or import a crypto account, and one your bank reports is left out.

## Subscriptions

Jatayu finds charges that repeat at a steady interval and amount. It usually takes three, or two for a yearly one. A weekly or two-weekly charge is listed only for a well-known service or one in the Subscriptions category. **Worth a look** shows new charges, price rises and charges after you canceled.

**I canceled it** only tells Jatayu. It does not cancel anything with the company.

## Stocks

Stock prices need a free **Twelve Data** key, added on the **Stocks** page or in [Settings → Money](settings:money). Prices are daily closes, not live. Add your shares to see what they’re worth, or leave them out to follow the price. Twelve Data gets the tickers and your searches, never what you own.

**Follow results** puts a US company’s results in the [Feed](help:feed).

## What Jatayu does here

It finds new subscriptions and price rises by itself and notifies you. When you ask, it can find transactions, sum up spending, file them, set budgets, make rules and manage your stock list. It can’t move money, disconnect a bank, delete what a bank sent or see your keys and full account numbers. What it reads to answer you goes to your AI provider. See [What leaves your computer](help:privacy).

## Questions

**Can Jatayu move my money?**
No. The connection is read-only.

**Why is an account in another currency missing from the totals?**
Only your main currency is added up. The others are named beside it.

**Why isn’t a subscription listed?**
It needs enough charges at a steady amount. Rent, loans, insurance, utilities, taxes, childcare and education usually aren’t counted.

**What happens if I disconnect a bank?**
You choose: **Disconnect, keep history…** turns its accounts into ones you keep by hand, or **Disconnect, delete history…** deletes them and their transactions forever.

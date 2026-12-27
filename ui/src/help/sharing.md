---
title: Sharing a server with your household
about: One computer that stays on, with a private Jatayu for each person.
group: Your data and devices
settings: server
order: 4
related: devices, privacy, ai-models, backup
words: family, partner, household, multiple users, accounts, invite, self-host, docker, admin, administrator, share with my family
---

A household server gives each person their own Jatayu on one computer that stays on. Everyone has their own password, mail, notes and assistant. To use your own vault on your own phone, you don’t need this: see [Your phone and other computers](help:devices).

## What you need first

Setting up a server takes a terminal. The server is the `jatayu` program, which the desktop installers don’t include. You build it from Jatayu’s source code, or run it with Docker on a 64-bit Intel or AMD Linux computer, following the project’s instructions. The server doesn’t run on Windows itself.

## Setting it up from your vault

1. Open [Settings → Devices](settings:devices) and find **Share with your household**.
2. Open **Set up a server**, and type your sign-in name and a folder for the server.
3. Run the three commands it shows, in order, on the computer that will be the server. The first makes your vault the first one on the server, the second starts it, and the third adds a person. The second keeps running, so type the third in another terminal.

A server you start with Docker is set up from a web page instead. Its first screen asks for a setup code and a passphrase of at least 12 characters. Keep that passphrase: it can’t be recovered.

Before backups can run, the administrator makes a backup key, on the web page or with `jatayu admin backup-key init` (with the same `--root`). It is shown once, and nothing can be restored without it. Then choose where they go, on the same page or with `jatayu admin backup set --to …`: a folder outside the server’s own, best on another disk, or a bucket.

## Managing it

The administrator opens [Settings → Server](settings:server) in the desktop app, or the web page of a Docker server. In the app, the page appears after you connect to the server and paste an administrator token under **Administer this server** in Devices. Make the token on the server with `jatayu admin token`.

- **People**: invite, turn a person off or on, or remove them.
- **Shared models**: AI models everyone uses unless they choose their own.
- **Backups**: choose where they go, run one now and see each person’s last copy.
- **Server** and **Sign-in**: the address people reach it at, and one Google or Microsoft registration for everyone.
- **Usage**: this month’s counts of requests and tokens, never what was asked.

## Inviting someone

1. In **People**, press **Invite someone**.
2. Give a sign-in name, a name to show, how many days the code works and the server’s address.
3. Press **Create invitation** and send them the code, link or QR code. It is shown once.

They install Jatayu, choose **I already use Jatayu**, then **On another computer** (on a phone, **Connect to my computer**), and paste the link, or pick **join with an invitation** and type the code. They choose a password and get a recovery code. Jatayu on the server can use their computer only if they check the box that says so as they connect.

**Remove…** signs a person out and removes them from the server. Their files stay on disk until somebody deletes the folder.

## What the administrator can see

The Server page shows names, sizes, dates and devices, not anyone’s mail, notes, files or questions. Each vault is encrypted with its owner’s password, and backups are too.

That is the limit of the promise: whoever controls the server computer could read a person’s data while their vault is unlocked. Only join a server run by somebody you trust.

## After the server restarts

Every vault is locked until its owner signs in again. While it is locked, mail, briefs and routines wait. In [Settings → Security](settings:vault) you can turn on **Open this vault when this device connects**, so your own device opens it. If your administrator set it up, the same page can send you a message by ntfy or email when the server restarts. Set that up in the Jatayu app, not a browser.

## Questions

**Can the administrator reset my password?** No. Your recovery code is the only other way in.

**Who pays for the AI?** Whoever owns the API key: the administrator for shared models, you for a model you add yourself. Add yours from a computer signed in with **Let Jatayu on that computer use this one** checked, or from a phone or browser after typing your password again. Your other devices are told.

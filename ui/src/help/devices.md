---
title: Your phone and other computers
about: Use the same Jatayu on a phone, in a browser or on a second computer.
group: Your data and devices
settings: devices
order: 3
related: sharing, backup, notifications, troubleshooting
words: iphone, android, ipad, mobile, pair, pairing, sync, qr code, remote, tailscale, web access, laptop, second computer
---

Your vault stays on one computer. A phone, a browser or a second computer can open it from there, with the same mail, notes and assistant. They don’t keep a copy of the vault, so that computer has to be on, running Jatayu and reachable.

## Connecting a phone

On your computer:

1. Open [Settings → Devices](settings:devices).
2. Turn on **Let other computers use this vault**.
3. Press **Add a phone or computer…**. A QR code and a link appear. They work once, for five minutes.

On your phone, open the Jatayu app, choose **Connect to my computer**, and scan the code or paste the link. Then type the vault’s password. The first time, **On this phone** offers to bring in your contacts, calendars and health data. You can do it later: contacts and calendars are in [Settings → Accounts](settings:accounts) on the phone, and health data in [Settings → Health](settings:health).

At home the phone needs to be on the same network as the computer. On Windows, Jatayu finds computers on your local network only; over Tailscale, paste the link.

Jatayu doesn’t keep the computer awake. While it sleeps, your phone and browser can’t reach it, and routines and briefs wait. To use them any time, turn off sleep in the computer’s power settings. To have Jatayu running after a restart, turn on **Start Jatayu when you sign in** in [Settings → General](settings:general).

To dictate, rewrite and ask Jatayu while you type in any app on the phone, set up the [Jatayu keyboard](help:voice#the-jatayu-keyboard-on-a-phone).

## Away from home

This takes [Tailscale](https://tailscale.com), a private network between your own devices.

1. Install Tailscale on the computer and the phone, and sign in to the same account on both.
2. With Tailscale on, press **Add a phone or computer…** and connect the phone with the new code. That connection works at home and away.

The phone keeps the address it was connected with. If you connected it before turning Tailscale on, connect it again with a new code.

## Starting on a phone alone

**Start on this phone** keeps the vault on the phone. It is then the only copy, and other devices can’t reach it. To move it to a computer later, make a backup and [restore it there](help:backup). Nothing syncs between two vaults. If you use a computer, set up there first and connect the phone to it.

A phone with its own vault does less than a computer: no meeting notes, no downloaded models and no browser control. Background work happens when the phone allows it, so it can be hours late. Set up [Backup](help:backup) early.

Such a phone can still use Jatayu from a computer: press **Connect…** under **Use Jatayu from another computer** in [Settings → Devices](settings:devices). Nothing is merged. Meanwhile its own vault is closed: it sends no scheduled mail, makes no backups and gives no reminders. To come back, choose **Go back to this phone’s own vault** in Devices, on the lock screen or where Jatayu says it can’t reach the computer.

## Connecting a second computer

On the computer that has the vault, make a link as above. On the second computer:

- On a new install, choose **I already use Jatayu**, then **On another computer**, and paste the link.
- On one that has its own vault, open [Settings → Devices](settings:devices) and use **Use Jatayu from another computer**.

That window then shows the other computer’s Jatayu. Its own vault is kept, but closed to other devices meanwhile. To come back, press **Ctrl+K** (**⌘K** on a Mac) and choose **Stop using the other computer**, or press it under the password box on the lock screen.

Jatayu on the other computer can’t open apps here, see this screen or use the mouse and keyboard unless you check **Let Jatayu on that computer use this one** as you connect. You can change it later in [Settings → Devices](settings:devices). Each time it looks at your screen, the picture goes to that computer and its AI provider.

To also keep your files on the second computer, turn on **Keep a copy of my files on this computer** in [Settings → Files](settings:files) there. Those copies aren’t encrypted.

A server with no screen makes a link for a computer with `jatayu pair --desktop`.

**Connect a computer Jatayu can use…** makes the link for a computer you want Jatayu to work: its questions appear on that screen, and you allow the rest there. A link from **Add a phone or computer…** never lets it be used.

## Opening it in a browser

This works through Tailscale only, and your vault needs a password.

1. Install Tailscale on the computer and turn on MagicDNS and HTTPS certificates for your Tailscale network.
2. On Linux, run `sudo tailscale set --operator=$USER` once.
3. In [Settings → Devices](settings:devices), turn on **Open in a browser through Tailscale**.
4. Scan the code shown there, or open the address, and sign in with your password.

Locking the vault signs every browser out. Windows and the Mac App Store version of Tailscale aren’t supported for this. When you sign in to Google or Microsoft from a browser and it ends on a page that can’t load, copy that page’s address and paste it into Jatayu.

## Removing a device

Under **Connected devices** in [Settings → Devices](settings:devices), press **Remove**. It can no longer open your vault until you give it a new link. A device that hasn’t been used for a month has to be connected again.

You can do this from any of your devices: the computer with the vault, another computer, a phone or a browser. On the device you’re using, the button says **Sign out**. A phone’s Jatayu keyboard is removed along with the phone. In a terminal on the computer serving the vault, `jatayu devices list` shows them and `jatayu devices remove` followed by a name removes one; on a household server, add `--user` and the person’s sign-in name.

Lost a device? Remove it, then change your password in [Settings → Security](settings:vault). If you change it from a connected device or a browser, check **Sign out other devices** to remove everything else at the same time.

## If you forget your password

The lock screen’s **Forgot your password?** takes your recovery code and a new password, in the app or in a browser. On a shared server a browser also asks for your name. A reset from a browser is told to your devices. If no connected device is at hand, connect a new one: paste the link, press **Forgot your password?** under the password box, and enter the recovery code. On your own computer the link has to be a new one, from **Add a phone or computer…**. Without the password or the recovery code, the vault can’t be opened.

## Unlocking from a phone

If your vault is locked, a connected device can unlock it with your password. To allow that only at the computer itself, turn off **Let a connected computer unlock this vault**.

On a phone you can also ask for your face or fingerprint before Jatayu opens, in [Settings → Security](settings:vault). That guards the phone’s screen only. A computer asks for your password; Jatayu doesn’t use Touch ID or Windows Hello.

## Questions

**Why does my phone show nothing when the computer is off?** The phone holds no copy. Turn the computer on, or check that Jatayu is still running in the tray. What you type while the computer can’t be reached is kept only while Jatayu stays open.

**Do both need updating together?** No. Devices on different versions work with each other unless one is much older than the other, and Jatayu then says which to update. Something new in the app may need the computer with your vault updated too. An Android app you installed yourself doesn’t say when a new version is out.

**Can my family use this?** Connected devices open your vault. To give each person their own, see [Sharing a server with your household](help:sharing).

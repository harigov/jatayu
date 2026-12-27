---
title: When something doesn’t work
about: Symptom by symptom, what to check, in order.
group: Reference
order: 1
related: privacy, ai-models, notifications, devices
words: not working, broken, error, problem, help, stuck, failed, not syncing, offline, bug, locked out, read only
---

Find the line that sounds like your problem and go down its list. Many problems have the same cause: the vault is locked, or the computer that holds it is asleep or off. While locked, mail, briefs and routines wait.

## Mail stopped arriving

1. Unlock Jatayu, and check that the computer holding your vault is on.
2. Open Mail and press **Sync now**.
3. Open [Settings → Accounts](settings:accounts). If the account says **Needs sign-in** or **Error**, open it and follow what it says, or press **Sign in again**.
4. For mail you sent, look in the **Outbox**. **Try now** or **Send again** sends it, and **Edit** lets you fix it.

## A sign-in was refused

1. For Gmail, iCloud, Yahoo or Fastmail, use an app password, not your usual password. Copy all of it. See [Getting started](help:getting-started).
2. If you changed your account password, make a new app password.
3. For a work or school account, ask whoever manages it whether apps like this are allowed.
4. If you set up Google sign-in yourself and it asks again every week, publish your Google app “In production”.

## Jatayu doesn’t answer

1. Unlock the vault.
2. In [Settings → Assistant](settings:assistant), check that **Use Assistant** is on.
3. In [Settings → Models](settings:models), check that a provider, a model and a key are set for **Everyday**.
4. If the model runs on your computer, check that Ollama or LM Studio is running.
5. Read the message in the chat. It usually names what the provider refused.

## No credit left

A chat says “Your OpenRouter account has no credit”. Open [Settings → Models](settings:models) and press **Add credit**. With another provider, add credit on its website. See [When credit runs out](help:ai-models#when-credit-runs-out).

## No brief this morning

1. In [Settings → Briefs](settings:briefs), check that the brief is on, and its time and days.
2. A morning brief is skipped if it can’t start within four hours of its time, for example because the computer slept.
3. Look in [Settings → Activity](settings:activity) under **What Jatayu did**. A skipped or failed run says why.
4. Press **Make one now** in [Settings → Briefs](settings:briefs). If that fails too, see the steps for Jatayu not answering.

## No sound or microphone

1. Let Jatayu use the microphone in your system’s or phone’s privacy settings, then check that no other app holds it.
2. In [Settings → Models](settings:models), set up **Speech** for listening and **Voice** for speaking.
3. In a voice chat, press **Turn the microphone on** if it is off.
4. If it ignores you, open [Settings → Keyboard & voice](settings:keys), under **Microphone**, and turn off **Only listen to my voice** or make it less strict.

## Notifications don’t arrive

1. Allow them for Jatayu in your system or phone settings.
2. In [Settings → Notifications](settings:notices), check **Mute** for that source on the **Sources** tab, then **Quiet hours**, **I’m away** and **Interruptions an hour** on **Quiet times**.
3. For a phone, open the **Devices** tab and press **Send a test**.
4. [Settings → Activity](settings:activity) lists **Recent notifications** and where each went.

## The phone can’t reach the computer

1. The computer is on and awake, and Jatayu is running.
2. **Let other computers use this vault** is on in [Settings → Devices](settings:devices).
3. Both are on the same network, or both on Tailscale.
4. Update whichever Jatayu says is older.
5. After a month unused, or after **Remove**, connect the phone again.

## A bank stopped updating

Open Money and look at the account. If the bank wants you to sign in, press **Sign in again**. If syncing is paused, choose **Resume syncing**. Otherwise press **Sync now** and read the reason it gives.

## You forgot your password

On the lock screen, in the app or a browser, press **Forgot your password?** (on a shared server a browser asks your name too), type your recovery code and set a new password. Save the new recovery code you’re shown. The link shows only where a code was made. Without the password or the code, nobody can open the vault.

## No icon in the system tray

On GNOME, turn on the AppIndicator extension. Without a tray, closing the window quits Jatayu, and **Start Jatayu when you sign in** starts it minimised.

## “No Chrome or Chromium was found”

Making a PDF or an infographic needs Chrome, Chromium, Edge or Brave on the computer that holds your vault. Install one and ask again.

## An update won’t install

1. Unlock the vault first, so it can be backed up.
2. Stop any meeting recording and end any voice chat. Jatayu won’t update during either.
3. Type your computer’s password if it asks.
4. If the copy can’t update itself, press **Download** and install the new version.

## A bar says Read-only

Another window or the `jatayu` command has your vault open. Close that, then quit Jatayu and open it again.

## Something is missing from a list

An item that can’t be read is left out, and everything else opens as usual. Close Jatayu and run `jatayu check` to see which. To get it back, restore a copy made before it went missing. See [Backup](help:backup).

## Jatayu says a newer version made this vault

Update Jatayu on this computer. An older version doesn’t open a vault a newer one has used, so that nothing in it is lost.

If it says Jatayu is open somewhere else and hasn’t updated this vault yet, unlock it there, or close it there if it is an older version. Then quit this one and open it again.

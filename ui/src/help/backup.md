---
title: Backup, export and recently deleted
about: Keep a second copy, take your things out, and get back what you deleted.
group: Your data and devices
settings: backup, data, trash
order: 2
related: privacy, devices, troubleshooting
words: back up, restore, recover, undelete, trash, bin, download my data, migrate, move to a new computer, s3, google drive, dropbox, usb, csv, markdown, zip
---

The computer or phone that holds your vault has the only copy until you set up a backup. A backup is an encrypted copy that brings everything back. An export is a set of plain files that other apps can read. Recently deleted covers the everyday mistake.

## Turning on backup

1. Open [Settings → Backup](settings:backup) and the **Where** tab.
2. Choose **A folder**, **Amazon S3** (or a service that works like it) or **Google Cloud Storage**. A folder can be another disk, a network share or a folder that syncs, such as a Dropbox or Google Drive folder.
3. Press **Test**, then **Save**. If you typed a new access key, save before you test.
4. On the **When** tab, turn on **Back up automatically**, choose **How often** and **Keep the last** (7 copies to start with), and save.
5. Press **Back up now** and check that **Last backup** fills in.

Backups run while your vault is open. A missed one runs once the computer is awake and the vault is unlocked, or on a phone with its own vault, once Jatayu next runs.

From a phone, a browser or a connection that may not change where data goes, **Where** is shown but can’t be changed, and you take over backups on the computer that holds your vault.

**Last backup** says how far back the copies go. Jatayu keeps the number you chose, and pressing **Back up now** never removes the newest copy from any of the last seven days.

A folder for backups has to be apart from your Files folder, the vault and Jatayu’s settings folder. One computer at a time backs up to a place. If another has been, backups from here stop and say **Another computer is backing up to this place**: press **Take over these backups** if this is the vault you use now. A vault you have just restored asks the same.

A copy opens with your vault’s password, or its [recovery code](help:privacy), so keep both somewhere other than this computer. After you change the password, the next backup changes it for every copy. A vault with no password makes backups that anyone can read. A copy includes your Files folder, but not downloaded models or the mail search index.

On a phone that keeps its own vault, copies go to a folder on the phone (Android) or to Amazon S3. Android’s own backup and phone-to-phone copy leave Jatayu out, so to move to a new Android phone, restore a copy from here. A folder on the old phone has to be copied to the new one first. A folder written by a computer can be restored on an Android phone, and the other way round, but not written into: choose another folder. A copy in Google Cloud Storage opens only on a computer, and a copy in a folder can’t be opened on an iPhone. On a shared server, the administrator chooses where backups go. A vault kept on a database server isn’t backed up from here.

## Restoring a copy

1. Open [Settings → Backup](settings:backup) and the **Copies** tab. For an older copy, press **Show saved copies** and pick one.
2. Under **Restore**, press **Restore…**. If your backups are in another place, press **Choose…** beside **From somewhere else**.
3. Type the password the vault had when it was last backed up. If you’ve forgotten it, choose **Use your recovery code instead** and set a new password.
4. Press **Restore** and keep Jatayu open. You can press **Stop** while it copies, and nothing changes. If the window locks itself meanwhile, unlock it and press **Open it** once the vault is ready.

The restored vault opens in place of the one you have now, with everything as it was when the copy was made. Files that are already in your Files folder are left alone, and missing ones are put back. If the copy is of a different vault, its files go in a new folder beside yours, except on a phone, which has one files folder for both.

The vault you had before isn’t deleted, so both take up space. To return to it, open the **Copies** tab again and press **Go back to it…**, or press **Open another vault** on the lock screen. Each vault opens with its own password. Every vault you restore or leave stays listed there.

You restore on the computer or phone that holds the vault, not in a browser or on one that’s connected to it.

If a copy was made by a newer Jatayu, the restore stops and asks you to update first.

Mail that was waiting to be sent when the copy was made is not sent: it is back in Drafts, and Jatayu tells you once. Mail you were deleting at that moment is left where it is.

### When a file can’t be restored

One file that can’t be written, because of its name or a missing or damaged piece, doesn’t stop the restore. Jatayu lists what it left out before you open the vault. A file whose name this computer can’t tell from another, or can’t use, may get a new name, and the list says which.

After files were left out, new backups wait, because they wouldn’t hold those files and older copies are deleted in time. Look at the list, restore an older copy first if you need one of the files, then press **Carry on backing up**. It is also at the top of [Settings → Backup](settings:backup).

## Moving to a new computer

Do this when a computer is new, replaced or lost. To use both computers, [connect the new one to the old](help:devices) instead.

1. If you still have the old computer, press **Back up now** in its [Settings → Backup](settings:backup), then quit Jatayu there.
2. Install Jatayu on the new computer and open it.
3. Choose **I already use Jatayu**, then **In a backup**. On a phone, choose **Restore from a backup**.
4. Say where your backups are. For a folder, choose the one that has `vault-header.json` in it. For a bucket, you need its access key, because the one you saved is inside the vault.
5. Pick a copy, type your password and press **Restore**.

Your accounts and settings come back with the vault. Phones and other computers that used the old one need to be [connected again](help:devices), and downloaded models download again when you turn them on. Backup carries on to the same place, so don’t keep using the old computer’s vault as well.

## Exporting your things

An export is not a backup. The files aren’t encrypted, so guard them as you would a diary.

1. Open [Settings → Import & export](settings:data).
2. Check the parts you want, and whether to **Include photographs, video and cover art**.
3. Press the **Export** button, which says how many items, and choose where to save the zip. On a phone it says **Share**, and you send the zip from the share sheet.

Notes and journal entries come out as Markdown, calendars as .ics files, and shelves and tracking as CSV.

## Importing

Under **Import**, press **Choose a file…** and pick a Jatayu export or a zip of Markdown files. Loose Markdown files come in as notes; to bring in journal entries, keep them in a journal folder. Jatayu can’t read a Day One export yet. You see what is inside before anything changes. **Only add what’s missing** keeps what you have. **Replace what’s here** overwrites matching items with the file’s copy.

## Getting back something you deleted

Open [Settings → Recently deleted](settings:trash), or **Recently deleted** in the sidebar of Tasks, Notes, Journal or Library, and press **Restore**. Items stay 30 days unless you change **Keep deleted items for** in [Settings → Files](settings:files), under **Storage**. **Delete forever** can’t be undone.

Some things wait elsewhere or not at all:

- Mail goes to your mail account’s Trash folder.
- Files have their own **Recently deleted** in [Files](help:files).
- Accounts, connections and followed sites are removed at once.
- Transactions from a connected bank can’t be deleted: leave one out of reports instead. Ones you added or imported are deleted forever.

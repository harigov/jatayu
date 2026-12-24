---
title: Backup, export and recently deleted
about: Keep a second copy, take your things out, and get back what you deleted.
group: Your data and devices
settings: backup, data, trash
order: 2
related: privacy, devices, troubleshooting
words: back up, restore, recover, undelete, trash, bin, download my data, migrate, move to a new computer, s3, google drive, dropbox, usb, csv, markdown, zip
---

Your computer holds the only copy of your vault until you set up a backup. A backup is an encrypted copy that brings everything back. An export is a set of plain files that other apps can read. Recently deleted covers the everyday mistake.

## Turning on backup

1. Open [Settings → Backup](settings:backup) and the **Where** tab.
2. Choose **A folder**, **Amazon S3** (or a service that works like it) or **Google Cloud Storage**. A folder can be another disk, a network share or a folder that syncs, such as a Dropbox or Google Drive folder.
3. Press **Test**, then **Save**. If you typed a new access key, save before you test.
4. On the **When** tab, turn on **Back up automatically**, choose **How often** and **Keep the last** (7 copies to start with), and save.
5. Press **Back up now** and check that **Last backup** fills in.

Backups run while your vault is open on this computer. A missed one runs once the computer is awake and the vault is unlocked.

A copy opens with your vault’s password, so keep that safe. After you change the password, older backups still open with the old one. A vault with no password makes backups that anyone can read, and their restore command needs `--unencrypted` added. A copy includes your Files folder, but not downloaded models or the mail search index.

On a shared server, the administrator chooses where backups go. A vault kept on a database server isn’t backed up from here.

## Restoring a copy

Restoring isn’t a button. It’s a command for the `jatayu` command line program, which the installers don’t include: it is built from Jatayu’s source code. Find this out before you need it.

1. In [Settings → Backup](settings:backup), open **Copies**. Press **Show saved copies** and pick one, or leave it on the newest.
2. Under **Restore**, press **Copy** to copy the command.
3. Run it in a terminal on the computer that will hold the vault. It asks for the vault’s password and writes a new folder, `~/jatayu-restored` unless you change it. The folder must be empty or not exist yet.
4. Quit Jatayu.
5. Tell Jatayu to open that folder: put its full path in the file `last-vault` in Jatayu’s settings folder. On Linux that is `~/.config/jatayu/`, on a Mac `~/Library/Application Support/app.Jatayu-Vault.Jatayu/`, on Windows `%APPDATA%\Jatayu Vault\Jatayu\config\`.
6. Open Jatayu and type your password.

## Moving to a new computer

This is a restore too, with the same command. If you still have the old computer, press **Back up now** there first. To use both computers, [connect the new one to the old](help:devices) instead.

On the new one, install Jatayu and set up a vault. Choose the same place under **Where** and press **Save**, then find the command under **Copies**. Leave **Back up automatically** off. **Test** says the place holds another vault’s backups, which is expected. The command asks for the old vault’s password. If you saved an access key for a bucket, set `AWS_ACCESS_KEY_ID` and `AWS_SECRET_ACCESS_KEY` in the terminal first. If your Files folder wasn’t the usual one, add `--files-to` with the folder to put the files in, then choose that folder in [Settings → Files](settings:files). Add `--config` to bring back the computer’s settings, such as paired devices.

## Exporting your things

An export is not a backup. The files aren’t encrypted, so guard them as you would a diary.

1. Open [Settings → Import & export](settings:data).
2. Check the parts you want, and whether to **Include photographs, video and cover art**.
3. Press **Export…** and choose where to save the zip.

Notes and journal entries come out as Markdown, calendars as .ics files, and shelves and tracking as CSV.

## Importing

Under **Import**, press **Choose a file…** and pick a Jatayu export or a zip of Markdown files. You see what is inside before anything changes. **Only add what’s missing** keeps what you have. **Replace what’s here** overwrites matching items with the file’s copy.

## Getting back something you deleted

Open [Settings → Recently deleted](settings:trash), or **Recently deleted** in the sidebar of Tasks, Notes, Journal or Library, and press **Restore**. Items stay 30 days unless you change **Keep deleted items for** in [Settings → Files](settings:files), under **Storage**. **Delete forever** can’t be undone.

Some things wait elsewhere or not at all:

- Mail goes to your mail account’s Trash folder.
- Files have their own **Recently deleted** in [Files](help:files).
- Accounts, connections and followed sites are removed at once.
- Transactions from a connected bank can’t be deleted: leave one out of reports instead. Ones you added or imported are deleted forever.

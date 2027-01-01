---
title: Files
about: Your documents and photos, in an ordinary folder you choose.
group: Apps
app: files
settings: files
order: 11
related: library, privacy, backup
words: documents, photos, pictures, videos, drive, dropbox, google photos, finder, albums, folder, sync, syncthing, encrypt
---

Files shows everything in one folder on the computer that holds your vault, with photos, search inside documents, tags and captions. Other apps and sync tools can use the same folder. A phone that keeps its own vault has the folder inside Jatayu: to use a file in another app, share it.

**The folder is not encrypted.** Anyone who can open your computer’s folders can open what is in it. The exceptions are encrypted files, and the documents and photos you add to Health. Those are kept inside your vault. A new vault with a password also encrypts what you add in the journal and in notes.

## Choosing your folder

Open Files and press **Use this folder**, or **Choose another…**. Do this on the computer that holds your vault. To move it later, move the folder yourself, then choose its new place in [Settings → Files](settings:files).

## Adding and organizing

Press **+** (**Add files**) or drag files in. Right-click a file, or press and hold it, to **Rename**, **Move**, **Add to album**, **Tag…** or **Export…** (**Share…** on a phone). On a phone, swipe a file right to add it to favorites and left to delete it, and pinch your photos to fit more or fewer in a row. The details panel holds a caption, rating, people, place and custom fields, and shows where the file is used.

**Not attached** lists files that no journal entry, note or message refers to. Nothing there is deleted for you.

On a phone, **Share** gives a file to another app; an iPhone or iPad also offers AirDrop and Save to Files, and Android offers **Save to this phone**. Jatayu isn’t in other apps’ share menus yet, so add files with **+**.

Opening a file from a vault on another computer opens a copy. Changes made there are not saved back.

## Encrypting files

- **One file:** choose **Encrypt**. It leaves the folder for your vault, where only Jatayu can open it. **Store as a plain file** moves it back.
- **New files from an app:** under **Encryption** in [Settings → Files](settings:files), turn on the apps you want, such as Journal or Mail.
- **The journal’s and the notes’ files that are already there:** once theirs is on, press **Encrypt them** under **Encryption**. The journal and the notes also offer it once. It goes on in the background and, after a lock, carries on when you unlock. If you quit Jatayu part way, press it again for the rest.

Encrypted files leave your Files folder, so other apps and sync tools can’t see, open or change them. Backups and copies made before still have them. Searching what files say skips them. Opening one in another program opens a copy, and changes made there are not saved back. **Export…** writes an unencrypted copy.

A file you added from Files or from a chat stays where it is when you attach it to an entry or a note, even if that app’s own files are encrypted. Files Jatayu makes are ordinary files unless **Assistant** or **Background work** is on. Files already in **Recently deleted** are not encrypted; they are deleted for good when their time there is up.

## Files from other people

On Windows and macOS, Jatayu marks some files as downloaded from the internet, so your computer takes its usual care when you open them. Windows may show an Office document in Protected View. It marks a mail attachment you save, and a copy of a file from Mail, the Feed, a chat with Jatayu, a routine or background work: when you export it, open it while it is encrypted, or choose **Store as a plain file**. Files you added in Files, the journal, notes or Health, and files found in your folder, are not marked.

Jatayu won’t open a program, script, web page, shortcut or disk image for you. On a computer, choose **Show in folder** and open it yourself.

## Photos and albums

**Photos** shows pictures and videos by the date they were taken. Narrow them by year, person, place, tag or camera. **Albums** group pictures without moving them, so deleting an album keeps the pictures. Press **A** to add the selected pictures to an album.

## Searching

Search matches names, captions, tags, people and places, and finds words inside documents. Encrypted files are read only when you ask.

## Deleting

**Delete** moves a file to **Recently deleted** in Files, where **Restore** brings it back. It’s removed after 30 days unless you change **Keep deleted items for**. **Delete forever…** can’t be undone.

## Missing files

A file that leaves the folder is listed under **Missing**, and Jatayu keeps its tags and captions in case it returns. **Forget…** drops them. If more than half of a large folder vanishes at once, as when a drive is unplugged, none are marked missing.

## What Jatayu does here

By default Jatayu can find, read and organize your files. It also makes them searchable:

- reading documents
- transcribing recordings and videos with your speech model
- describing pictures with your AI model, from a small copy without location or camera details

A new vault starts with recordings and pictures off. Once there is something to read and a model to read it, Files asks: **Turn on**, or **Not now**.

If those models belong to a provider, the sound or pictures are sent there without you opening anything. Encrypted files are never sent by themselves. Turn each off under **Reading** in [Settings → Files](settings:files), choose folders to leave out, or turn off **Let Jatayu find and read your files**. With both off, **Describe now** or **Transcribe now** in a file’s details still reads that one.

**Name the places photos were taken** is off until you turn it on. It sends a photo’s coordinates to OpenStreetMap.

## Questions

**Can I use the folder with other apps?**
Yes. They are ordinary files, and Jatayu picks up changes as they happen and every five minutes.

**Is my folder backed up?**
Yes, when [backup](help:backup) is on, the folder goes with it.

**Why does it say it can’t reach my folder?**
The drive or folder isn’t there. Nothing is changed or marked missing. Reconnect it and press **Try again**.

**Do mail attachments show up here?**
Only the ones you save with **Save to Files**.

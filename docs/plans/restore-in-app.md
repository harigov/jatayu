# Restoring a backup in the app

December 24, 2026. Until now a backup came back only through `jatayu restore`,
a program the installers don't include. The engine was complete
(`backup::restore`); what was missing was a way to use it on the day it is
needed. How backups are stored is [backup.md](backup.md).

## What was decided

- **One screen, two ways in.** `ui/src/components/onboarding/Restore.svelte`
  serves a new computer or phone (Welcome) and Settings → Backup → Copies. The
  fields for "where are they?" are the ones "where should they go?" uses,
  `settings/parts/DestinationFields.svelte`.
- **Nothing is replaced.** A copy is restored into a folder of its own,
  `<data folder>-restored/<date>`, never over the vault that is there. Beside
  the data folder rather than in it, so that clearing away the old vault by
  hand can't take the new one along; inside it on a phone, where an app can
  write nowhere else. That vault stays open and
  usable until the copy is whole, and stays on disk afterwards. Settings shows
  it as "The vault you had before", with a way back. A restore that fails or is
  stopped removes its own folder.
- **The password or the recovery code.** The header beside the copies opens
  with either, and holds the password as of the last backup. With the code the
  person also chooses a new password, and gets a new code, as on the lock
  screen.
- **The Files folder** goes to the usual folder. An older copy of the vault
  that is open uses that vault's folder, where most of the files still are. A
  different vault gets a new folder beside the usual one, so that neither lists
  the other's files; a phone has only the one place. A path read out of a copy
  is never trusted. The restored vault is then pointed at the folder.
- **A copy that won't open is passed over** when the newest was asked for, and
  the person is told which one they got.
- **This computer's settings stay as they are.** Paired devices and the
  server's certificate belong to a computer, and a copy may come from another.
  `jatayu restore --config` still brings them back.
- **A copy with no password is asked about.** Its header is a plain file that
  anybody who can write to the place could have put there.
- **Not from a browser or a connected computer.** Which vault is open is the
  shell's to decide, as `open_vault` is.

## Where it is

| Part | File |
| --- | --- |
| Looking at a place, choosing the folder, clearing up | `crates/jatayu-service/src/backup/bring_back.rs` |
| The shell's commands, on computers and phones | `crates/jatayu-app/src/commands/restore.rs` |
| Which vault was open before (`other-vault`, a path) | `crates/jatayu-vault/src/lib.rs` |
| Opening what came back, without a stray lock screen | `openRestored`, `goBackToVault` in `ui/src/lib/state.svelte.ts` |
| Tests | `crates/jatayu-service/tests/bring_back.rs` |

## Left out

- Deleting the vault that was replaced. It is usually in the data folder, which
  also holds downloaded models and, on a Mac, the settings, so this needs its
  own careful command. Until then both take up space, and help says so.
- Restoring one app or one item. Export and Recently deleted cover the small
  mistakes.
- Checking for free space first. A full disk stops the restore, which clears up
  after itself.

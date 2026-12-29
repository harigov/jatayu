//! A shortcut in the person's own Start menu, with the app's
//! `System.AppUserModel.ID` so that its window is grouped under it, and an
//! `.ico` under their local app data. Both installers take them away again:
//! see `crates/jatayu-app/windows`.

use std::io;
use std::path::PathBuf;

use windows_shell::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows_shell::Win32::System::Com::StructuredStorage::{
    PROPVARIANT, PVCHF_DEFAULT, PropVariantChangeType,
};
use windows_shell::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize, IPersistFile, STGM_READ,
};
use windows_shell::Win32::System::Variant::VT_LPWSTR;
use windows_shell::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows_shell::Win32::UI::Shell::{IShellLinkW, SLGP_RAWPATH, ShellLink};
use windows_shell::core::{HSTRING, Interface};

use super::{AppIcon, text};

/// What a shortcut says.
#[derive(Debug, PartialEq, Eq)]
struct Link {
    target: String,
    arguments: String,
    icon: String,
    id: String,
}

fn folder(variable: &str) -> io::Result<PathBuf> {
    std::env::var_os(variable)
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "there is no home folder"))
}

fn shortcut(item: &AppIcon) -> io::Result<PathBuf> {
    Ok(folder("APPDATA")?
        .join(r"Microsoft\Windows\Start Menu\Programs")
        .join(format!("{}.lnk", item.name)))
}

/// Beside what the program already keeps in the local app data, under its id.
fn picture(item: &AppIcon) -> io::Result<PathBuf> {
    Ok(folder("LOCALAPPDATA")?.join(item.owner).join("app-icons").join(format!("{}.ico", item.id)))
}

pub(super) fn added(item: &AppIcon) -> bool {
    shortcut(item).is_ok_and(|path| path.is_file())
}

pub(super) fn add(item: &AppIcon) -> io::Result<()> {
    let (link, icon) = (shortcut(item)?, picture(item)?);
    for path in [&link, &icon] {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
    }
    std::fs::write(&icon, item.icon)?;
    on_com(|| write_link(item, &link, &icon))
}

pub(super) fn remove(item: &AppIcon) -> io::Result<()> {
    let icon = picture(item)?;
    for path in [&shortcut(item)?, &icon] {
        match std::fs::remove_file(path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    // Goes only when it is empty, which is when this was the last.
    if let Some(parent) = icon.parent() {
        let _ = std::fs::remove_dir(parent);
    }
    Ok(())
}

pub(super) fn recorded_program(item: &AppIcon) -> Option<PathBuf> {
    let link = shortcut(item).ok()?;
    let read = on_com(|| read_link(&link)).ok()?;
    Some(PathBuf::from(read.target))
}

pub(super) fn current(item: &AppIcon) -> bool {
    let (Ok(link), Ok(icon)) = (shortcut(item), picture(item)) else { return false };
    let wanted = Link {
        target: item.program.to_string_lossy().into_owned(),
        arguments: text::arguments(item.args),
        icon: icon.to_string_lossy().into_owned(),
        id: item.id.to_string(),
    };
    std::fs::read(&icon).is_ok_and(|read| read == item.icon)
        && on_com(|| read_link(&link)).is_ok_and(|read| read == wanted)
}

/// Run `f` with COM, on a thread of its own: the caller's may have been set up
/// for the other kind already.
fn on_com<T: Send>(f: impl FnOnce() -> windows_shell::core::Result<T> + Send) -> io::Result<T> {
    std::thread::scope(|scope| {
        let thread = scope.spawn(|| -> io::Result<T> {
            // SAFETY: a new thread, so no other mode was chosen for it.
            unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok()?;
            let done = f();
            // SAFETY: pairs with the call above; `f` has dropped all it made.
            unsafe { CoUninitialize() };
            Ok(done?)
        });
        thread.join().unwrap_or_else(|_| Err(io::Error::other("the shortcut was not written")))
    })
}

fn write_link(
    item: &AppIcon,
    path: &std::path::Path,
    icon: &std::path::Path,
) -> windows_shell::core::Result<()> {
    // SAFETY: COM is set up on this thread, and every string outlives its call.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(item.program))?;
        link.SetArguments(&HSTRING::from(text::arguments(item.args)))?;
        link.SetDescription(&HSTRING::from(item.comment))?;
        link.SetIconLocation(&HSTRING::from(icon), 0)?;
        if let Some(parent) = item.program.parent() {
            link.SetWorkingDirectory(&HSTRING::from(parent))?;
        }
        let store: IPropertyStore = link.cast()?;
        // The shell keeps this one as a wide string, not the `BSTR` a
        // `PROPVARIANT` is made from here.
        let mut id = PROPVARIANT::default();
        PropVariantChangeType(&mut id, &PROPVARIANT::from(item.id), PVCHF_DEFAULT, VT_LPWSTR)?;
        store.SetValue(&PKEY_AppUserModel_ID, &id)?;
        store.Commit()?;
        link.cast::<IPersistFile>()?.Save(&HSTRING::from(path), true)
    }
}

fn read_link(path: &std::path::Path) -> windows_shell::core::Result<Link> {
    let until_nul = |units: &[u16]| {
        let end = units.iter().position(|&unit| unit == 0).unwrap_or(units.len());
        String::from_utf16_lossy(&units[..end])
    };
    let (mut target, mut arguments, mut icon) = ([0u16; 1024], [0u16; 1024], [0u16; 1024]);
    let mut index = 0;
    // SAFETY: COM is set up on this thread; each buffer is passed with its
    // length, and no find data is asked for.
    let id = unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.cast::<IPersistFile>()?.Load(&HSTRING::from(path), STGM_READ)?;
        link.GetPath(&mut target, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)?;
        link.GetArguments(&mut arguments)?;
        link.GetIconLocation(&mut icon, &mut index)?;
        link.cast::<IPropertyStore>()?.GetValue(&PKEY_AppUserModel_ID)?.to_string()
    };
    Ok(Link {
        target: until_nul(&target),
        arguments: until_nul(&arguments),
        icon: until_nul(&icon),
        id,
    })
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn a_shortcut_is_written_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let (path, icon) = (dir.path().join("Jatayu Tasks.lnk"), dir.path().join("todo.ico"));
        let program = std::env::current_exe().unwrap();
        let item = AppIcon {
            id: "app.jatayu.Jatayu.todo",
            owner: "app.jatayu.Jatayu",
            section: "todo",
            name: "Jatayu Tasks",
            generic_name: "Tasks",
            comment: "What to do next.",
            keywords: &[],
            program: Path::new(&program),
            args: &["--app", "todo"],
            icon: &[],
        };
        on_com(|| write_link(&item, &path, &icon)).unwrap();
        let read = on_com(|| read_link(&path)).unwrap();
        assert_eq!(read.arguments, "--app todo");
        assert_eq!(read.id, item.id);
        assert_eq!(Path::new(&read.icon), icon);
        assert!(read.target.eq_ignore_ascii_case(&program.to_string_lossy()), "{read:?}");
    }
}

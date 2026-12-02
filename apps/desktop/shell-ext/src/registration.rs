use std::path::PathBuf;

use winreg::enums::{HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, KEY_WRITE};
use winreg::RegKey;

pub const CLSID_TEXT: &str = "{2F3B7C8E-6D2A-4A4B-9C8E-1F0D2A7B6C31}";
const HOOK_KEY: &str = r"Directory\shellex\CopyHookHandlers\LightGuardDrag";

fn dll_path() -> std::io::Result<PathBuf> {
    use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
    let mut buf = vec![0u16; 32768];
    let len = unsafe { GetModuleFileNameW(None, &mut buf) } as usize;
    if len == 0 || len >= buf.len() {
        return Err(std::io::Error::last_os_error());
    }
    Ok(PathBuf::from(String::from_utf16_lossy(&buf[..len])))
}

fn write_root(root: &RegKey, path: &str) -> std::io::Result<()> {
    let (clsid, _) = root.create_subkey_with_flags(
        format!(r"CLSID\{CLSID_TEXT}\InprocServer32"),
        KEY_WRITE,
    )?;
    clsid.set_value("", &path)?;
    clsid.set_value("ThreadingModel", &"Apartment")?;
    clsid.set_value("DragHookProtocol", &1u32)?;
    let (hook, _) = root.create_subkey_with_flags(HOOK_KEY, KEY_WRITE)?;
    hook.set_value("", &CLSID_TEXT)?;
    Ok(())
}

fn delete_root(root: &RegKey) {
    let _ = root.delete_subkey_all(format!(r"CLSID\{CLSID_TEXT}"));
    let _ = root.delete_subkey_all(HOOK_KEY);
}

pub fn register() -> std::io::Result<()> {
    register_with_path(&dll_path()?)
}

pub fn register_with_path(path: &std::path::Path) -> std::io::Result<()> {
    let path_text = path.to_string_lossy().to_string();
    let hkcr = RegKey::predef(HKEY_CLASSES_ROOT);
    if write_root(&hkcr, &path_text).is_ok() {
        return Ok(());
    }
    let classes = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey_with_flags(r"Software\Classes", KEY_WRITE)?
        .0;
    write_root(&classes, &path_text)
}

pub fn unregister() -> std::io::Result<()> {
    delete_root(&RegKey::predef(HKEY_CLASSES_ROOT));
    if let Ok(classes) = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(r"Software\Classes", KEY_WRITE)
    {
        delete_root(&classes);
    }
    Ok(())
}
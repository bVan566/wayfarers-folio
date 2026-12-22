//! Finds World of Warcraft clients and the character files inside them.
//! Looks only; nothing under the game folder is ever written.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{ERROR_SUCCESS, HANDLE};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_BACKUP_SEMANTICS, FILE_NAME_NORMALIZED, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, FILE_TYPE_DISK, GETFINALPATHNAMEBYHANDLE_FLAGS, GetDriveTypeW, GetFileType,
    GetFinalPathNameByHandleW, VOLUME_NAME_DOS,
};
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::core::{HSTRING, w};

const ADDON_FILE: &str = "WoWToolsForever.lua";
/// Folders between an account and a character: one today, spare for change.
const MAX_GROUPS: usize = 3;

/// Where a character's data comes from. The parts that identify it do not
/// include the installation path, so moving the game keeps the character.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Origin {
    /// Client folder, such as `_forever_`.
    pub client: String,
    pub account: String,
    /// Folders between account and character. Not a server name.
    pub group: String,
    pub folder: String,
}

impl Origin {
    /// Stable identifier. Two characters that share a name differ here.
    pub fn id(&self) -> String {
        let text = [&self.client, &self.account, &self.group, &self.folder].map(|s| s.to_lowercase()).join("\n");
        let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
        let slug: String = self.folder.chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
        format!("{}-{:08x}", slug.to_lowercase(), hash as u32)
    }
}

#[derive(Debug)]
pub struct Source {
    pub origin: Origin,
    pub file: PathBuf,
    /// The client folder the file was found under, and must stay under.
    pub client: PathBuf,
}

/// Opens a character file for reading, once, and makes sure that what was
/// opened is a regular file on disk inside the client folder, wherever links on
/// the way lead. Read-only and fully shared, so the game can keep writing or
/// replacing the file. If containment cannot be verified, the file is not used.
pub fn open_contained(client: &Path, file: &Path) -> Result<fs::File, String> {
    use std::os::windows::fs::OpenOptionsExt;
    let share = (FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE).0;
    let f = fs::OpenOptions::new().read(true).share_mode(share).open(file);
    let f = f.map_err(|e| format!("file not readable: {e}"))?;
    let on_disk = unsafe { GetFileType(handle(&f)) } == FILE_TYPE_DISK;
    if !on_disk || !f.metadata().is_ok_and(|m| m.is_file()) {
        return Err("not a regular file".into());
    }
    let root = fs::OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES.0)
        .share_mode(share)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
        .open(client)
        .map_err(|e| format!("game folder not available: {e}"))?;
    let (inside, root) = (final_path(&f)?, final_path(&root)?);
    if inside == root || !inside.starts_with(&root) {
        return Err("the file leads outside the game folder and was not read".into());
    }
    Ok(f)
}

/// Where an open handle really is, after links, in normalized form.
fn final_path(f: &fs::File) -> Result<PathBuf, String> {
    use std::os::windows::ffi::OsStringExt;
    let mut buf = vec![0u16; 512];
    loop {
        let flags = GETFINALPATHNAMEBYHANDLE_FLAGS(FILE_NAME_NORMALIZED.0 | VOLUME_NAME_DOS.0);
        let n = unsafe { GetFinalPathNameByHandleW(handle(f), &mut buf, flags) } as usize;
        if n == 0 {
            return Err(format!("could not verify where the file is: {}", std::io::Error::last_os_error()));
        }
        if n < buf.len() {
            return Ok(PathBuf::from(std::ffi::OsString::from_wide(&buf[..n])));
        }
        buf.resize(n + 1, 0);
    }
}

fn handle(f: &fs::File) -> HANDLE {
    use std::os::windows::io::AsRawHandle;
    HANDLE(f.as_raw_handle())
}

/// Client folders for a manually chosen directory, which may be the
/// installation, a client inside it, or anything below that.
pub fn clients_at(chosen: &Path) -> Vec<PathBuf> {
    let is_client = |p: &Path| p.join("WTF").join("Account").is_dir();
    if let Some(up) = chosen.ancestors().take(7).find(|p| is_client(p)) {
        return vec![up.to_owned()];
    }
    subfolders(chosen).into_iter().filter(|p| is_client(p)).collect()
}

/// Clients in the registered installation and the usual places.
pub fn find_clients() -> Vec<PathBuf> {
    let mut places = registered_folders();
    for drive in (b'A'..=b'Z').map(|d| format!("{}:\\", d as char)).filter(|d| is_fixed(d)) {
        for parent in ["", "Program Files (x86)", "Program Files", "Games", "Blizzard"] {
            places.push(Path::new(&drive).join(parent).join("World of Warcraft"));
        }
    }
    let mut found: Vec<PathBuf> = Vec::new();
    for client in places.iter().filter(|p| p.is_dir()).flat_map(|p| clients_at(p)) {
        if !found.iter().any(|f| f.as_os_str().eq_ignore_ascii_case(client.as_os_str())) {
            found.push(client);
        }
    }
    found
}

fn is_fixed(drive: &str) -> bool {
    const DRIVE_FIXED: u32 = 3;
    unsafe { GetDriveTypeW(&HSTRING::from(drive)) == DRIVE_FIXED }
}

fn registered_folders() -> Vec<PathBuf> {
    let keys = [
        w!("SOFTWARE\\WOW6432Node\\Blizzard Entertainment\\World of Warcraft"),
        w!("SOFTWARE\\Blizzard Entertainment\\World of Warcraft"),
    ];
    let read = |key| {
        let mut buf = [0u16; 512];
        let mut size = size_of_val(&buf) as u32;
        let out = Some(buf.as_mut_ptr().cast());
        let r = unsafe {
            RegGetValueW(HKEY_LOCAL_MACHINE, key, w!("InstallPath"), RRF_RT_REG_SZ, None, out, Some(&mut size))
        };
        let end = buf.iter().position(|c| *c == 0)?;
        (r == ERROR_SUCCESS && end > 0).then(|| PathBuf::from(String::from_utf16_lossy(&buf[..end])))
    };
    keys.into_iter().filter_map(read).collect()
}

/// Every character file below a client. The file of the same name directly
/// under an account holds account settings and is not a character.
pub fn characters(client: &Path) -> Vec<Source> {
    let mut out = Vec::new();
    for account in subfolders(&client.join("WTF").join("Account")) {
        let mut level = vec![(account.clone(), Vec::<String>::new())];
        for _ in 0..=MAX_GROUPS {
            let mut deeper = Vec::new();
            for (dir, groups) in level {
                for sub in subfolders(&dir).into_iter().filter(|s| name(s) != "SavedVariables") {
                    let file = sub.join("SavedVariables").join(ADDON_FILE);
                    if file.is_file() {
                        let origin = Origin {
                            client: name(client),
                            account: name(&account),
                            group: groups.join("/"),
                            folder: name(&sub),
                        };
                        out.push(Source { origin, file, client: client.to_owned() });
                    }
                    let groups = [groups.as_slice(), &[name(&sub)]].concat();
                    deeper.push((sub, groups));
                }
            }
            level = deeper;
        }
    }
    out
}

fn name(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// Real folders only: links could lead anywhere, including back here.
fn subfolders(dir: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(dir).into_iter().flatten().flatten();
    let mut v: Vec<_> = entries.filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect();
    v.sort();
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_characters_but_not_account_files() {
        let root = std::env::temp_dir().join(format!("bvan-ledger-find-{}", std::process::id()));
        let client = root.join("_any_");
        for dir in ["A#1", "A#1/7/Same-Name", "A#1/8/Same-Name", "A#1/7/No-Addon"] {
            let sv = client.join("WTF/Account").join(dir).join("SavedVariables");
            fs::create_dir_all(&sv).unwrap();
            if !dir.ends_with("No-Addon") {
                fs::write(sv.join(ADDON_FILE), "").unwrap();
            }
        }
        for chosen in [root.clone(), client.clone(), client.join("WTF"), client.join("WTF/Account/A#1/7")] {
            assert_eq!(clients_at(&chosen), std::slice::from_ref(&client), "{chosen:?}");
        }
        let found = characters(&client);
        let groups: Vec<_> = found.iter().map(|s| s.origin.group.as_str()).collect();
        assert_eq!(groups, ["7", "8"]);
        assert_ne!(found[0].origin.id(), found[1].origin.id(), "same name, different character");
        fs::remove_dir_all(root).unwrap();
    }
}

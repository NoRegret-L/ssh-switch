//! SFTP v3 virtual root: /C, /D, ... map to local Windows volumes.
use russh_sftp::{
    protocol::{
        Attrs, Data, File, FileAttributes, Handle, Name, OpenFlags, Status, StatusCode,
    },
    server::Handler,
};
use std::{
    collections::{HashMap, VecDeque},
    fs,
    io::{self, Read, Seek, SeekFrom, Write},
    os::windows::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
    time::{Duration, UNIX_EPOCH},
};
use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives, MoveFileW};

type Result<T> = std::result::Result<T, StatusCode>;

const MAX_HANDLES: usize = 128;
const MAX_READ: usize = 256 * 1024;
const DIR_BATCH: usize = 64;
const REPARSE_POINT: u32 = 0x400;

fn status(err: io::Error) -> StatusCode {
    match err.kind() {
        io::ErrorKind::NotFound => StatusCode::NoSuchFile,
        io::ErrorKind::PermissionDenied => StatusCode::PermissionDenied,
        _ => StatusCode::Failure,
    }
}

fn ok(id: u32) -> Status {
    Status {
        id,
        status_code: StatusCode::Ok,
        error_message: "OK".into(),
        language_tag: "en".into(),
    }
}

fn drive_root(letter: char) -> PathBuf {
    PathBuf::from(format!("{letter}:\\"))
}

fn drives() -> Vec<char> {
    let mask = unsafe { GetLogicalDrives() };
    (0..26)
        .filter(|i| mask & (1 << i) != 0)
        .map(|i| (b'A' + i as u8) as char)
        .filter(|letter| {
            let root: Vec<u16> = drive_root(*letter)
                .as_os_str()
                .encode_wide()
                .chain(Some(0))
                .collect();
            // DRIVE_REMOVABLE (2), DRIVE_FIXED (3), DRIVE_CDROM (5),
            // DRIVE_RAMDISK (6). Never export network drives.
            matches!(unsafe { GetDriveTypeW(root.as_ptr()) }, 2 | 3 | 5 | 6)
        })
        .collect()
}

fn valid_component(name: &str) -> bool {
    if name.is_empty()
        || name.ends_with([' ', '.'])
        || name
            .chars()
            .any(|c| c.is_control() || "<>:\"\\|?*".contains(c))
    {
        return false;
    }
    // Windows reserved device aliases, including superscript COM/LPT digits.
    let stem = name.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") {
        return false;
    }
    !["COM", "LPT"].iter().any(|prefix| {
        stem.strip_prefix(*prefix)
            .is_some_and(|suffix| matches!(suffix, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"))
    })
}

#[derive(Debug, PartialEq, Eq)]
struct VirtualPath {
    parts: Vec<String>,
}

impl VirtualPath {
    fn parse(path: &str) -> Result<Self> {
        if path.contains('\\') || path.starts_with("//") {
            return Err(StatusCode::PermissionDenied);
        }
        let mut parts = Vec::new();
        for part in path.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    parts.pop();
                }
                _ if valid_component(part) => {
                    if parts.is_empty() {
                        if part.len() != 1 || !part.as_bytes()[0].is_ascii_alphabetic() {
                            return Err(StatusCode::NoSuchFile);
                        }
                        parts.push(part.to_ascii_uppercase());
                    } else {
                        parts.push(part.to_owned());
                    }
                }
                _ => return Err(StatusCode::PermissionDenied),
            }
        }
        Ok(Self { parts })
    }

    fn canonical(&self) -> String {
        format!("/{}", self.parts.join("/"))
    }

    fn root(&self) -> bool {
        self.parts.is_empty()
    }

    fn local(&self, allow_missing_final: bool) -> Result<PathBuf> {
        let letter = self
            .parts
            .first()
            .and_then(|part| part.chars().next())
            .ok_or(StatusCode::PermissionDenied)?;
        if !drives().contains(&letter) {
            return Err(StatusCode::NoSuchFile);
        }
        let mut path = drive_root(letter);
        reject_reparse(&path, false)?;
        for (index, part) in self.parts.iter().enumerate().skip(1) {
            path.push(part);
            reject_reparse(&path, allow_missing_final && index + 1 == self.parts.len())?;
        }
        Ok(path)
    }

    fn mutable_path(&self, allow_missing: bool) -> Result<PathBuf> {
        if self.parts.len() < 2 {
            return Err(StatusCode::PermissionDenied);
        }
        self.local(allow_missing)
    }
}

fn reject_reparse(path: &Path, allow_missing: bool) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_attributes() & REPARSE_POINT != 0 => {
            Err(StatusCode::PermissionDenied)
        }
        Ok(_) => Ok(()),
        Err(err) if allow_missing && err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(status(err)),
    }
}

enum Directory {
    Drives(VecDeque<File>),
    Entries(fs::ReadDir),
}

enum Entry {
    File(fs::File),
    Directory(Directory),
}

#[derive(Default)]
pub struct Filesystem {
    next: u64,
    handles: HashMap<String, Entry>,
}

impl Filesystem {
    fn insert(&mut self, id: u32, entry: Entry) -> Result<Handle> {
        if self.handles.len() >= MAX_HANDLES {
            return Err(StatusCode::Failure);
        }
        self.next = self.next.checked_add(1).ok_or(StatusCode::Failure)?;
        let handle = self.next.to_string();
        self.handles.insert(handle.clone(), entry);
        Ok(Handle { id, handle })
    }

    fn file(&mut self, handle: &str) -> Result<&mut fs::File> {
        match self.handles.get_mut(handle) {
            Some(Entry::File(file)) => Ok(file),
            _ => Err(StatusCode::Failure),
        }
    }

    fn attrs(path: &VirtualPath) -> Result<FileAttributes> {
        if path.root() {
            Ok(FileAttributes::dummy())
        } else {
            fs::metadata(path.local(false)?)
                .map(|meta| FileAttributes::from(&meta))
                .map_err(status)
        }
    }
}

fn apply_attrs(file: &fs::File, attrs: &FileAttributes) -> Result<()> {
    // No Unix ownership/ACL translation. Windows remains the authority.
    if attrs.uid.is_some() || attrs.gid.is_some() || attrs.permissions.is_some() {
        return Err(StatusCode::OpUnsupported);
    }
    if let Some(size) = attrs.size {
        file.set_len(size).map_err(status)?;
    }
    let mut times = fs::FileTimes::new();
    if let Some(time) = attrs.atime {
        times = times.set_accessed(UNIX_EPOCH + Duration::from_secs(time.into()));
    }
    if let Some(time) = attrs.mtime {
        times = times.set_modified(UNIX_EPOCH + Duration::from_secs(time.into()));
    }
    if attrs.atime.is_some() || attrs.mtime.is_some() {
        file.set_times(times).map_err(status)?;
    }
    Ok(())
}

impl Handler for Filesystem {
    type Error = StatusCode;

    fn unimplemented(&self) -> StatusCode {
        StatusCode::OpUnsupported
    }

    async fn realpath(&mut self, id: u32, path: String) -> Result<Name> {
        let path = VirtualPath::parse(&path)?;
        if !path.root() {
            path.local(true)?;
        }
        Ok(Name {
            id,
            files: vec![File::dummy(path.canonical())],
        })
    }

    async fn stat(&mut self, id: u32, path: String) -> Result<Attrs> {
        Ok(Attrs {
            id,
            attrs: Self::attrs(&VirtualPath::parse(&path)?)?,
        })
    }

    async fn lstat(&mut self, id: u32, path: String) -> Result<Attrs> {
        self.stat(id, path).await
    }

    async fn fstat(&mut self, id: u32, handle: String) -> Result<Attrs> {
        let attrs = self.file(&handle)?.metadata().map_err(status)?;
        Ok(Attrs {
            id,
            attrs: FileAttributes::from(&attrs),
        })
    }

    async fn opendir(&mut self, id: u32, path: String) -> Result<Handle> {
        let path = VirtualPath::parse(&path)?;
        let dir = if path.root() {
            Directory::Drives(
                drives()
                    .into_iter()
                    .map(|letter| File::new(letter.to_string(), FileAttributes::dummy()))
                    .collect(),
            )
        } else {
            Directory::Entries(fs::read_dir(path.local(false)?).map_err(status)?)
        };
        self.insert(id, Entry::Directory(dir))
    }

    async fn readdir(&mut self, id: u32, handle: String) -> Result<Name> {
        let Some(Entry::Directory(dir)) = self.handles.get_mut(&handle) else {
            return Err(StatusCode::Failure);
        };
        let mut files = Vec::new();
        match dir {
            Directory::Drives(entries) => {
                while let Some(file) = entries.pop_front() {
                    files.push(file);
                }
            }
            Directory::Entries(entries) => {
                while files.len() < DIR_BATCH {
                    let Some(entry) = entries.next() else { break };
                    let entry = entry.map_err(status)?;
                    let Ok(name) = entry.file_name().into_string() else {
                        continue;
                    };
                    if !valid_component(&name) {
                        continue;
                    }
                    let Ok(meta) = fs::symlink_metadata(entry.path()) else {
                        continue;
                    };
                    if meta.file_attributes() & REPARSE_POINT != 0 {
                        continue;
                    }
                    files.push(File::new(name, FileAttributes::from(&meta)));
                }
            }
        }
        if files.is_empty() {
            Err(StatusCode::Eof)
        } else {
            Ok(Name { id, files })
        }
    }

    async fn open(
        &mut self,
        id: u32,
        filename: String,
        flags: OpenFlags,
        _attrs: FileAttributes,
    ) -> Result<Handle> {
        if self.handles.len() >= MAX_HANDLES {
            return Err(StatusCode::Failure);
        }
        let path = VirtualPath::parse(&filename)?.mutable_path(flags.contains(OpenFlags::CREATE))?;
        let mut options = fs::OpenOptions::new();
        options
            .read(flags.contains(OpenFlags::READ))
            .write(flags.contains(OpenFlags::WRITE))
            .append(flags.contains(OpenFlags::APPEND))
            .truncate(flags.contains(OpenFlags::TRUNCATE))
            .create(flags.contains(OpenFlags::CREATE))
            .create_new(flags.contains(OpenFlags::CREATE) && flags.contains(OpenFlags::EXCLUDE));
        let file = options.open(path).map_err(status)?;
        self.insert(id, Entry::File(file))
    }

    async fn close(&mut self, id: u32, handle: String) -> Result<Status> {
        if self.handles.remove(&handle).is_none() {
            return Err(StatusCode::Failure);
        }
        Ok(ok(id))
    }

    async fn read(&mut self, id: u32, handle: String, offset: u64, len: u32) -> Result<Data> {
        let file = self.file(&handle)?;
        file.seek(SeekFrom::Start(offset)).map_err(status)?;
        let mut data = vec![0; (len as usize).min(MAX_READ)];
        let n = file.read(&mut data).map_err(status)?;
        if n == 0 && len != 0 {
            return Err(StatusCode::Eof);
        }
        data.truncate(n);
        Ok(Data { id, data })
    }

    async fn write(
        &mut self,
        id: u32,
        handle: String,
        offset: u64,
        data: Vec<u8>,
    ) -> Result<Status> {
        let file = self.file(&handle)?;
        file.seek(SeekFrom::Start(offset)).map_err(status)?;
        file.write_all(&data).map_err(status)?;
        Ok(ok(id))
    }

    async fn mkdir(&mut self, id: u32, path: String, _attrs: FileAttributes) -> Result<Status> {
        fs::create_dir(VirtualPath::parse(&path)?.mutable_path(true)?).map_err(status)?;
        Ok(ok(id))
    }

    async fn rmdir(&mut self, id: u32, path: String) -> Result<Status> {
        fs::remove_dir(VirtualPath::parse(&path)?.mutable_path(false)?).map_err(status)?;
        Ok(ok(id))
    }

    async fn remove(&mut self, id: u32, path: String) -> Result<Status> {
        fs::remove_file(VirtualPath::parse(&path)?.mutable_path(false)?).map_err(status)?;
        Ok(ok(id))
    }

    async fn rename(&mut self, id: u32, oldpath: String, newpath: String) -> Result<Status> {
        let old = VirtualPath::parse(&oldpath)?.mutable_path(false)?;
        let new = VirtualPath::parse(&newpath)?.mutable_path(true)?;
        let wide = |path: &Path| -> Vec<u16> {
            path.as_os_str().encode_wide().chain(Some(0)).collect()
        };
        let old = wide(&old);
        let new = wide(&new);
        // MoveFileW, unlike replace-existing rename, cannot overwrite a destination.
        if unsafe { MoveFileW(old.as_ptr(), new.as_ptr()) } == 0 {
            return Err(status(io::Error::last_os_error()));
        }
        Ok(ok(id))
    }

    async fn setstat(&mut self, id: u32, path: String, attrs: FileAttributes) -> Result<Status> {
        let file = fs::OpenOptions::new()
            .write(true)
            .open(VirtualPath::parse(&path)?.mutable_path(false)?)
            .map_err(status)?;
        apply_attrs(&file, &attrs)?;
        Ok(ok(id))
    }

    async fn fsetstat(&mut self, id: u32, handle: String, attrs: FileAttributes) -> Result<Status> {
        apply_attrs(self.file(&handle)?, &attrs)?;
        Ok(ok(id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_normalization() {
        assert_eq!(VirtualPath::parse(".").unwrap().canonical(), "/");
        assert_eq!(
            VirtualPath::parse("/c/Users/../Windows").unwrap().canonical(),
            "/C/Windows"
        );
        assert_eq!(VirtualPath::parse("/C/../D").unwrap().canonical(), "/D");
    }

    #[test]
    fn rejects_device_names_and_non_filesystem_paths() {
        for path in [
            "/C/NUL.txt",
            "/C/COM¹",
            "/C/file:stream",
            "/C/foo. ",
            "/C/CONIN$",
            "//server/share",
            r"\\.\PhysicalDrive0",
            r"/C/a\b",
        ] {
            assert!(VirtualPath::parse(path).is_err(), "{path}");
        }
        assert!(VirtualPath::parse("/C").unwrap().mutable_path(false).is_err());
    }
}

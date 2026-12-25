//! Escrituras en datos del usuario desde el residente elevado.
#[cfg(windows)]
use std::os::windows::{
    fs::{MetadataExt, OpenOptionsExt},
    io::AsRawHandle,
};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};
#[cfg(windows)]
use windows::Win32::{
    Foundation::HANDLE,
    Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom},
    Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ, FILE_SHARE_WRITE,
        GetFileInformationByHandle,
    },
};

fn refused(path: &Path) -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        format!(
            "Se rechazó un enlace o punto de reanálisis: {}",
            path.display()
        ),
    )
}

fn is_reparse(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}

pub fn refuse_reparse(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if is_reparse(&meta) => Err(refused(path)),
        Ok(_) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

// Mantenemos abiertos todos los ancestros sin FILE_SHARE_DELETE para impedir
// que se intercambien por junctions entre la validación y la escritura.
fn parent_guard(path: &Path) -> io::Result<Vec<File>> {
    let absolute = std::path::absolute(path)?;
    let parent = absolute
        .parent()
        .ok_or_else(|| io::Error::other("Falta el directorio padre"))?;
    let mut guards = Vec::new();
    for dir in parent.ancestors().collect::<Vec<_>>().into_iter().rev() {
        refuse_reparse(dir)?;
        if !dir.exists() {
            match fs::create_dir(dir) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        }
        #[cfg(windows)]
        {
            let file = OpenOptions::new()
                .read(true)
                .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0)
                .open(dir)?;
            if is_reparse(&file.metadata()?) {
                return Err(refused(dir));
            }
            guards.push(file);
        }
    }
    Ok(guards)
}

fn no_follow(options: &mut OpenOptions) {
    #[cfg(windows)]
    options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0);
    #[cfg(not(windows))]
    let _ = options;
}

fn check_open_file(file: &File, path: &Path) -> io::Result<()> {
    if is_reparse(&file.metadata()?) {
        return Err(refused(path));
    }
    #[cfg(windows)]
    {
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info) }
            .map_err(io::Error::other)?;
        if info.nNumberOfLinks > 1 {
            return Err(refused(path));
        }
    }
    Ok(())
}

fn random_name() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    #[cfg(windows)]
    unsafe { BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }
        .ok()
        .map_err(io::Error::other)?;
    #[cfg(not(windows))]
    {
        use io::Read;
        File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    }
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

pub fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let _parents = parent_guard(path)?;
    refuse_reparse(path)?;
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let (tmp, mut file) = loop {
        let tmp = dir.join(format!(".monselect-{}.tmp", random_name()?));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        no_follow(&mut options);
        match options.open(&tmp) {
            Ok(file) => break (tmp, file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let result = (|| {
        check_open_file(&file, &tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        refuse_reparse(path)?;
        fs::rename(&tmp, path)
    })();
    drop(file);
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// Lee el original sin seguir enlaces antes de generar el backup.
pub fn read_for_backup(path: &Path) -> io::Result<Vec<u8>> {
    use io::Read;
    let _parents = parent_guard(path)?;
    refuse_reparse(path)?;
    let mut options = OpenOptions::new();
    options.read(true);
    no_follow(&mut options);
    let mut file = options.open(path)?;
    check_open_file(&file, path)?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(bytes)
}

pub fn append_line(path: &Path, line: &str) -> io::Result<()> {
    let _parents = parent_guard(path)?;
    refuse_reparse(path)?;
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    no_follow(&mut options);
    let mut file = options.open(path)?;
    check_open_file(&file, path)?;
    write!(file, "{line}\r\n")
}

pub fn backup_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".bak");
    PathBuf::from(name)
}

pub fn remove_file(path: &Path) -> io::Result<()> {
    let _parents = parent_guard(path)?;
    refuse_reparse(path)?;
    fs::remove_file(path)
}

//! Escrituras en datos del usuario desde el residente elevado.
#[cfg(windows)]
use std::os::windows::{
    ffi::{OsStrExt, OsStringExt},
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
    Foundation::{GENERIC_WRITE, HANDLE},
    Globalization::{CSTR_EQUAL, CompareStringOrdinal},
    Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom},
    Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, DELETE, FILE_ATTRIBUTE_REPARSE_POINT, FILE_DISPOSITION_INFO,
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_NAME_NORMALIZED,
        FILE_READ_ATTRIBUTES, FILE_RENAME_INFO, FILE_SHARE_READ, FILE_SHARE_WRITE,
        FileDispositionInfo, FileRenameInfo, GETFINALPATHNAMEBYHANDLE_FLAGS,
        GetFileInformationByHandle, GetFinalPathNameByHandleW, SetFileInformationByHandle,
        VOLUME_NAME_DOS,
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

struct ParentGuard {
    _handles: Vec<File>,
    #[cfg(windows)]
    final_path: PathBuf,
}

// Los handles impiden reemplazos por renombre; la ruta final permite detectar
// también un redireccionamiento por reparse point después de abrirlos.
fn parent_guard(path: &Path) -> io::Result<ParentGuard> {
    let absolute = std::path::absolute(path)?;
    let parent = absolute
        .parent()
        .ok_or_else(|| io::Error::other("Falta el directorio padre"))?;
    let mut guards = ParentGuard {
        _handles: Vec::new(),
        #[cfg(windows)]
        final_path: PathBuf::new(),
    };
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
            let final_path = final_path(&file)?;
            if let Some(name) = dir.file_name()
                && !final_paths_match(&final_path, &guards.final_path.join(name))
            {
                return Err(refused(dir));
            }
            guards.final_path = final_path;
            guards._handles.push(file);
        }
    }
    Ok(guards)
}

#[cfg(windows)]
fn final_path(file: &File) -> io::Result<PathBuf> {
    let mut buffer = vec![0u16; 260];
    loop {
        let len = unsafe {
            GetFinalPathNameByHandleW(
                HANDLE(file.as_raw_handle()),
                &mut buffer,
                GETFINALPATHNAMEBYHANDLE_FLAGS(FILE_NAME_NORMALIZED.0 | VOLUME_NAME_DOS.0),
            )
        } as usize;
        if len == 0 {
            return Err(io::Error::last_os_error());
        }
        if len >= buffer.len() {
            buffer.resize(len + 1, 0);
            continue;
        }
        return Ok(std::ffi::OsString::from_wide(&buffer[..len]).into());
    }
}

#[cfg(windows)]
fn final_paths_match(actual: &Path, expected: &Path) -> bool {
    fn normalized(path: &Path) -> Vec<u16> {
        let units: Vec<_> = path.as_os_str().encode_wide().collect();
        let prefix: Vec<_> = r"\\?\".encode_utf16().collect();
        let unc: Vec<_> = r"UNC\".encode_utf16().collect();
        if let Some(rest) = units.strip_prefix(prefix.as_slice()) {
            if rest
                .get(..unc.len())
                .is_some_and(|head| unsafe { CompareStringOrdinal(head, &unc, true) == CSTR_EQUAL })
            {
                return r"\\"
                    .encode_utf16()
                    .chain(rest[unc.len()..].iter().copied())
                    .collect();
            }
            return rest.to_vec();
        }
        units
    }
    let actual = normalized(actual);
    let expected = normalized(expected);
    unsafe { CompareStringOrdinal(&actual, &expected, true) == CSTR_EQUAL }
}

fn no_follow(options: &mut OpenOptions) {
    #[cfg(windows)]
    options
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0);
    #[cfg(not(windows))]
    let _ = options;
}

fn check_open_file(file: &File, path: &Path, parents: &ParentGuard) -> io::Result<()> {
    if is_reparse(&file.metadata()?) {
        return Err(refused(path));
    }
    #[cfg(windows)]
    {
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info) }
            .map_err(io::Error::other)?;
        if info.nNumberOfLinks != 1 {
            return Err(refused(path));
        }
        let name = path.file_name().ok_or_else(|| refused(path))?;
        if !final_paths_match(&final_path(file)?, &parents.final_path.join(name)) {
            return Err(refused(path));
        }
    }
    #[cfg(not(windows))]
    let _ = parents;
    Ok(())
}

#[cfg(windows)]
fn delete_by_handle(file: &File) -> io::Result<()> {
    let info = FILE_DISPOSITION_INFO { DeleteFile: 1 };
    unsafe {
        SetFileInformationByHandle(
            HANDLE(file.as_raw_handle()),
            FileDispositionInfo,
            (&info as *const FILE_DISPOSITION_INFO).cast(),
            std::mem::size_of::<FILE_DISPOSITION_INFO>() as u32,
        )
    }
    .map_err(io::Error::other)
}

#[cfg(windows)]
fn rename_by_handle(file: &File, destination: &Path) -> io::Result<()> {
    let name: Vec<u16> = destination.as_os_str().encode_wide().collect();
    let bytes = std::mem::size_of_val(name.as_slice());
    let size = std::mem::size_of::<FILE_RENAME_INFO>() + bytes;
    // La estructura termina en un array flexible; el buffer conserva su alineación.
    let mut storage = vec![0usize; size.div_ceil(std::mem::size_of::<usize>())];
    let info = storage.as_mut_ptr().cast::<FILE_RENAME_INFO>();
    unsafe {
        (*info).Anonymous.ReplaceIfExists = 1;
        (*info).RootDirectory = HANDLE::default();
        (*info).FileNameLength = bytes.try_into().map_err(io::Error::other)?;
        std::ptr::copy_nonoverlapping(
            name.as_ptr(),
            std::ptr::addr_of_mut!((*info).FileName).cast::<u16>(),
            name.len(),
        );
        SetFileInformationByHandle(
            HANDLE(file.as_raw_handle()),
            FileRenameInfo,
            info.cast(),
            size.try_into().map_err(io::Error::other)?,
        )
    }
    .map_err(io::Error::other)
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
    let parents = parent_guard(path)?;
    refuse_reparse(path)?;
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let (tmp, mut file) = loop {
        let tmp = dir.join(format!(".monselect-{}.tmp", random_name()?));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(windows)]
        options.access_mode(DELETE.0 | GENERIC_WRITE.0);
        no_follow(&mut options);
        match options.open(&tmp) {
            Ok(file) => break (tmp, file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let result = (|| {
        check_open_file(&file, &tmp, &parents)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        refuse_reparse(path)?;
        #[cfg(windows)]
        {
            check_open_file(&file, &tmp, &parents)?;
            let name = path.file_name().ok_or_else(|| refused(path))?;
            rename_by_handle(&file, &parents.final_path.join(name))
        }
        #[cfg(not(windows))]
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        #[cfg(windows)]
        delete_by_handle(&file)?;
        #[cfg(not(windows))]
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// Lee el original sin seguir enlaces antes de generar el backup.
pub fn read_for_backup(path: &Path) -> io::Result<Vec<u8>> {
    use io::Read;
    let parents = parent_guard(path)?;
    refuse_reparse(path)?;
    let mut options = OpenOptions::new();
    options.read(true);
    no_follow(&mut options);
    let mut file = options.open(path)?;
    check_open_file(&file, path, &parents)?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(bytes)
}

pub fn append_line(path: &Path, line: &str) -> io::Result<()> {
    let parents = parent_guard(path)?;
    refuse_reparse(path)?;
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    no_follow(&mut options);
    let mut file = options.open(path)?;
    check_open_file(&file, path, &parents)?;
    write!(file, "{line}\r\n")
}

pub fn backup_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".bak");
    PathBuf::from(name)
}

pub fn remove_file(path: &Path) -> io::Result<()> {
    let parents = parent_guard(path)?;
    refuse_reparse(path)?;
    #[cfg(windows)]
    {
        let mut options = OpenOptions::new();
        options.access_mode(DELETE.0 | FILE_READ_ATTRIBUTES.0);
        no_follow(&mut options);
        let file = options.open(path)?;
        check_open_file(&file, path, &parents)?;
        delete_by_handle(&file)
    }
    #[cfg(not(windows))]
    {
        let _ = parents;
        fs::remove_file(path)
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn final_path_check_refuses_a_handle_from_another_parent() {
        let dir = tempfile::tempdir().unwrap();
        let expected = dir.path().join("esperado").join("rules.yaml");
        let parents = parent_guard(&expected).unwrap();
        let other = dir.path().join("rules.yaml");
        fs::write(&other, b"intacto").unwrap();
        let file = File::open(&other).unwrap();
        assert_eq!(
            io::ErrorKind::PermissionDenied,
            check_open_file(&file, &expected, &parents)
                .unwrap_err()
                .kind()
        );
    }

    #[test]
    fn final_path_comparison_rejects_a_different_directory_or_file() {
        assert!(!final_paths_match(
            Path::new(r"C:\otro\rules.yaml"),
            Path::new(r"C:\MonSelect\rules.yaml")
        ));
        assert!(!final_paths_match(
            Path::new(r"C:\MonSelect\otro.yaml"),
            Path::new(r"C:\MonSelect\rules.yaml")
        ));
    }

    #[test]
    fn final_path_comparison_ignores_case_and_extended_path_prefix() {
        assert!(final_paths_match(
            Path::new(r"\\?\C:\MONSELECT\rules.yaml"),
            Path::new(r"c:\MonSelect\RULES.YAML")
        ));
        assert!(final_paths_match(
            Path::new(r"C:\MonSelect\rules.yaml"),
            Path::new(r"\\?\c:\monselect\rules.yaml")
        ));
        assert!(final_paths_match(
            Path::new(r"\\?\UNC\SERVIDOR\datos\rules.yaml"),
            Path::new(r"\\servidor\DATOS\rules.yaml")
        ));
    }
}

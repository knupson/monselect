use monselect_core::{
    rules::{self as yaml_store, RuleSet},
    safe_file,
};
use std::fs;

#[test]
fn atomic_write_replaces_content_without_leaving_temporary_files() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("borderless.json");
    safe_file::atomic_write(&path, b"anterior").unwrap();
    safe_file::atomic_write(&path, b"nuevo").unwrap();
    assert_eq!(b"nuevo", fs::read(&path).unwrap().as_slice());
    assert_eq!(1, fs::read_dir(dir.path()).unwrap().count());
}

#[test]
fn failed_atomic_replace_removes_its_temporary_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("borderless.json");
    fs::create_dir(&path).unwrap();
    assert!(safe_file::atomic_write(&path, b"nuevo").is_err());
    assert!(path.is_dir());
    assert_eq!(1, fs::read_dir(dir.path()).unwrap().count());
}

#[test]
fn atomic_write_ignores_the_old_predictable_temporary_name() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("borderless.json");
    let old_tmp = dir.path().join("borderless.json.tmp");
    fs::write(&old_tmp, b"intacto").unwrap();
    safe_file::atomic_write(&path, b"nuevo").unwrap();
    assert_eq!(b"intacto", fs::read(old_tmp).unwrap().as_slice());
    assert_eq!(b"nuevo", fs::read(path).unwrap().as_slice());
    assert_eq!(2, fs::read_dir(dir.path()).unwrap().count());
}

#[cfg(windows)]
fn symlink_file(original: &std::path::Path, link: &std::path::Path) -> bool {
    if let Err(e) = std::os::windows::fs::symlink_file(original, link) {
        eprintln!("Se omite la prueba: no se pudo crear el enlace simbólico: {e}");
        return false;
    }
    true
}

#[cfg(windows)]
#[test]
fn atomic_write_refuses_a_symlink_target() {
    let dir = tempfile::tempdir().unwrap();
    let original = dir.path().join("original");
    let link = dir.path().join("borderless.json");
    fs::write(&original, b"intacto").unwrap();
    if !symlink_file(&original, &link) {
        return;
    }
    assert_eq!(
        std::io::ErrorKind::PermissionDenied,
        safe_file::atomic_write(&link, b"nuevo").unwrap_err().kind()
    );
    assert_eq!(b"intacto", fs::read(&original).unwrap().as_slice());
    assert_eq!(2, fs::read_dir(dir.path()).unwrap().count());
}

#[cfg(windows)]
#[test]
fn rules_save_refuses_a_symlink_backup() {
    let dir = tempfile::tempdir().unwrap();
    let original = dir.path().join("original");
    let path = dir.path().join("rules.yaml");
    fs::write(&original, b"intacto").unwrap();
    yaml_store::save(&path, &RuleSet::default()).unwrap();
    let before = fs::read(&path).unwrap();
    if !symlink_file(&original, &safe_file::backup_path(&path)) {
        return;
    }
    assert!(yaml_store::save(&path, &RuleSet::default()).is_err());
    assert_eq!(before, fs::read(path).unwrap());
    assert_eq!(b"intacto", fs::read(original).unwrap().as_slice());
}

#[cfg(windows)]
#[test]
fn atomic_write_refuses_a_symlink_directory() {
    let dir = tempfile::tempdir().unwrap();
    let original = dir.path().join("original");
    fs::create_dir(&original).unwrap();
    let link = dir.path().join("enlace");
    if let Err(e) = std::os::windows::fs::symlink_dir(&original, &link) {
        eprintln!("Se omite la prueba: no se pudo crear el enlace simbólico: {e}");
        return;
    }
    assert!(safe_file::atomic_write(&link.join("borderless.json"), b"nuevo").is_err());
    assert_eq!(0, fs::read_dir(original).unwrap().count());
}

#[test]
fn atomic_write_replaces_a_hardlink_without_modifying_its_destination() {
    let dir = tempfile::tempdir().unwrap();
    let original = dir.path().join("original");
    let link = dir.path().join("borderless.json");
    fs::write(&original, b"intacto").unwrap();
    fs::hard_link(&original, &link).unwrap();
    safe_file::atomic_write(&link, b"nuevo").unwrap();
    assert_eq!(b"intacto", fs::read(original).unwrap().as_slice());
    assert_eq!(b"nuevo", fs::read(link).unwrap().as_slice());
}

#[test]
fn remove_file_deletes_a_normal_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("normal.log");
    fs::write(&path, b"contenido").unwrap();
    safe_file::remove_file(&path).unwrap();
    assert!(!path.exists());
    assert_eq!(0, fs::read_dir(dir.path()).unwrap().count());
}

#[cfg(windows)]
#[test]
fn remove_file_refuses_a_symlink() {
    let dir = tempfile::tempdir().unwrap();
    let original = dir.path().join("original");
    let link = dir.path().join("enlace.log");
    fs::write(&original, b"intacto").unwrap();
    if !symlink_file(&original, &link) {
        return;
    }
    assert_eq!(
        std::io::ErrorKind::PermissionDenied,
        safe_file::remove_file(&link).unwrap_err().kind()
    );
    assert_eq!(b"intacto", fs::read(original).unwrap().as_slice());
    assert!(fs::symlink_metadata(link).unwrap().file_type().is_symlink());
}

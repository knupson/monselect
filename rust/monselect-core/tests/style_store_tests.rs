use crate::support::*;

#[test]
fn remembers_and_returns_an_original_style() {
    let d = tempdir().unwrap();
    let mut s = StyleStore::new(d.path().join("borderless.json"));
    s.remember(record());
    assert!(s.get(1234).is_some());
    assert_eq!(0x00cf0000, s.get(1234).unwrap().original_style);
}

#[test]
fn forget_returns_the_record_and_removes_it() {
    let d = tempdir().unwrap();
    let mut s = StyleStore::new(d.path().join("borderless.json"));
    s.remember(record());
    let removed = s.forget(1234);
    assert!(removed.is_some());
    assert_eq!(0x00cf0000, removed.unwrap().original_style);
    assert!(s.get(1234).is_none());
}

#[test]
fn forgetting_an_unknown_handle_returns_null() {
    let d = tempdir().unwrap();
    assert!(
        StyleStore::new(d.path().join("borderless.json"))
            .forget(999)
            .is_none()
    );
}

#[test]
fn remembering_the_same_handle_twice_keeps_the_first_style() {
    let d = tempdir().unwrap();
    let mut s = StyleStore::new(d.path().join("borderless.json"));
    s.remember(record());
    s.remember(BorderlessRecord {
        original_style: 0x000f0000,
        ..record()
    });
    assert_eq!(0x00cf0000, s.get(1234).unwrap().original_style);
}

#[test]
fn survives_a_save_and_reload() {
    let d = tempdir().unwrap();
    let path = d.path().join("borderless.json");
    let mut first = StyleStore::new(&path);
    first.remember(record());
    first.save();
    let mut second = StyleStore::new(&path);
    second.load().unwrap();
    assert!(second.get(1234).is_some());
    let r = second.get(1234).unwrap();
    assert_eq!(23340, r.process_id);
    assert_eq!(638000000000, r.process_start_ticks);
}

#[test]
fn loading_a_missing_file_yields_an_empty_store() {
    let d = tempdir().unwrap();
    let mut s = StyleStore::new(d.path().join("borderless.json"));
    s.load().unwrap();
    assert!(s.all().is_empty());
}

#[test]
fn loading_a_corrupt_file_yields_an_empty_store_instead_of_throwing() {
    let d = tempdir().unwrap();
    let path = d.path().join("borderless.json");
    std::fs::write(&path, "{ esto no es json").unwrap();
    let mut s = StyleStore::new(&path);
    s.load().unwrap();
    assert!(s.all().is_empty());
}

#[test]
fn saving_when_directory_cannot_be_created_does_not_throw() {
    let d = tempdir().unwrap();
    let blocker = d.path().join("blocker.txt");
    std::fs::write(&blocker, "x").unwrap();
    let mut s = StyleStore::new(blocker.join("subdir/store.json"));
    s.remember(record());
    s.save();
    assert!(s.get(1234).is_some());
    assert_eq!(0x00cf0000, s.get(1234).unwrap().original_style);
}

#[test]
fn no_temporary_file_is_left_behind_after_successful_save() {
    let d = tempdir().unwrap();
    let path = d.path().join("borderless.json");
    let mut s = StyleStore::new(&path);
    s.remember(record());
    s.save();
    assert!(path.exists());
    assert!(!d.path().join("borderless.json.tmp").exists());
    let files = std::fs::read_dir(d.path()).unwrap().collect::<Vec<_>>();
    assert_eq!(1, files.len());
    assert_eq!(
        path.file_name().unwrap(),
        files[0].as_ref().unwrap().file_name()
    );
}

fn record() -> BorderlessRecord {
    BorderlessRecord {
        handle: 1234,
        process_id: 23340,
        process_start_ticks: 638000000000,
        original_style: 0x00cf0000,
    }
}

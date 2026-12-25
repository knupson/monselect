use crate::support::*;

#[test]
fn the_stable_key_survives_a_change_of_adapter_instance() {
    assert_eq!(stable_key_of(Some(BEFORE)), stable_key_of(Some(AFTER)));
}

#[test]
fn the_stable_key_is_not_null_for_a_well_formed_path() {
    assert!(stable_key_of(Some(BEFORE)).is_some());
}

#[test]
fn two_identical_panels_on_different_ports_have_different_keys() {
    assert_ne!(
        stable_key_of(Some(r"\\?\DISPLAY#RDG3150#1&aaaa&0&UID256#{guid}")),
        stable_key_of(Some(r"\\?\DISPLAY#RDG3150#1&aaaa&0&UID260#{guid}"))
    );
}

#[test]
fn different_panels_on_the_same_port_have_different_keys() {
    assert_ne!(
        stable_key_of(Some(r"\\?\DISPLAY#GSM57EE#1&aaaa&0&UID264#{guid}")),
        stable_key_of(Some(r"\\?\DISPLAY#BNQ7820#1&aaaa&0&UID264#{guid}"))
    );
}

#[test]
fn the_key_ignores_case_like_the_rest_of_the_path_comparisons() {
    assert_eq!(
        stable_key_of(Some(BEFORE)),
        stable_key_of(Some(&BEFORE.to_uppercase()))
    );
}

#[test]
fn an_unparseable_path_has_no_stable_key() {
    for p in [
        None,
        Some(""),
        Some("   "),
        Some(r"\\?\DISPLAY#RDG3150#7&25cebdba&0#{guid}"),
        Some(r"\\?\DISPLAY#UID256"),
        Some("display3"),
    ] {
        assert!(stable_key_of(p).is_none());
    }
}

#[test]
fn a_uid_that_is_not_a_number_is_not_a_uid() {
    assert!(stable_key_of(Some(r"\\?\DISPLAY#RDG3150#7&aaaa&0&UIDxyz#{guid}")).is_none());
}

const BEFORE: &str =
    r"\\?\DISPLAY#RDG3150#7&25cebdba&0&UID256#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}";
const AFTER: &str =
    r"\\?\DISPLAY#RDG3150#7&14843091&0&UID256#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}";

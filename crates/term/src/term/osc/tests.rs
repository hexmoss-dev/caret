use super::*;

#[test]
fn base64_decodes_with_and_without_padding() {
    assert_eq!(base64(b"aGVsbG8=").as_deref(), Some(&b"hello"[..]));
    assert_eq!(base64(b"aGVsbG8").as_deref(), Some(&b"hello"[..]));
    assert_eq!(base64(b"aGk*").as_deref(), None);
}

#[test]
fn containers_with_names_that_read_as_options_are_ignored() {
    assert!(container_name("fedora-toolbox-44"));
    assert!(!container_name("--rm"));
    assert!(!container_name(""));
    assert!(!container_name("a b"));
    assert!(container_name(&"a".repeat(128)));
    assert!(!container_name(&"a".repeat(129)));
}

#[test]
fn directories_are_read_from_local_addresses() {
    assert_eq!(
        directory("file:///home/me/My%20Files"),
        Some(PathBuf::from("/home/me/My Files"))
    );
    assert_eq!(directory("file://elsewhere.example/tmp"), None);
    assert_eq!(directory("file:///bad%2"), None);
}

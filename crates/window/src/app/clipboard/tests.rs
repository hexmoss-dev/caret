use super::*;

#[test]
fn dropped_files_become_their_quoted_paths() {
    let list = b"# from a file manager\r\nfile:///home/me/My%20Notes.txt\r\n\
        file://host/tmp/plain\r\nhttps://example.org/a\r\n";
    assert_eq!(
        paths(list),
        b"'/home/me/My Notes.txt' /tmp/plain https://example.org/a"
    );
    assert_eq!(unescaped(b"100%25 %zz%4"), b"100% %zz%4");
}

use super::*;

#[test]
fn a_shell_comes_from_its_path() {
    for (path, shell) in [
        ("/bin/bash", Shell::Bash),
        ("/usr/bin/zsh", Shell::Zsh),
        ("/usr/bin/fish", Shell::Fish),
        ("elvish", Shell::Elvish),
        ("/usr/bin/nushell", Shell::Nushell),
    ] {
        let name = PathBuf::from(path);
        let name = name.file_name().and_then(|name| name.to_str());
        assert_eq!(Shell::from_str(name.unwrap(), true), Ok(shell));
    }
}

#[test]
fn every_shell_has_a_script_that_names_caret() {
    for shell in [
        Shell::Bash,
        Shell::Zsh,
        Shell::Fish,
        Shell::Elvish,
        Shell::Nushell,
    ] {
        let script = String::from_utf8(shell.script().unwrap()).unwrap();
        assert!(script.contains("caret"), "{}", shell.name());
    }
}

use super::*;

#[test]
fn the_state_reads_back_as_it_was_written() {
    let state = WindowState {
        size: Some((900, 640)),
        maximized: true,
    };
    assert_eq!(WindowState::parse(&state.document().to_string()), state);
    assert_eq!(
        WindowState::parse("size = [0, 10]\n"),
        WindowState::default()
    );
    assert_eq!(WindowState::parse("not toml ["), WindowState::default());
}

#[test]
fn state_load_rejects_fifo_and_oversized_and_save_survives_pid_collision_dir() {
    let dir = std::env::temp_dir().join(format!(
        "caret-state-bounds-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system time")
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).expect("create test dir");

    let oversized = dir.join("oversized.toml");
    let mut body = String::from("maximized = true\nsize = [900, 640]\n");
    while body.len() <= 64 * 1024 {
        body.push_str("# padding line to exceed window state size limit\n");
    }
    std::fs::write(&oversized, body).expect("write oversized state");
    assert_eq!(
        WindowState::load_at(&oversized),
        WindowState::default(),
        "oversized window.toml must fall back to default"
    );

    let state_path = dir.join("window.toml");
    std::fs::create_dir(state_path.with_extension(format!("toml.{}.new", std::process::id())))
        .expect("create pid collision dir");
    let saved = WindowState {
        size: Some((1024, 720)),
        maximized: true,
    };
    saved.save_at(&state_path);
    assert_eq!(
        WindowState::load_at(&state_path),
        saved,
        "WindowState::save must write via a unique sibling temp file"
    );
    let leftover_temps: Vec<_> = std::fs::read_dir(&dir)
        .expect("read test dir")
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_str()
                .is_some_and(|name| name.starts_with(".caret-tmp."))
        })
        .collect();
    assert!(
        leftover_temps.is_empty(),
        "atomic state save must not leave temporary files behind"
    );

    #[cfg(unix)]
    {
        use std::process::Command;

        let fifo = dir.join("pipe.toml");
        let status = Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .expect("run mkfifo");
        assert!(status.success());

        let fifo_clone = fifo.clone();
        let loaded = crate::config::tests::run_without_blocking(&fifo, move || {
            WindowState::load_at(&fifo_clone)
        });
        assert_eq!(
            loaded,
            WindowState::default(),
            "FIFO window.toml must return default without blocking"
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}

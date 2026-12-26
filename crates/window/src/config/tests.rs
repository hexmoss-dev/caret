use super::files::{
    available_schemes_in, remove_in_at, reset_settings_at, starter, write_in_at, write_preset,
};
use super::*;
use crate::shortcuts;

fn parse(text: &str) -> Config {
    Config::parse(Path::new("config.toml"), text, None)
}

fn family_and_size(choice: FontChoice) -> (Option<String>, f32) {
    (choice.family, choice.points)
}

#[test]
fn the_pane_line_takes_a_width_it_can_fit_and_the_mark_can_go_without_colour() {
    let mut config = Config::default();
    assert_eq!(config.pane_line_width, 1);
    assert!(config.active_pane_color);
    let doc: toml_edit::DocumentMut =
        "pane-line-width = 3\nactive-pane-color = false\ntoo-thin = 0\n"
            .parse()
            .unwrap();
    config
        .set("pane-line-width", &doc["pane-line-width"])
        .unwrap();
    config
        .set("active-pane-color", &doc["active-pane-color"])
        .unwrap();
    assert_eq!(config.pane_line_width, 3);
    assert!(!config.active_pane_color);
    assert!(config.set("pane-line-width", &doc["too-thin"]).is_err());
    assert_eq!(config.pane_line_width, 3);
}

#[test]
fn the_wheel_follows_the_pointer_unless_told_not_to() {
    assert!(Config::default().scroll_under_pointer);
    assert!(!parse("scroll-under-pointer = false").scroll_under_pointer);
}

#[test]
fn the_scroll_speed_is_a_number_within_reason() {
    assert!((Config::default().scroll_speed - 1.0).abs() < f64::EPSILON);
    assert!((parse("scroll-speed = 2.5").scroll_speed - 2.5).abs() < f64::EPSILON);
    assert!((parse("scroll-speed = 2").scroll_speed - 2.0).abs() < f64::EPSILON);
    assert!((parse("scroll-speed = 0").scroll_speed - 1.0).abs() < f64::EPSILON);
    assert!((parse("scroll-speed = 11").scroll_speed - 1.0).abs() < f64::EPSILON);
}

#[test]
fn scroll_bars_show_on_hover_unless_asked_otherwise() {
    assert_eq!(Config::default().scroll_bars, ScrollBars::Hover);
    assert_eq!(
        parse("scroll-bars = \"visible\"").scroll_bars,
        ScrollBars::Visible
    );
    assert_eq!(
        parse("scroll-bars = \"hover\"").scroll_bars,
        ScrollBars::Hover
    );
    assert_eq!(
        parse("scroll-bars = \"sometimes\"").scroll_bars,
        ScrollBars::Hover
    );
    assert_eq!(
        parse("scroll-bars = \"hidden\"").scroll_bars,
        ScrollBars::Hidden
    );
}

#[test]
fn settings_of_earlier_versions_are_read_and_change_nothing() {
    assert_eq!(
        parse("server-side-decorations = false\ntab-previews = true\n"),
        Config::default()
    );
}

#[test]
fn smooth_scrolling_is_off_unless_asked_for() {
    assert!(!Config::default().smooth_scroll);
    assert!(parse("smooth-scroll = true").smooth_scroll);
}

#[test]
fn settings_are_read_and_the_rest_keep_their_defaults() {
    let config = parse(
        "# mine\nfont = \"Adwaita Mono 13\"\ncolor-scheme = \"light\"\n\
         close-detaches = true\nscrollback-lines = 500\nopacity = 0.5\n",
    );
    assert_eq!(
        family_and_size(config.font_for(Some("Monospace 10"))),
        (Some("Adwaita Mono".into()), 13.0)
    );
    assert_eq!(config.color_scheme, ColorScheme::Light);
    assert!(config.close_detaches && config.title_bar);
    assert_eq!(config.scrollback_lines, 500);
    assert!((config.opacity - 0.5).abs() < f32::EPSILON);
    assert!((parse("opacity = 0").opacity).abs() < f32::EPSILON);
}

#[test]
fn a_wrong_value_or_file_keeps_the_defaults() {
    let config = parse("title-bar = \"no\"\ncursor-shape = \"star\"\nopacity = 1.5\nunknown = 1\n");
    assert_eq!(config, Config::default());
    let broken = parse("font = ");
    assert!(broken.unreadable.is_some());
    assert_eq!(
        Config {
            unreadable: None,
            ..broken
        },
        Config::default()
    );
}

#[test]
fn a_file_that_cannot_be_read_says_where_and_changes_nothing_in_an_open_window() {
    let open = Config {
        found: true,
        ..parse("font = \"Mono 11\"\n")
    };
    let broken = Config {
        found: true,
        ..parse("opacity = 0.5\nopacity = 0.6\n")
    };
    let why = broken.unreadable.clone().unwrap_or_default();
    assert!(why.starts_with("line 2: "), "{why}");
    let kept = open.reloaded(broken);
    assert_eq!(kept.font.as_deref(), Some("Mono"));
    assert_eq!(kept.unreadable.as_deref(), Some(why.as_str()));

    let fixed = Config {
        found: true,
        ..parse("font = \"Sans 9\"\n")
    };
    assert_eq!(kept.reloaded(fixed.clone()), fixed);
}

#[test]
fn a_file_gone_for_a_moment_changes_nothing_in_an_open_window() {
    let open = Config {
        found: true,
        ..parse("font = \"Mono 11\"\n")
    };
    assert_eq!(open.reloaded(Config::default()), open);
    assert_eq!(
        Config::default().reloaded(Config::default()),
        Config::default()
    );
}

#[test]
fn a_font_names_a_family_a_size_or_both() {
    assert_eq!(
        font("Source Code Pro 12.5"),
        (Some("Source Code Pro".into()), Some(12.5))
    );
    assert_eq!(font("Monaco"), (Some("Monaco".into()), None));
    assert_eq!(font("14"), (None, Some(14.0)));
    assert_eq!(font(""), (None, None));
}

#[test]
fn a_profile_s_settings_go_over_the_rest() {
    let text = "font = \"Adwaita Mono 13\"\nopacity = 0.5\n\
        [profiles.work]\nfont = \"Fira Code 10\"\nkeys = { copy = \"Ctrl+Insert\" }\n\
        [profiles.home]\ncustom-command = \"fish\"\n";
    let base = parse(text);
    assert_eq!(base.profiles, ["work", "home"]);
    assert_eq!(base.font.as_deref(), Some("Adwaita Mono"));
    assert!(base.keys.is_empty());
    let work = Config::parse(Path::new("config.toml"), text, Some("work"));
    assert_eq!(work.font.as_deref(), Some("Fira Code"));
    assert!((work.opacity - 0.5).abs() < f32::EPSILON);
    assert_eq!(work.keys[&Action::Copy].len(), 1);
    let missing = Config::parse(Path::new("config.toml"), text, Some("away"));
    assert_eq!(missing, base);
}

#[test]
fn font_features_are_a_list_and_one_wrong_one_spoils_it() {
    let config = parse("font-features = \"zero, ss01 ,calt=0\"");
    let tags: Vec<_> = config
        .font_features
        .iter()
        .map(|feature| (feature.tag.to_string(), feature.value))
        .collect();
    assert_eq!(
        tags,
        [("zero".into(), 1), ("ss01".into(), 1), ("calt".into(), 0)]
    );
    assert_eq!(parse("font-features = \"zero, =\""), Config::default());
    assert_eq!(parse("font-features = \"\""), Config::default());
}

#[test]
fn what_the_settings_leave_out_of_the_font_comes_from_the_desktop() {
    let sized = parse("font = \"14\"");
    assert_eq!(
        family_and_size(sized.font_for(Some("Adwaita Mono 10"))),
        (Some("Adwaita Mono".into()), 14.0)
    );
    assert_eq!(
        family_and_size(Config::default().font_for(None)),
        (None, POINTS)
    );
}

#[test]
fn keys_bind_actions_to_one_key_a_list_or_none() {
    let config = parse(
        "[keys]\ncopy = \"Ctrl+Insert\"\npaste = [\"Shift+Insert\", \"Ctrl+Shift+V\"]\n\
         fullscreen = []\nfly = \"F1\"\nzoom-in = \"Ctrl+Nothing\"\n",
    );
    assert_eq!(config.keys[&Action::Copy].len(), 1);
    assert_eq!(config.keys[&Action::Paste].len(), 2);
    assert_eq!(config.keys[&Action::Fullscreen].len(), 0);
    assert!(!config.keys.contains_key(&Action::ZoomIn));
}

#[test]
fn valid_presets_are_taken_by_file_name_and_a_saved_one_reads_back() {
    let directory = std::env::temp_dir().join(format!("caret-presets-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let write = |name: &str, text: &str| std::fs::write(directory.join(name), text).unwrap();
    write("two.toml", "layout = \"a | b\"\n");
    write("wrong.toml", "layout = \"a\"\n");
    write("broken.toml", "layout = \"a | b\"\nlayout = \"c | d\"\n");
    write("one.toml", "layout = \"a / b\"\n");
    write(".hidden.toml", "layout = \"a / b\"\n");
    write("notes.txt", "layout = \"a / b\"\n");
    let read = || {
        let mut config = Config::default();
        config.read_presets(&directory);
        config
    };
    let names = |config: &Config| {
        config
            .presets
            .iter()
            .map(|preset| preset.name.clone())
            .collect::<Vec<_>>()
    };
    let config = read();
    assert_eq!(names(&config), ["one", "two"]);
    assert_eq!(config.wrong_presets[0].0, "broken");
    assert!(config.wrong_presets[0].1.starts_with("line 2: "));
    assert_eq!(config.wrong_presets[1].0, "wrong");

    let panes = [
        SavedPane {
            name: "pane1".to_owned(),
            command: Some("top".to_owned()),
            directory: None,
            keep: false,
        },
        SavedPane {
            name: "pane2".to_owned(),
            command: None,
            directory: Some("/tmp".to_owned()),
            keep: true,
        },
    ];
    let layout = "pane1 60% | pane2 40%";
    assert!(write_preset(&directory, "my layout", layout, &panes));
    assert!(!write_preset(&directory, "my layout", "a | b", &[]));
    let config = read();
    assert_eq!(names(&config), ["my layout", "one", "two"]);
    assert_eq!(config.presets[0].kept().name, "pane2");
    assert_eq!(config.presets[0].shape.panes()[0].command, ["top"]);
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn read_preset_reports_typed_io_toml_and_preset_errors() {
    let directory = std::env::temp_dir().join(format!(
        "caret-preset-errors-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&directory).unwrap();

    let missing = directory.join("missing.toml");
    assert!(matches!(
        read_preset("missing", &missing),
        Err(PresetLoadError::Read(_))
    ));

    let bad_toml = directory.join("bad-toml.toml");
    std::fs::write(&bad_toml, "layout = ").unwrap();
    assert!(matches!(
        read_preset("bad-toml", &bad_toml),
        Err(PresetLoadError::Toml(message)) if message.starts_with("line 1: ")
    ));

    let single_pane = directory.join("single.toml");
    std::fs::write(&single_pane, "layout = \"only\"\n").unwrap();
    assert!(matches!(
        read_preset("single", &single_pane),
        Err(PresetLoadError::Preset(PresetError::SinglePane))
    ));

    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn a_preset_s_name_has_to_make_a_file_name() {
    assert!(valid_preset_name("my layout"));
    assert!(!valid_preset_name(""));
    assert!(!valid_preset_name(".dev"));
    assert!(!valid_preset_name("../dev"));
    assert!(!valid_preset_name("a/b"));
}

#[test]
fn presets_follow_their_files_while_config_toml_cannot_be_read() {
    let open = Config {
        found: true,
        ..parse("font = \"Mono 11\"\n")
    };
    let directory = std::env::temp_dir().join(format!("caret-kept-presets-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(directory.join("dev.toml"), "layout = \"a | b\"\n").unwrap();
    let mut broken = Config {
        found: true,
        ..parse("font = ")
    };
    broken.read_presets(&directory);
    let kept = open.reloaded(broken);
    assert_eq!(kept.font.as_deref(), Some("Mono"));
    assert_eq!(kept.presets[0].name, "dev");
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn the_custom_command_splits_like_a_shell_line() {
    let config = Config {
        custom_command: "tmux new -s 'my work'".into(),
        ..Config::default()
    };
    assert_eq!(config.argv(), ["tmux", "new", "-s", "my work"]);
    assert_eq!(Config::default().argv().len(), 0);
    let unsplit = Config {
        custom_command: "echo 'open".into(),
        ..Config::default()
    };
    assert_eq!(unsplit.argv(), ["echo 'open"]);
}

#[test]
fn the_starter_file_holds_every_setting_at_its_default() {
    let uncommented = starter()
        .lines()
        .filter_map(|line| line.strip_prefix('#'))
        .filter(|line| line.starts_with(|c: char| c.is_ascii_lowercase() || c == '['))
        .collect::<Vec<_>>()
        .join("\n");
    let config = parse(&uncommented);
    assert_eq!(
        Config {
            keys: HashMap::new(),
            ..config.clone()
        },
        Config::default()
    );
    assert_eq!(config.keys.len(), shortcuts::defaults().count());
}

#[test]
fn font_and_feature_formatting_round_trips() {
    assert_eq!(
        format_font(Some("DejaVu Sans Mono"), Some(12.0)),
        "DejaVu Sans Mono 12"
    );
    assert_eq!(
        format_font(Some("DejaVu Sans Mono"), Some(12.5)),
        "DejaVu Sans Mono 12.5"
    );
    assert_eq!(
        format_font(Some("DejaVu Sans Mono"), None),
        "DejaVu Sans Mono"
    );
    assert_eq!(format_font(None, Some(14.0)), "14");
    assert_eq!(format_font(None, None), "");

    let parsed = parse_features("zero, ss01, calt=0").expect("valid features");
    assert_eq!(format_features(&parsed), "zero, ss01, calt=0");
    assert!(parse_features("zero, =").is_none());
}

#[test]
fn write_remove_and_reset_settings_handle_global_profiles_and_errors() {
    let dir = std::env::temp_dir().join(format!(
        "caret-config-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let path = dir.join("config.toml");

    assert!(write_in_at(&path, None, "opacity", 0.85));
    assert!(write_in_at(&path, None, "ligatures", false));
    assert!(write_in_at(
        &path,
        Some("work"),
        "font",
        "DejaVu Sans Mono 13"
    ));
    assert!(write_in_at(&path, Some("other"), "audible-bell", false));

    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("opacity = 0.85\n"), "clean float: {text}");
    let parsed_work = Config::parse(&path, &text, Some("work"));
    assert!((parsed_work.opacity - 0.85).abs() < 1e-6);
    assert!(!parsed_work.ligatures);
    assert_eq!(parsed_work.font.as_deref(), Some("DejaVu Sans Mono"));
    assert_eq!(parsed_work.font_size, Some(13.0));

    // Removing a profile key leaves global settings intact.
    assert!(remove_in_at(&path, Some("work"), "font"));
    let text = std::fs::read_to_string(&path).unwrap();
    let parsed_work = Config::parse(&path, &text, Some("work"));
    assert_eq!(parsed_work.font, None);
    assert!(!parsed_work.ligatures);

    // Resetting a profile clears only that profile, keeping global and sibling profiles.
    assert!(write_in_at(&path, Some("work"), "smooth-scroll", true));
    assert!(reset_settings_at(&path, Some("work")));
    let text = std::fs::read_to_string(&path).unwrap();
    let parsed_work = Config::parse(&path, &text, Some("work"));
    assert!(!parsed_work.smooth_scroll);
    assert!(!parsed_work.ligatures);
    let parsed_other = Config::parse(&path, &text, Some("other"));
    assert!(!parsed_other.audible_bell);

    // Resetting global clears top-level settings while preserving profiles and [keys].
    let mut with_keys = text;
    with_keys.push_str("\n[keys]\ncopy = \"Ctrl+Shift+C\"\n");
    std::fs::write(&path, with_keys).unwrap();
    assert!(reset_settings_at(&path, None));
    let text = std::fs::read_to_string(&path).unwrap();
    let parsed_global = Config::parse(&path, &text, None);
    assert!(parsed_global.ligatures);
    assert!(parsed_global.keys.contains_key(&Action::Copy));
    let parsed_other = Config::parse(&path, &text, Some("other"));
    assert!(!parsed_other.audible_bell);

    // Non-table `profiles` or `profiles.<name>` returns false without corrupting the file.
    std::fs::write(&path, "profiles = \"broken\"\n").unwrap();
    assert!(!write_in_at(&path, Some("work"), "ligatures", false));
    assert!(!remove_in_at(&path, Some("work"), "ligatures"));
    assert!(!reset_settings_at(&path, Some("work")));
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "profiles = \"broken\"\n"
    );

    std::fs::write(&path, "[profiles]\nwork = \"broken\"\n").unwrap();
    assert!(!write_in_at(&path, Some("work"), "ligatures", false));
    assert!(!remove_in_at(&path, Some("work"), "ligatures"));
    assert!(!reset_settings_at(&path, Some("work")));
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "[profiles]\nwork = \"broken\"\n"
    );

    // Scheme discovery returns built-in "caret" plus sorted valid `.toml` files.
    let schemes = dir.join("schemes");
    std::fs::create_dir_all(&schemes).unwrap();
    std::fs::write(schemes.join("nord.toml"), "").unwrap();
    std::fs::write(schemes.join("amber.toml"), "").unwrap();
    std::fs::write(schemes.join("caret.toml"), "").unwrap();
    std::fs::write(schemes.join(".hidden.toml"), "").unwrap();
    std::fs::write(schemes.join("notes.txt"), "").unwrap();
    assert_eq!(
        available_schemes_in(&schemes),
        vec!["caret".to_owned(), "amber".to_owned(), "nord".to_owned()]
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
pub(crate) fn run_without_blocking<T: Send + 'static>(
    fifo: &Path,
    action: impl FnOnce() -> T + Send + 'static,
) -> T {
    use std::{sync::mpsc, thread, time::Duration};

    let (tx, rx) = mpsc::channel();
    let handle = thread::spawn(move || {
        let _ = tx.send(action());
    });
    if let Ok(value) = rx.recv_timeout(Duration::from_millis(500)) {
        handle.join().expect("reader thread joined");
        value
    } else {
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            let _ = std::fs::OpenOptions::new()
                .write(true)
                .custom_flags(libc::O_NONBLOCK)
                .open(fifo);
        }
        let _ = handle.join();
        panic!("operation blocked on FIFO {}", fifo.display());
    }
}

fn padded_toml(prefix: &str, min_bytes: usize) -> String {
    let mut text = String::with_capacity(min_bytes + 64);
    text.push_str(prefix);
    if !text.ends_with('\n') {
        text.push('\n');
    }
    while text.len() <= min_bytes {
        text.push_str("# padding line to exceed configured size limit\n");
    }
    text
}

#[test]
fn config_preset_and_edit_reject_fifo_and_oversized_and_survive_temp_dir_collision() {
    let dir = std::env::temp_dir().join(format!(
        "caret-config-bounds-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system time")
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).expect("create test dir");

    let oversized_config = dir.join("oversized.toml");
    std::fs::write(
        &oversized_config,
        padded_toml("ligatures = false\n", 1024 * 1024),
    )
    .expect("write oversized config");
    let loaded = Config::load_at(&oversized_config, None);
    assert!(
        loaded.unreadable.is_some(),
        "oversized config.toml must be rejected"
    );
    assert!(
        loaded.ligatures,
        "oversized config.toml must fall back to defaults"
    );
    assert!(
        !write_in_at(&oversized_config, None, "opacity", 0.5),
        "edit_at must refuse oversized config.toml"
    );

    let oversized_preset = dir.join("huge-preset.toml");
    std::fs::write(
        &oversized_preset,
        padded_toml("layout = \"a | b\"\n", 1024 * 1024),
    )
    .expect("write oversized preset");
    assert!(
        matches!(
            read_preset("huge", &oversized_preset),
            Err(PresetLoadError::Read(_))
        ),
        "oversized preset must be rejected"
    );

    // Preexisting `config.toml.new` directory must not break atomic edit_at saves.
    let config_path = dir.join("config.toml");
    std::fs::create_dir(dir.join("config.toml.new")).expect("create collision dir");
    assert!(
        write_in_at(&config_path, None, "ligatures", false),
        "edit_at must use a unique sibling temp file"
    );
    assert!(!Config::load_at(&config_path, None).ligatures);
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
        "atomic config save must not leave temporary files behind"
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

        let fifo_cfg = fifo.clone();
        let loaded_fifo = run_without_blocking(&fifo, move || Config::load_at(&fifo_cfg, None));
        assert!(
            loaded_fifo.unreadable.is_some(),
            "FIFO config.toml must be rejected without blocking"
        );

        let fifo_preset = fifo.clone();
        let preset_res = run_without_blocking(&fifo, move || read_preset("pipe", &fifo_preset));
        assert!(
            matches!(preset_res, Err(PresetLoadError::Read(_))),
            "FIFO preset must be rejected without blocking"
        );

        let fifo_edit = fifo.clone();
        let edited = run_without_blocking(&fifo, move || {
            write_in_at(&fifo_edit, None, "ligatures", false)
        });
        assert!(!edited, "edit_at must reject FIFO without blocking");
    }

    let _ = std::fs::remove_dir_all(&dir);
}

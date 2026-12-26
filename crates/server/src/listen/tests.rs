use std::io::Read;

use super::*;

#[test]
fn only_a_directory_it_makes_is_closed_to_others() {
    use std::os::unix::fs::PermissionsExt as _;
    let there = std::env::temp_dir().join(format!("caret-socket-{}", std::process::id()));
    fs::create_dir_all(&there).expect("a directory");
    fs::set_permissions(&there, fs::Permissions::from_mode(0o755)).expect("its mode");
    let mode = |path: &Path| {
        fs::metadata(path)
            .expect("the directory")
            .permissions()
            .mode()
            & 0o777
    };
    let kept = bind(&there.join("server")).expect("a socket");
    assert_eq!(mode(&there), 0o755);
    drop(kept);
    let made = there.join("made");
    let kept = bind(&made.join("server")).expect("a socket");
    assert_eq!(mode(&made), 0o700);
    drop(kept);
    fs::remove_dir_all(&there).expect("the directory");
}

#[test]
fn servers_starting_at_once_over_a_stale_socket_leave_one_listening() {
    let directory = std::env::temp_dir().join(format!("caret-bind-{}", std::process::id()));
    fs::create_dir_all(&directory).expect("a directory");
    let path = directory.join("server");
    let mut started = 0;
    for _ in 0..50 {
        drop(UnixListener::bind(&path).expect("a socket left behind"));
        let barrier = Arc::new(std::sync::Barrier::new(8));
        let starting: Vec<_> = (0..8)
            .map(|_| {
                let (path, barrier) = (path.clone(), barrier.clone());
                std::thread::spawn(move || {
                    barrier.wait();
                    bind(&path)
                })
            })
            .collect();
        let listening: Vec<UnixListener> = starting
            .into_iter()
            .filter_map(|thread| thread.join().expect("binding does not panic").ok())
            .collect();
        // None at times: a program another test is starting has a copy of the socket
        // just dropped until its exec, so that it still seems to listen.
        assert!(listening.len() <= 1, "{} listening", listening.len());
        started += listening.len();
        drop(listening);
        fs::remove_file(&path).expect("the socket");
    }
    assert!(started > 0);
    fs::remove_dir_all(&directory).expect("the directory");
}

#[test]
fn a_client_too_far_behind_is_hung_up_on() {
    let (ours, mut theirs) = UnixStream::pair().expect("a socket pair");
    let (outbox, queued) = Outbox::new(ours);
    outbox.send(vec![1; 16]);
    assert_eq!(queued.messages.try_recv().ok(), Some(vec![1; 16]));
    queued.written(16 + OVERHEAD);
    outbox.send(vec![0; BACKLOG]);
    assert!(queued.messages.try_recv().is_err());
    let mut byte = [0];
    assert_eq!(theirs.read(&mut byte).expect("the socket reads"), 0);
}

#[test]
fn bind_sets_0600_mode_and_refuses_lock_symlink() {
    use std::os::unix::fs::PermissionsExt as _;

    let directory = std::env::temp_dir().join(format!("caret-socket-perms-{}", std::process::id()));
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).expect("create temp dir");
    let socket_path = directory.join("server");
    let lock_path = socket_path.with_extension("lock");
    let listener = bind(&socket_path).expect("bind socket");

    let sock_mode = fs::metadata(&socket_path)
        .expect("socket metadata")
        .permissions()
        .mode()
        & 0o777;
    let lock_mode = fs::metadata(&lock_path)
        .expect("lock metadata")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(sock_mode, 0o600, "bound socket must have mode 0o600");
    assert_eq!(lock_mode, 0o600, "lock file must have mode 0o600");
    drop(listener);

    let victim = directory.join("victim");
    fs::write(&victim, "keep").expect("write victim");
    let link_socket = directory.join("linked");
    std::os::unix::fs::symlink(&victim, link_socket.with_extension("lock"))
        .expect("create lock symlink");
    assert!(
        bind(&link_socket).is_err(),
        "bind must refuse a symlink at the .lock path"
    );
    assert_eq!(
        fs::read_to_string(&victim).expect("read victim"),
        "keep",
        "bind must not truncate a symlink target"
    );
    fs::remove_dir_all(&directory).expect("clean temp dir");
}

#[test]
fn sandbox_detection_identifies_sandboxes_and_fails_closed() {
    let base = std::env::temp_dir().join(format!("caret-socket-proc-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let write_proc = |name: &str, status: &str, mountinfo: &str, cgroup: &str| {
        let dir = base.join(name);
        fs::create_dir_all(dir.join("root")).expect("create proc dir");
        fs::write(dir.join("status"), status).expect("write status");
        fs::write(dir.join("mountinfo"), mountinfo).expect("write mountinfo");
        fs::write(dir.join("cgroup"), cgroup).expect("write cgroup");
        dir
    };

    let host = write_proc(
        "host",
        "Name:\tcaret\nNSpid:\t1234\n",
        "22 1 0:20 / / rw - ext4 /dev/sda1 rw\n",
        "0::/user.slice/user-1000.slice/session-2.scope\n",
    );
    assert!(!is_sandboxed_at(&host, true));
    assert!(!is_sandboxed_at(&host, false));

    let child_ns = write_proc(
        "child-ns",
        "Name:\tsh\nNSpid:\t1234\t1\n",
        "22 1 0:20 / / rw - ext4 /dev/sda1 rw\n",
        "0::/user.slice/user-1000.slice/session-2.scope\n",
    );
    assert!(is_sandboxed_at(&child_ns, true));
    assert!(is_sandboxed_at(&child_ns, false));

    let flatpak_mount = write_proc(
        "flatpak-mount",
        "Name:\tapp\nNSpid:\t1234\n",
        "44 22 0:40 / /.flatpak-info ro - tmpfs tmpfs ro\n",
        "0::/user.slice/user-1000.slice/session-2.scope\n",
    );
    assert!(is_sandboxed_at(&flatpak_mount, true));

    let flatpak_cgroup = write_proc(
        "flatpak-cgroup",
        "Name:\tapp\nNSpid:\t1234\n",
        "22 1 0:20 / / rw - ext4 /dev/sda1 rw\n",
        "0::/user.slice/app-flatpak-org.example.App-1.scope\n",
    );
    assert!(is_sandboxed_at(&flatpak_cgroup, true));

    let snap_cgroup = write_proc(
        "snap-cgroup",
        "Name:\tapp\nNSpid:\t1234\n",
        "22 1 0:20 / / rw - ext4 /dev/sda1 rw\n",
        "0::/user.slice/snap.example.app.scope\n",
    );
    assert!(is_sandboxed_at(&snap_cgroup, true));

    let flatpak_file = write_proc(
        "flatpak-file",
        "Name:\tapp\nNSpid:\t1234\n",
        "22 1 0:20 / / rw - ext4 /dev/sda1 rw\n",
        "0::/user.slice/user-1000.slice/session-2.scope\n",
    );
    fs::write(flatpak_file.join("root/.flatpak-info"), "[Application]\n").expect("write info");
    assert!(is_sandboxed_at(&flatpak_file, true));

    assert!(is_sandboxed_at(&base.join("missing"), true));
    assert!(!is_sandboxed_at(&base.join("missing"), false));

    let large_mounts = "22 1 0:20 / /mnt/vol rw - ext4 /dev/sda1 rw\n".repeat(2_000);
    assert!(large_mounts.len() > 64 * 1024);
    let large_host = write_proc(
        "large-host",
        "Name:\tcaret\nNSpid:\t1234\n",
        &large_mounts,
        "0::/user.slice/user-1000.slice/session-2.scope\n",
    );
    assert!(!is_sandboxed_at(&large_host, true));

    let large_flatpak = write_proc(
        "large-flatpak",
        "Name:\tapp\nNSpid:\t1234\n",
        &format!("{large_mounts}44 22 0:40 / /.flatpak-info ro - tmpfs tmpfs ro\n"),
        "0::/user.slice/user-1000.slice/session-2.scope\n",
    );
    assert!(is_sandboxed_at(&large_flatpak, true));
    fs::remove_dir_all(&base).expect("clean proc fixtures");
}

#[test]
fn peer_allowed_gates_uid_and_sandboxed_peers() {
    assert!(peer_allowed(1000, false, 1000, 42, |_| false));
    assert!(!peer_allowed(1000, false, 1000, 42, |_| true));
    assert!(!peer_allowed(1000, false, 1000, 0, |_| false));
    assert!(!peer_allowed(1000, false, 1000, -1, |_| false));
    assert!(!peer_allowed(1000, false, 1001, 42, |_| false));
    assert!(peer_allowed(1000, true, 1000, 42, |_| true));
    assert!(!peer_allowed(1000, true, 1001, 42, |_| false));
}

#[test]
fn client_slot_caps_concurrency_and_slowloris_handshake_times_out() {
    let active = Arc::new(AtomicUsize::new(0));
    let mut held = Vec::new();
    for _ in 0..MAX_CLIENTS {
        held.push(ClientSlot::try_acquire(&active, MAX_CLIENTS).expect("slot within limit"));
    }
    assert!(
        ClientSlot::try_acquire(&active, MAX_CLIENTS).is_none(),
        "connection past MAX_CLIENTS must be refused"
    );
    drop(held);
    assert_eq!(active.load(Ordering::Acquire), 0);

    let (server_stream, _stalled_peer) = UnixStream::pair().expect("socket pair");
    let (tx, _rx) = mpsc::channel();
    let slot = ClientSlot::try_acquire(&active, MAX_CLIENTS).expect("acquire slot");
    let started = std::time::Instant::now();
    {
        let _slot = slot;
        serve_with_timeout(ClientId(1), server_stream, &tx, Duration::from_millis(50));
    }
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "stalled handshake must time out promptly"
    );
    assert_eq!(
        active.load(Ordering::Acquire),
        0,
        "client slot must be released after handshake timeout"
    );
}

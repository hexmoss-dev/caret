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

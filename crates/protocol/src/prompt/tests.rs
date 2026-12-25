use super::*;

/// The length of the calling process's turn, on a kernel that tells.
fn own_turn() -> Option<String> {
    turn_of(&std::fs::read_to_string("/proc/thread-self/sched").ok()?)
}

fn turn_of(sched: &str) -> Option<String> {
    let line = sched.lines().find(|line| line.starts_with("se.slice"))?;
    line.split_whitespace().last().map(str::to_owned)
}

#[test]
fn a_program_started_with_the_usual_turns_does_not_keep_quick_ones() {
    std::thread::spawn(|| {
        let before = own_turn();
        ask_for_quick_turns();
        let quick = own_turn();
        if before.is_none() || quick == before {
            // This kernel does not have them, or does not say.
            return;
        }
        let mut program = Command::new("cat");
        program.arg("/proc/self/sched");
        let output = start_with_usual_turns(&mut program)
            .output()
            .expect("cat starts");
        let told = String::from_utf8_lossy(&output.stdout);
        assert_ne!(turn_of(&told), quick);
        let unchanged = Command::new("cat").arg("/proc/self/sched").output();
        let told = String::from_utf8_lossy(&unchanged.expect("cat starts").stdout).into_owned();
        assert_eq!(turn_of(&told), quick, "one started plainly inherits them");
    })
    .join()
    .expect("the thread's checks hold");
}

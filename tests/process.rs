use sourceguard::analyzers::process::{Limits, Process, RunError, Runner};
use std::{path::Path, time::Duration};

fn run(
    program: &str,
    args: &[&str],
    seconds: u64,
    bytes: usize,
) -> Result<std::process::Output, RunError> {
    let cwd = tempfile::tempdir().unwrap();
    Process::new(Limits {
        timeout: Duration::from_secs(seconds),
        bytes,
    })
    .run(Path::new(program), args, cwd.path())
}

#[test]
fn process_limits_and_exit() {
    assert!(matches!(
        run("/bin/sleep", &["5"], 0, 20),
        Err(RunError::Timeout)
    ));
    assert!(matches!(
        run("/usr/bin/yes", &[], 2, 1024),
        Err(RunError::Limit)
    ));
    assert!(
        !run("/usr/bin/false", &[], 2, 1024)
            .or_else(|_| run("/bin/false", &[], 2, 1024))
            .unwrap()
            .status
            .success()
    );
    assert!(run("/missing", &[], 2, 1024).is_err());
}

#[test]
fn drains_saturated_streams_and_caps_stderr() {
    let python = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|p| p.join("python"))
        .find(|p| p.is_file())
        .unwrap();
    let args = [
        "-I",
        "-c",
        "import sys;sys.stderr.write('e'*200000);sys.stdout.write('o'*200000)",
    ];
    let out = run(python.to_str().unwrap(), &args, 5, 200000).unwrap();
    assert_eq!((out.stderr.len(), out.stdout.len()), (200000, 200000));
    assert!(matches!(
        run(python.to_str().unwrap(), &args, 5, 1000),
        Err(RunError::Limit)
    ));
}

#[test]
fn rejects_wrong_version() {
    use sourceguard::analyzers::{ToolError, Tools};
    struct Wrong;
    impl Runner for Wrong {
        fn run(&self, _: &Path, _: &[&str], _: &Path) -> Result<std::process::Output, RunError> {
            run("/bin/echo", &["Python 0.0"], 2, 100)
        }
    }
    assert!(matches!(
        Tools::discover(&Wrong),
        Err(ToolError::Version("Python"))
    ));
}

#[test]
fn cancel_kills_group_and_reaps_leader() {
    let runner = Process::default();
    let flag = runner.cancellation();
    let dir = tempfile::tempdir().unwrap();
    let pid = dir.path().join("pid");
    let python = sourceguard::analyzers::Tools::discover(&runner)
        .unwrap()
        .python;
    std::thread::scope(|scope| {
        scope.spawn(|| {
            for _ in 0..500 {
                if pid.exists() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            flag.store(true, std::sync::atomic::Ordering::Relaxed);
        });
        let result = runner.run(
            &python,
            &[
                "-I",
                "-c",
                "import os,time;open('pid','w').write(str(os.getpid()));os.fork();time.sleep(10)",
            ],
            dir.path(),
        );
        assert!(matches!(result, Err(RunError::Interrupted)));
    });
    let leader =
        rustix::process::Pid::from_raw(std::fs::read_to_string(pid).unwrap().parse().unwrap())
            .unwrap();
    assert_eq!(
        rustix::process::test_kill_process(leader),
        Err(rustix::io::Errno::SRCH)
    );
}

use rustix::{
    fs::{OFlags, fcntl_setfl},
    process::{Pid, Signal, kill_process_group},
};
use std::{
    io::{self, Read},
    os::unix::process::CommandExt,
    path::Path,
    process::{Child, Command, Output, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum RunError {
    #[error("process I/O: {0}")]
    Io(#[from] io::Error),
    #[error("process timed out")]
    Timeout,
    #[error("process output limit exceeded")]
    Limit,
    #[error("interrupted")]
    Interrupted,
}
pub trait Runner {
    fn run(&self, program: &Path, args: &[&str], cwd: &Path) -> Result<Output, RunError>;
}
pub struct Limits {
    pub timeout: Duration,
    pub bytes: usize,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(30),
            bytes: 16 * 1024 * 1024,
        }
    }
}
#[derive(Default)]
pub struct Process {
    limits: Limits,
    cancelled: Arc<AtomicBool>,
}
impl Process {
    pub fn new(limits: Limits) -> Self {
        Self {
            limits,
            ..Self::default()
        }
    }
    pub fn cancellation(&self) -> Arc<AtomicBool> {
        self.cancelled.clone()
    }
    pub fn interrupted(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    fn check_deadline(&self, start: Instant) -> Result<(), RunError> {
        if self.interrupted() {
            return Err(RunError::Interrupted);
        }
        if start.elapsed() >= self.limits.timeout {
            return Err(RunError::Timeout);
        }
        Ok(())
    }

    fn collect(&self, child: &mut Child) -> Result<Output, RunError> {
        let start = Instant::now();
        let (mut out, mut err) = pipes(child)?;
        let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
        loop {
            self.check_deadline(start)?;
            let a = read_chunk(&mut out, &mut stdout, self.limits.bytes)?;
            let b = read_chunk(&mut err, &mut stderr, self.limits.bytes)?;
            if (a, b) == (Some(0), Some(0))
                && let Some(status) = child.try_wait()?
            {
                return Ok(Output {
                    status,
                    stdout,
                    stderr,
                });
            }
            if a.unwrap_or_default() + b.unwrap_or_default() == 0 {
                std::thread::sleep(Duration::from_millis(2));
            }
        }
    }
}

fn pipes(child: &mut Child) -> io::Result<(std::process::ChildStdout, std::process::ChildStderr)> {
    let out = child
        .stdout
        .take()
        .ok_or(io::Error::other("missing stdout"))?;
    let err = child
        .stderr
        .take()
        .ok_or(io::Error::other("missing stderr"))?;
    fcntl_setfl(&out, OFlags::NONBLOCK).map_err(io::Error::from)?;
    fcntl_setfl(&err, OFlags::NONBLOCK).map_err(io::Error::from)?;
    Ok((out, err))
}

// Read at most one chunk per pipe per turn so a noisy stream cannot starve
// the other pipe or prevent deadline checks. None means temporarily empty.
fn read_chunk(
    reader: &mut impl Read,
    dest: &mut Vec<u8>,
    limit: usize,
) -> Result<Option<usize>, RunError> {
    let mut bytes = [0; 32768];
    match reader.read(&mut bytes) {
        Ok(n) => {
            if dest.len() + n > limit {
                return Err(RunError::Limit);
            }
            dest.extend_from_slice(&bytes[..n]);
            Ok(Some(n))
        }
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
            ) =>
        {
            Ok(None)
        }
        Err(e) => Err(e.into()),
    }
}
fn terminate(child: &mut Child) -> io::Result<()> {
    let pid = Pid::from_child(child);
    if kill_process_group(pid, Signal::KILL).is_err() {
        child.kill()?;
    }
    child.wait()?;
    Ok(())
}
impl Runner for Process {
    fn run(&self, program: &Path, args: &[&str], cwd: &Path) -> Result<Output, RunError> {
        if self.interrupted() {
            return Err(RunError::Interrupted);
        }
        if !program.is_absolute() || !program.metadata()?.is_file() {
            return Err(io::Error::other("expected absolute executable file").into());
        }
        let mut child = Command::new(program)
            .args(args)
            .current_dir(cwd)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("LC_ALL", "C")
            .env("GIT_NO_LAZY_FETCH", "1")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .spawn()?;
        let result = self.collect(&mut child);
        if result.is_err() {
            terminate(&mut child)?
        }
        result
    }
}

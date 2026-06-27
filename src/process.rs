use std::ffi::CString;

use nix::errno::Errno;
use nix::sys::signal::{self, SigHandler, Signal};
use nix::sys::wait::{waitpid, WaitPidFlag, WaitStatus};
use nix::unistd::{close, dup2, execvp, fork, getpgrp, getpid, pipe, setpgid, tcgetpgrp, tcsetpgrp, ForkResult, Pid};
use std::os::fd::{AsFd, AsRawFd, BorrowedFd};

use crate::job_control::{JobStatus, lock_jobs, reap_children};

/// Reset signal handlers in a child process to default behavior and unblock
/// all signals. This is required after a fork so the child does not inherit the
/// shell's job-control signal handlers.
fn reset_child_signals() {
    unsafe {
        for sig in [Signal::SIGINT, Signal::SIGQUIT, Signal::SIGTSTP, Signal::SIGTTIN, Signal::SIGTTOU] {
            let _ = signal::signal(sig, SigHandler::SigDfl);
        }
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        let _ = libc::sigprocmask(libc::SIG_SETMASK, &set, std::ptr::null_mut());
    }
}

/// Convert a Rust command name and arguments into C-style argv for execvp.
fn build_argv(name: &str, args: &[String]) -> Vec<CString> {
    let mut argv = Vec::with_capacity(args.len() + 2);
    argv.push(CString::new(name.as_bytes()).expect("command contains NUL"));
    for arg in args {
        argv.push(CString::new(arg.as_bytes()).expect("argument contains NUL"));
    }
    argv
}

/// Spawn an external program. The current architecture only supports simple
/// commands, so the first argument is the program name and the rest are
/// arguments passed to execvp. If `redirect_stderr` is true, the child's stderr
/// is redirected to a pipe so the shell can report exec errors without
/// polluting the child's output stream.
fn spawn_program(name: &str, args: &[String], redirect_stderr: bool) -> Result<(Pid, Option<i32>), String> {
    let argv = build_argv(name, args);

    let (err_read, err_write) = if redirect_stderr {
        match pipe() {
            Ok((r, w)) => (Some(r), Some(w)),
            Err(e) => return Err(format!("pipe: {}", e)),
        }
    } else {
        (None, None)
    };

    match unsafe { fork() } {
        Ok(ForkResult::Child) => {
            reset_child_signals();
            let child_pid = getpid();
            let _ = setpgid(child_pid, child_pid);

            if let Some(w) = err_write {
                let _ = close(err_read.as_ref().map(|fd| fd.as_raw_fd()).unwrap_or(-1));
                let _ = dup2(w.as_raw_fd(), 2);
                let _ = close(w.as_raw_fd());
            }

            let _ = execvp(&argv[0], &argv);

            // If execvp fails, write a simple error string to stderr if we can.
            let msg = format!("0-shell: {}: command not found\n", name);
            unsafe {
                libc::write(2, msg.as_ptr().cast(), msg.len());
            }
            std::process::exit(127);
        }
        Ok(ForkResult::Parent { child }) => {
            // In the parent, ensure the child is in its own process group.
            let _ = setpgid(child, child);

            if let Some(r) = err_read {
                if let Some(w) = err_write {
                    let _ = close(w.as_raw_fd());
                }
                let mut buf = [0u8; 256];
                let n = nix::unistd::read(r.as_raw_fd(), &mut buf).unwrap_or(0);
                let _ = close(r.as_raw_fd());
                if n > 0 {
                    let msg = String::from_utf8_lossy(&buf[..n]);
                    return Err(msg.trim().to_string());
                }
            }
            Ok((child, None))
        }
        Err(e) => Err(format!("fork: {}", e)),
    }
}

/// Execute a command in the foreground. The shell waits until the job is done,
/// stopped, or terminated, and manages the terminal process group.
///
/// Returns the exit status to store in `ShellState`.
pub fn run_foreground(command: &str, name: &str, args: &[String]) -> i32 {
    match spawn_program(name, args, false) {
        Ok((pid, _)) => {
            let mut jobs = lock_jobs();
            let _ = jobs.add(pid, command.to_string());
            drop(jobs);

            let shell_pgid = getpgrp();
            let stdin = std::io::stdin();
            let stdin_fd = stdin.as_fd();
            let _ = tcsetpgrp(stdin_fd, pid);

            let exit_status = wait_for_job(pid, true);

            let _ = tcsetpgrp(stdin_fd, shell_pgid);

            let mut jobs = lock_jobs();
            let _ = reap_children(&mut jobs);
            let job_id = jobs.find_by_pgid(pid).map(|job| (job.id, job.status.clone(), job.command.clone()));
            if let Some((id, status, command)) = job_id {
                if status == JobStatus::Done || status == JobStatus::Terminated {
                    jobs.remove(id);
                } else if status == JobStatus::Stopped {
                    eprintln!("\n[{}]+ Stopped                 {}", id, command);
                }
            }
            jobs.set_current(None);
            drop(jobs);

            exit_status
        }
        Err(e) => {
            eprintln!("{}", e);
            127
        }
    }
}

/// Execute a command in the background. The shell does not wait and prints
/// the job ID and process group ID.
///
/// Returns the exit status to store in `ShellState`.
pub fn run_background(command: &str, name: &str, args: &[String]) -> i32 {
    match spawn_program(name, args, false) {
        Ok((pid, _)) => {
            let mut jobs = lock_jobs();
            let id = jobs.add(pid, command.to_string());
            println!("[{}] {}", id, pid);
            drop(jobs);
            0
        }
        Err(e) => {
            eprintln!("{}", e);
            127
        }
    }
}

/// Execute a command and capture its stdout.
///
/// This is used for command substitution (`$(cmd)`). The command is run in a
/// child process with its stdout redirected to a pipe, and the parent reads
/// the output. The output is returned as a string along with the exit status.
/// The command is not added to the job table because it is a synchronous
/// subcommand.
///
/// If the command cannot be found, an empty string is returned and the status
/// is 127.
pub fn run_captured(name: &str, args: &[String]) -> (i32, String) {
    let argv = build_argv(name, args);

    let (out_read, out_write) = match pipe() {
        Ok((r, w)) => (r, w),
        Err(e) => {
            eprintln!("0-shell: pipe: {}", e);
            return (1, String::new());
        }
    };

    match unsafe { fork() } {
        Ok(ForkResult::Child) => {
            reset_child_signals();
            let _ = close(out_read.as_raw_fd());
            let _ = dup2(out_write.as_raw_fd(), 1);
            let _ = close(out_write.as_raw_fd());

            let _ = execvp(&argv[0], &argv);

            let msg = format!("0-shell: {}: command not found\n", name);
            unsafe {
                libc::write(2, msg.as_ptr().cast(), msg.len());
            }
            std::process::exit(127);
        }
        Ok(ForkResult::Parent { child }) => {
            let _ = close(out_write.as_raw_fd());

            let mut output = Vec::new();
            let mut buf = [0u8; 256];
            loop {
                match nix::unistd::read(out_read.as_raw_fd(), &mut buf) {
                    Ok(0) => break,
                    Ok(n) => output.extend_from_slice(&buf[..n]),
                    Err(Errno::EINTR) => continue,
                    Err(_) => break,
                }
            }
            let _ = close(out_read.as_raw_fd());

            let status = wait_for_pid(child);

            let text = String::from_utf8_lossy(&output).to_string();
            (status, text)
        }
        Err(e) => {
            eprintln!("0-shell: fork: {}", e);
            (1, String::new())
        }
    }
}

/// Wait for a single process and return its exit status.
fn wait_for_pid(pid: Pid) -> i32 {
    loop {
        match waitpid(pid, Some(WaitPidFlag::WUNTRACED | WaitPidFlag::WCONTINUED)) {
            Ok(WaitStatus::Exited(_, code)) => return code as i32,
            Ok(WaitStatus::Signaled(_, signal, _)) => return 128 + signal as i32,
            Ok(WaitStatus::Stopped(_, signal)) => {
                eprintln!("\n0-shell: command stopped by signal {}", signal);
                return 148;
            }
            Ok(WaitStatus::Continued(_)) => continue,
            Ok(WaitStatus::StillAlive) => {
                std::thread::sleep(std::time::Duration::from_millis(10));
                continue;
            }
            Ok(_) => return 1,
            Err(Errno::ECHILD) => return 1,
            Err(e) => {
                eprintln!("0-shell: waitpid: {}", e);
                return 1;
            }
        }
    }
}

/// Wait for a specific process group to stop, terminate, or complete. If
/// `foreground` is true, the job is given control of the terminal before
/// waiting. Returns a shell exit status (0-255) based on the result.
fn wait_for_job(pgid: Pid, foreground: bool) -> i32 {
    let stdin = std::io::stdin();
    let stdin_fd: BorrowedFd = stdin.as_fd();
    let shell_pgid = getpgrp();
    if foreground {
        let _ = tcsetpgrp(stdin_fd, pgid);
    }

    let mut status = 1i32;
    loop {
        match waitpid(pgid, Some(WaitPidFlag::WUNTRACED | WaitPidFlag::WCONTINUED)) {
            Ok(WaitStatus::Exited(_, code)) => {
                status = code as i32;
                break;
            }
            Ok(WaitStatus::Signaled(_, signal, _)) => {
                status = 128 + signal as i32;
                break;
            }
            Ok(WaitStatus::Stopped(_, signal)) => {
                let mut jobs = lock_jobs();
                if let Some(job) = jobs.find_by_pgid_mut(pgid) {
                    job.status = JobStatus::Stopped;
                }
                drop(jobs);
                let _ = tcsetpgrp(stdin_fd, shell_pgid);
                eprintln!("\n0-shell: job stopped by signal {}", signal);
                return 148; // bash convention: 128 + SIGTSTP
            }
            Ok(WaitStatus::Continued(_)) => continue,
            Ok(WaitStatus::StillAlive) => {
                std::thread::sleep(std::time::Duration::from_millis(10));
                continue;
            }
            Ok(_) => break,
            Err(Errno::ECHILD) => break,
            Err(e) => {
                eprintln!("0-shell: waitpid: {}", e);
                break;
            }
        }
    }

    if foreground {
        let _ = tcsetpgrp(stdin_fd, shell_pgid);
    }
    status
}

/// Bring a background or stopped job to the foreground and wait for it.
pub fn foreground_job(job_id: usize) -> i32 {
    let mut jobs = lock_jobs();
    let job = match jobs.find_by_id(job_id) {
        Some(j) => j.clone(),
        None => {
            eprintln!("0-shell: fg: {}: no such job", job_id);
            return 1;
        }
    };
    jobs.set_current(Some(job_id));
    drop(jobs);

    println!("{}", job.command);
    let stdin = std::io::stdin();
    let stdin_fd: BorrowedFd = stdin.as_fd();
    let _ = tcsetpgrp(stdin_fd, job.pgid);
    let _ = nix::sys::signal::kill(job.pgid, Signal::SIGCONT);

    wait_for_job(job.pgid, true)
}

/// Continue a stopped job in the background.
pub fn background_job(job_id: usize) -> i32 {
    let mut jobs = lock_jobs();
    let job = match jobs.find_by_id(job_id) {
        Some(j) => j.clone(),
        None => {
            eprintln!("0-shell: bg: {}: no such job", job_id);
            return 1;
        }
    };
    if job.status != JobStatus::Stopped {
        eprintln!("0-shell: bg: job {} already in background", job_id);
        return 1;
    }
    jobs.set_status(job_id, JobStatus::Running);
    drop(jobs);

    let _ = nix::sys::signal::kill(job.pgid, Signal::SIGCONT);
    println!("[{}]+ {} &", job.id, job.command);
    0
}

/// Ensure the terminal is under the shell's control after a process exits.
/// This is safe to call from the shell main loop whenever the prompt is about
/// to be displayed.
pub fn reclaim_terminal() {
    let stdin = std::io::stdin();
    let stdin_fd: BorrowedFd = stdin.as_fd();
    let shell_pgid = getpgrp();
    if tcgetpgrp(stdin_fd) != Ok(shell_pgid) {
        let _ = tcsetpgrp(stdin_fd, shell_pgid);
    }
}

/// Reap any background children that have changed state and clean up finished
/// jobs. This should be called from the shell's SIGCHLD handler or main loop.
pub fn update_background_jobs() {
    let mut jobs = lock_jobs();
    let _ = reap_children(&mut jobs);
    jobs.cleanup_done();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_argv_includes_sentinel() {
        let argv = build_argv("echo", &["hello".to_string()]);
        assert_eq!(argv.len(), 2);
        assert_eq!(argv[0].to_str().unwrap(), "echo");
        assert_eq!(argv[1].to_str().unwrap(), "hello");
    }
}

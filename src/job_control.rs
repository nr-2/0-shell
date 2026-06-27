use std::fmt::{self, Display};
use std::sync::Mutex;

use nix::errno::Errno;
use nix::sys::signal::{kill, Signal};
use nix::sys::wait::{waitpid, WaitPidFlag, WaitStatus};
use nix::unistd::{getpgrp, getpid, Pid};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobStatus {
    Running,
    Stopped,
    Done,
    Terminated,
}

impl Display for JobStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            JobStatus::Running => write!(f, "Running"),
            JobStatus::Stopped => write!(f, "Stopped"),
            JobStatus::Done => write!(f, "Done"),
            JobStatus::Terminated => write!(f, "Terminated"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    pub id: usize,
    pub pgid: Pid,
    pub command: String,
    pub status: JobStatus,
}

impl Display for Job {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {} {} ({})", self.id, self.pgid, self.command, self.status)
    }
}

#[derive(Debug, Default)]
pub struct JobControl {
    next_id: usize,
    jobs: Vec<Job>,
    current: Option<usize>,
    previous: Option<usize>,
}

impl JobControl {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            jobs: Vec::new(),
            current: None,
            previous: None,
        }
    }

    pub fn add(&mut self, pgid: Pid, command: String) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        self.jobs.push(Job {
            id,
            pgid,
            command,
            status: JobStatus::Running,
        });
        self.set_current(Some(id));
        id
    }

    pub fn list(&self) -> &[Job] {
        &self.jobs
    }

    pub fn remove(&mut self, job_id: usize) -> Option<Job> {
        if let Some(index) = self.jobs.iter().position(|job| job.id == job_id) {
            let removed = self.jobs.remove(index);
            if self.current == Some(job_id) {
                self.current = self.previous;
                self.previous = None;
            } else if self.previous == Some(job_id) {
                self.previous = None;
            }
            Some(removed)
        } else {
            None
        }
    }

    pub fn find_by_id(&self, id: usize) -> Option<&Job> {
        self.jobs.iter().find(|job| job.id == id)
    }

    pub fn find_by_id_mut(&mut self, id: usize) -> Option<&mut Job> {
        self.jobs.iter_mut().find(|job| job.id == id)
    }

    pub fn find_by_pgid(&self, pgid: Pid) -> Option<&Job> {
        self.jobs.iter().find(|job| job.pgid == pgid)
    }

    pub fn find_by_pgid_mut(&mut self, pgid: Pid) -> Option<&mut Job> {
        self.jobs.iter_mut().find(|job| job.pgid == pgid)
    }

    pub fn update_status(&mut self, pid: Pid, status: WaitStatus) -> Option<JobStatus> {
        let job = self.jobs.iter_mut().find(|job| job.pgid == pid)?;
        let new_status = match status {
            WaitStatus::Exited(_, _) => {
                job.status = JobStatus::Done;
                Some(job.status)
            }
            WaitStatus::Signaled(_, signal, _) => {
                job.status = if signal == Signal::SIGSTOP || signal == Signal::SIGTSTP || signal == Signal::SIGTTIN || signal == Signal::SIGTTOU {
                    JobStatus::Stopped
                } else {
                    JobStatus::Terminated
                };
                Some(job.status)
            }
            WaitStatus::Stopped(_, _) => {
                job.status = JobStatus::Stopped;
                Some(job.status)
            }
            WaitStatus::Continued(_) => {
                job.status = JobStatus::Running;
                Some(job.status)
            }
            WaitStatus::StillAlive => Some(job.status),
            _ => None,
        };
        new_status
    }

    pub fn set_status(&mut self, id: usize, status: JobStatus) {
        if let Some(job) = self.find_by_id_mut(id) {
            job.status = status;
        }
    }

    pub fn current_job(&self) -> Option<&Job> {
        self.current.and_then(|id| self.find_by_id(id))
    }

    pub fn previous_job(&self) -> Option<&Job> {
        self.previous.and_then(|id| self.find_by_id(id))
    }

    pub fn set_current(&mut self, id: Option<usize>) {
        if let Some(id) = id {
            if self.current != Some(id) {
                self.previous = self.current;
                self.current = Some(id);
            }
        }
    }

    pub fn is_current(&self, id: usize) -> bool {
        self.current == Some(id)
    }

    pub fn is_previous(&self, id: usize) -> bool {
        self.previous == Some(id)
    }

    pub fn kill(&self, target: JobTarget, signal: Signal) -> Result<(), String> {
        match target {
            JobTarget::Pid(pid) => {
                kill(pid, signal).map_err(|e| format!("kill pid {}: {}", pid, e))?;
            }
            JobTarget::JobId(id) => {
                let job = self.find_by_id(id).ok_or_else(|| format!("job {} not found", id))?;
                kill(job.pgid, signal).map_err(|e| format!("kill job {}: {}", id, e))?;
            }
            JobTarget::Current => {
                if let Some(job) = self.current_job() {
                    kill(job.pgid, signal).map_err(|e| format!("kill current job: {}", e))?;
                } else {
                    return Err("no current job".to_string());
                }
            }
            JobTarget::Previous => {
                if let Some(job) = self.previous_job() {
                    kill(job.pgid, signal).map_err(|e| format!("kill previous job: {}", e))?;
                } else {
                    return Err("no previous job".to_string());
                }
            }
        }
        Ok(())
    }

    pub fn cleanup_done(&mut self) {
        self.jobs.retain(|job| job.status != JobStatus::Done && job.status != JobStatus::Terminated);
        if self.current.map(|id| self.find_by_id(id).is_none()).unwrap_or(false) {
            self.current = self.previous;
            self.previous = None;
        } else if self.previous.map(|id| self.find_by_id(id).is_none()).unwrap_or(false) {
            self.previous = None;
        }
    }

    pub fn foreground_job_id(&mut self) -> Option<usize> {
        self.current
    }

    pub fn background_job_id(&mut self) -> Option<usize> {
        let stopped = self.current.and_then(|id| {
            self.find_by_id(id).and_then(|job| if job.status == JobStatus::Stopped { Some(id) } else { None })
        });
        stopped.or_else(|| {
            self.jobs.iter().find(|job| job.status == JobStatus::Stopped).map(|job| job.id)
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobTarget {
    Pid(Pid),
    JobId(usize),
    Current,
    Previous,
}

impl std::fmt::Display for JobTarget {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            JobTarget::Pid(pid) => write!(f, "{}", pid),
            JobTarget::JobId(id) => write!(f, "%{}", id),
            JobTarget::Current => write!(f, "%%"),
            JobTarget::Previous => write!(f, "%-"),
        }
    }
}

pub fn parse_job_spec(s: &str) -> Option<JobTarget> {
    if s == "%+" || s == "%%" {
        Some(JobTarget::Current)
    } else if s == "%-" {
        Some(JobTarget::Previous)
    } else if let Some(id_str) = s.strip_prefix('%') {
        id_str.parse::<usize>().ok().map(JobTarget::JobId)
    } else {
        None
    }
}

/// Reap all children via non-blocking waitpid and update job statuses.
/// Returns true if any job changed state.
pub fn reap_children(jobs: &mut JobControl) -> bool {
    let mut changed = false;
    loop {
        match waitpid(Pid::from_raw(-1), Some(WaitPidFlag::WNOHANG | WaitPidFlag::WUNTRACED | WaitPidFlag::WCONTINUED)) {
            Ok(status) => {
                let pid = get_status_pid(&status);
                if let Some(pid) = pid {
                    if jobs.update_status(pid, status).is_some() {
                        changed = true;
                    }
                }
                if status == WaitStatus::StillAlive {
                    break;
                }
            }
            Err(Errno::ECHILD) => break,
            Err(_) => break,
        }
    }
    changed
}

fn get_status_pid(status: &WaitStatus) -> Option<Pid> {
    match status {
        WaitStatus::Exited(pid, _) | WaitStatus::Signaled(pid, _, _) | WaitStatus::Stopped(pid, _) | WaitStatus::Continued(pid) => Some(*pid),
        WaitStatus::StillAlive | WaitStatus::PtraceEvent(_, _, _) | WaitStatus::PtraceSyscall(_) => None,
    }
}

/// Global, shared job control table protected by a mutex.
pub static JOB_CONTROL: std::sync::LazyLock<Mutex<JobControl>> =
    std::sync::LazyLock::new(|| Mutex::new(JobControl::new()));

pub fn lock_jobs() -> std::sync::MutexGuard<'static, JobControl> {
    JOB_CONTROL.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn shell_pgid() -> Pid {
    Pid::from_raw(getpgrp().as_raw())
}

pub fn shell_pid() -> Pid {
    getpid()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_job_control_basic() {
        let mut jc = JobControl::new();
        let id = jc.add(Pid::from_raw(1234), "sleep 10".to_string());
        assert_eq!(id, 1);
        assert_eq!(jc.list().len(), 1);

        let job = jc.find_by_id(id).unwrap();
        assert_eq!(job.pgid, Pid::from_raw(1234));
        assert_eq!(job.command, "sleep 10");
        assert_eq!(job.status, JobStatus::Running);

        assert!(jc.find_by_pgid(Pid::from_raw(1234)).is_some());
        assert!(jc.find_by_pgid(Pid::from_raw(9999)).is_none());

        let removed = jc.remove(id).unwrap();
        assert_eq!(removed.command, "sleep 10");
        assert_eq!(jc.list().len(), 0);
        assert!(jc.find_by_id(id).is_none());
    }

    #[test]
    fn test_job_display() {
        let job = Job {
            id: 1,
            pgid: Pid::from_raw(42),
            command: "echo hello".to_string(),
            status: JobStatus::Running,
        };
        assert_eq!(job.to_string(), "[1] 42 echo hello (Running)");
    }

    #[test]
    fn test_job_spec_parsing() {
        assert_eq!(parse_job_spec("%1"), Some(JobTarget::JobId(1)));
        assert_eq!(parse_job_spec("%+"), Some(JobTarget::Current));
        assert_eq!(parse_job_spec("%%"), Some(JobTarget::Current));
        assert_eq!(parse_job_spec("%-"), Some(JobTarget::Previous));
        assert_eq!(parse_job_spec("abc"), None);
    }
}

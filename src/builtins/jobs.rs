use crate::job_control::lock_jobs;

use crate::scripting::ShellState;

pub fn run(_args: &[String], _state: &mut ShellState) -> i32 {
    let jobs = lock_jobs();
    let list = jobs.list();
    if list.is_empty() {
        return 0;
    }
    for job in list {
        let marker = if jobs.is_current(job.id) {
            "+"
        } else if jobs.is_previous(job.id) {
            "-"
        } else {
            " "
        };
        println!("[{}]{} {}\t{}\t{}", job.id, marker, job.pgid, job.status, job.command);
    }
    0
}

use crate::job_control::{JobTarget, lock_jobs, parse_job_spec};
use crate::process;

use crate::scripting::ShellState;

pub fn run(args: &[String], _state: &mut ShellState) -> i32 {
    let job_id = if args.is_empty() {
        let mut jobs = lock_jobs();
        match jobs.foreground_job_id() {
            Some(id) => id,
            None => {
                eprintln!("0-shell: fg: current: no such job");
                return 1;
            }
        }
    } else {
        match parse_job_spec(&args[0]) {
            Some(target) => match target {
                JobTarget::JobId(id) => id,
                JobTarget::Current => lock_jobs().current_job().map(|j| j.id).unwrap_or_else(|| {
                    eprintln!("0-shell: fg: current: no such job");
                    0
                }),
                JobTarget::Previous => lock_jobs().previous_job().map(|j| j.id).unwrap_or_else(|| {
                    eprintln!("0-shell: fg: previous: no such job");
                    0
                }),
                _ => {
                    eprintln!("0-shell: fg: {}: no such job", args[0]);
                    return 1;
                }
            },
            None => match args[0].parse::<usize>() {
                Ok(id) => id,
                Err(_) => {
                    eprintln!("0-shell: fg: {}: no such job", args[0]);
                    return 1;
                }
            },
        }
    };

    if job_id == 0 {
        return 1;
    }
    process::foreground_job(job_id)
}

use crate::scripting::ShellState;

pub fn run(_args: &[String], _state: &mut ShellState) -> i32 {
    // Wait for any remaining background jobs before exiting.
    let mut jobs = crate::job_control::lock_jobs();
    while !jobs.list().is_empty() {
        drop(jobs);
        std::thread::sleep(std::time::Duration::from_millis(50));
        crate::process::update_background_jobs();
        jobs = crate::job_control::lock_jobs();
    }
    std::process::exit(0);
}

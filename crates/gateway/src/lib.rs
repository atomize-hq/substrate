pub mod adapter_runtime;
pub mod auth;
pub mod cli;
pub mod core;
pub mod launch;
pub mod message_tracing;
pub mod models;
pub mod pid;
pub mod providers;
pub mod router;
pub mod server;
pub mod structured_events;
#[cfg(target_os = "linux")]
#[path = "server/worker_fork_intent.rs"]
pub mod worker_fork_intent;

#[cfg(test)]
mod tests {
    #[test]
    fn it_works() {
        let result = 2 + 2;
        assert_eq!(result, 4);
    }
}

#[cfg(target_os = "linux")]
#[doc(hidden)]
pub mod managed_host_admission;

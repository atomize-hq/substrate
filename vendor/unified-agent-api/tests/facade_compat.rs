//! Source-compatibility probes for callers of the published 0.3.7 facade.

#[cfg(feature = "codex")]
#[test]
fn codex_backend_retains_unwind_safety() {
    use agent_api::backends::codex::CodexBackend;
    fn assert_traits<T: std::panic::UnwindSafe + std::panic::RefUnwindSafe>() {}
    assert_traits::<CodexBackend>();
}

#[cfg(any(feature = "codex", feature = "claude_code"))]
#[test]
fn ordinary_run_literals_infer_the_event_type() {
    use agent_api::{
        AgentWrapperCancelHandle, AgentWrapperRunControl, AgentWrapperRunHandle,
        DynAgentWrapperCompletion,
    };
    // An unannotated literal must infer the item before the handle is used.
    fn construct(completion: DynAgentWrapperCompletion, cancel: AgentWrapperCancelHandle) {
        let handle = AgentWrapperRunHandle {
            events: Box::pin(futures_util::stream::empty()),
            completion,
        };
        let _control = AgentWrapperRunControl { handle, cancel };
    }
    let _ = construct;
}

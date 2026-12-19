use crate::backends::codex::{CodexBackend, CodexBackendConfig};
use crate::{AgentWrapperBackend, AgentWrapperRunRequest};
use std::{fs, os::unix::fs::PermissionsExt, time::Duration};

// MCP lifecycle fixture only. This makes no native-history/production-Fork claim.
#[tokio::test]
async fn test_fork_public_control_waits_for_real_app_server_custody_on_cancel() {
    let dir = tempfile::tempdir().unwrap();
    let binary = dir.path().join("mcp-lifecycle-fixture");
    let entered = dir.path().join("turn-entered");
    fs::write(
            &binary,
            r#"#!/usr/bin/env python3
import json,os,sys
assert sys.argv[-1] == 'app-server'
for line in sys.stdin:
 m=json.loads(line); method=m.get('method'); params=m.get('params',{})
 if method=='initialize': result={'ready':True}
 elif method=='thread/fork': result={'thread':{'id':'component-child'}}
 elif method=='turn/start':
  print(json.dumps({'jsonrpc':'2.0','id':m['id'],
    'result':{'turn':{'id':'component-turn','items':[],'status':'inProgress'}}}),flush=True)
  open(os.environ['MCP_TURN_MARKER'],'w').close()
  continue
 elif method=='turn/interrupt':
  assert params=={'threadId':'component-child','turnId':'component-turn'}
  print(json.dumps({'jsonrpc':'2.0','method':'turn/completed','params':
    {'threadId':'component-child','turn':{'id':'component-turn','items':[],'status':'interrupted'}}}),flush=True)
  result={}
 elif method=='shutdown': result={}
 else: continue
 print(json.dumps({'jsonrpc':'2.0','id':m['id'],'result':result}),flush=True)
"#,
        )
        .unwrap();
    fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).unwrap();
    let backend = CodexBackend::new(CodexBackendConfig {
        binary: Some(binary),
        ..Default::default()
    });
    let control = backend
        .run_control(AgentWrapperRunRequest {
            prompt: "component lifecycle fixture".into(),
            env: [("MCP_TURN_MARKER".into(), entered.display().to_string())]
                .into_iter()
                .collect(),
            extensions: [(
                "agent_api.session.fork.v1".into(),
                serde_json::json!({"selector":"id","id":"component-source"}),
            )]
            .into_iter()
            .collect(),
            ..Default::default()
        })
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(3), async {
        while !entered.exists() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("actual SDK-spawned app-server reached turn/start");
    let settlement = control
        .cancel
        .settlement()
        .expect("real MCP owner is exposed");
    tokio::pin!(settlement);
    assert!(
        tokio::time::timeout(Duration::from_millis(30), &mut settlement)
            .await
            .is_err()
    );
    control.cancel.cancel();
    drop(control.handle.events);
    tokio::time::timeout(Duration::from_secs(3), &mut settlement)
        .await
        .unwrap()
        .unwrap();
    let raw = tokio::time::timeout(Duration::from_secs(3), control.handle.completion)
        .await
        .unwrap();
    assert!(
        matches!(raw, Err(crate::AgentWrapperError::Backend { message }) if message == "cancelled"),
        "checked MCP cleanup must preserve the exact cancellation result"
    );
}
// Real SDK child/stdio regression only; no native-history or authority claim.
#[tokio::test]
async fn test_initial_fork_initialize_budget_and_pending_startup_cancel() {
    use futures_util::StreamExt;
    for cancel_during_initialize in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let binary = dir.path().join("held-initialize-fork");
        let entered = dir.path().join("initialize-entered");
        let release = dir.path().join("release-initialize");
        fs::write(&binary, r#"#!/usr/bin/env python3
import json,os,sys,time
assert sys.argv[-1] == 'app-server'
for line in sys.stdin:
 m=json.loads(line); method=m.get('method'); params=m.get('params',{})
 if method=='initialize':
  open(os.environ['FORK_INITIALIZE_MARKER'],'w').close()
  while not os.path.exists(os.environ['FORK_INITIALIZE_RELEASE']): time.sleep(0.005)
  result={'ready':True}
 elif method=='thread/fork':
  assert params['threadId']=='component-source'
  result={'thread':{'id':'component-child'}}
 elif method=='turn/start':
  assert params['threadId']=='component-child'
  print(json.dumps({'jsonrpc':'2.0','method':'turn/completed',
   'params':{'threadId':'component-child','turn':{'id':'component-turn','items':[],'status':'completed'}}}),flush=True)
  result={'turn':{'id':'component-turn','items':[],'status':'completed'}}
 elif method=='shutdown': result={}
 elif method=='exit': break
 else: continue
 print(json.dumps({'jsonrpc':'2.0','id':m['id'],'result':result}),flush=True)
"#).unwrap();
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).unwrap();
        let backend = CodexBackend::new(CodexBackendConfig {
            binary: Some(binary),
            ..Default::default()
        });
        let control = backend
            .run_control(AgentWrapperRunRequest {
                prompt: "held initialize protocol fixture".into(),
                working_dir: Some(dir.path().to_path_buf()),
                env: [
                    (
                        "FORK_INITIALIZE_MARKER".into(),
                        entered.display().to_string(),
                    ),
                    (
                        "FORK_INITIALIZE_RELEASE".into(),
                        release.display().to_string(),
                    ),
                ]
                .into_iter()
                .collect(),
                extensions: [(
                    "agent_api.session.fork.v1".into(),
                    serde_json::json!({"selector":"id","id":"component-source"}),
                )]
                .into_iter()
                .collect(),
                ..Default::default()
            })
            .await
            .unwrap();
        let cancel = control.cancel;
        let settlement = cancel.settlement().expect("actual Fork MCP custody");
        tokio::pin!(settlement);
        let mut events = control.handle.events;
        let drain = tokio::spawn(async move { while events.next().await.is_some() {} });
        let completion = tokio::spawn(control.handle.completion);
        tokio::time::timeout(Duration::from_secs(3), async {
            while !entered.is_file() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("actual child received initialize");
        assert!(
            tokio::time::timeout(Duration::from_millis(20), &mut settlement)
                .await
                .is_err(),
            "held initialize cannot acknowledge child/pipe settlement"
        );
        if cancel_during_initialize {
            cancel.cancel();
        } else {
            // Beyond the former 30-second window, after actual request receipt.
            tokio::time::sleep(Duration::from_secs(31)).await;
            fs::write(&release, b"release").unwrap();
        }
        let result = tokio::time::timeout(Duration::from_secs(5), completion)
            .await
            .unwrap()
            .unwrap();
        tokio::time::timeout(Duration::from_secs(3), &mut settlement)
            .await
            .unwrap()
            .unwrap();
        tokio::time::timeout(Duration::from_secs(3), drain)
            .await
            .unwrap()
            .unwrap();
        if cancel_during_initialize {
            assert!(
                matches!(result, Err(crate::AgentWrapperError::Backend { message })
                    if message == "cancelled"),
                "held-startup cancellation remains exact and checked"
            );
        } else {
            let result = result.expect("bounded startup accepts a delayed initialize reply");
            assert_eq!(result.data.unwrap()["session"]["id"], "component-child");
        }
    }
}

#[test]
fn test_cleanup_error_retains_original_backend_variant() {
    let result = super::with_cleanup_error(
        super::CodexBackendError::Timeout {
            timeout: Duration::from_secs(2),
        },
        Err(codex::mcp::McpError::Transport(
            "fixture settlement failure".into(),
        )),
    );
    match result {
        super::CodexBackendError::AppServerCleanup { original, cleanup } => {
            assert!(
                matches!(*original, super::CodexBackendError::Timeout { timeout } if timeout == Duration::from_secs(2))
            );
            assert!(
                matches!(cleanup, codex::mcp::McpError::Transport(message) if message == "fixture settlement failure")
            );
        }
        _ => panic!("cleanup replaced the original raw error"),
    }
}

mod initial_fork_identity_tests {
    use crate::backends::codex::{CodexBackend, CodexBackendConfig};
    use crate::{AgentWrapperBackend, AgentWrapperRunRequest};
    use futures_util::StreamExt;
    use std::{fs, os::unix::fs::PermissionsExt, time::Duration};

    // Actual SDK app-server process/RPC ownership, using a protocol fixture.
    // This does not claim Codex native history availability or real provider work.
    #[tokio::test]
    async fn test_initial_fork_inherits_selection_and_uses_only_distinct_returned_child() {
        for child in ["component-child", "component-source", "", "   "] {
            let dir = tempfile::tempdir().unwrap();
            let binary = dir.path().join("initial-fork-protocol-fixture");
            let entered = dir.path().join("turn-entered");
            let shutdown = dir.path().join("shutdown-entered");
            let release = dir.path().join("release-shutdown");
            let release_turn = dir.path().join("release-turn");
            fs::write(
                &binary,
                r#"#!/usr/bin/env python3
import json,os,sys,time
assert sys.argv[-1] == 'app-server'
for line in sys.stdin:
 m=json.loads(line); method=m.get('method'); params=m.get('params',{})
 if method=='initialize': result={'ready':True}
 elif method=='thread/fork':
  assert params['threadId']=='component-source'
  assert params['persistExtendedHistory'] is True
  assert 'model' not in params and 'addDirs' not in params
  assert params['cwd']==os.environ['FORK_CWD']
  result={'thread':{'id':os.environ['FORK_CHILD']}}
 elif method=='turn/start':
  assert os.environ['FORK_CHILD']=='component-child'
  assert params['threadId']=='component-child'
  assert 'model' not in params and 'addDirs' not in params
  assert params['cwd']==os.environ['FORK_CWD']
  print(json.dumps({'jsonrpc':'2.0','id':m['id'],
    'result':{'turn':{'id':'component-turn','items':[],'status':'inProgress'}}}),flush=True)
  for thread,turn in [('component-source','component-turn'),('component-child','old-turn')]:
   print(json.dumps({'jsonrpc':'2.0','method':'turn/completed','params':
    {'threadId':thread,'turn':{'id':turn,'items':[],'status':'completed'}}}),flush=True)
  open(os.environ['FORK_TURN_MARKER'],'w').close()
  deadline=time.monotonic()+2
  while not os.path.exists(os.environ['FORK_RELEASE_TURN']):
   assert time.monotonic()<deadline, 'test owner did not release exact terminal'
   time.sleep(0.005)
  print(json.dumps({'jsonrpc':'2.0','method':'item/completed','params':
   {'threadId':'component-child','turnId':'component-turn',
    'item':{'id':'answer','type':'agentMessage','text':'inherited fixture context'}}}),flush=True)
  print(json.dumps({'jsonrpc':'2.0','method':'turn/completed',
   'params':{'threadId':'component-child','turn':{'id':'component-turn','items':[],'status':'completed'}}}),flush=True)
  continue
 else: continue
 print(json.dumps({'jsonrpc':'2.0','id':m['id'],'result':result}),flush=True)
# The pinned app-server shuts down via EOF, not a shutdown RPC.
if os.environ['FORK_CHILD']=='component-child':
  open(os.environ['FORK_SHUTDOWN_MARKER'],'w').close()
  deadline=time.monotonic()+2
  while not os.path.exists(os.environ['FORK_RELEASE_SHUTDOWN']):
   assert time.monotonic()<deadline, 'test owner did not release protocol shutdown'
   time.sleep(0.005)
"#,
            )
            .unwrap();
            fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).unwrap();
            let backend = CodexBackend::new(CodexBackendConfig {
                binary: Some(binary),
                ..Default::default()
            });
            let control = backend
                .run_control(AgentWrapperRunRequest {
                    prompt: "component protocol proof".into(),
                    working_dir: Some(dir.path().to_path_buf()),
                    env: [
                        ("FORK_CHILD".into(), child.into()),
                        ("FORK_CWD".into(), dir.path().display().to_string()),
                        ("FORK_TURN_MARKER".into(), entered.display().to_string()),
                        (
                            "FORK_RELEASE_TURN".into(),
                            release_turn.display().to_string(),
                        ),
                        (
                            "FORK_SHUTDOWN_MARKER".into(),
                            shutdown.display().to_string(),
                        ),
                        (
                            "FORK_RELEASE_SHUTDOWN".into(),
                            release.display().to_string(),
                        ),
                    ]
                    .into_iter()
                    .collect(),
                    extensions: [(
                        "agent_api.session.fork.v1".into(),
                        serde_json::json!({"selector":"id","id":"component-source"}),
                    )]
                    .into_iter()
                    .collect(),
                    ..Default::default()
                })
                .await;
            let control = control.unwrap();
            let settlement = control.cancel.settlement().expect("actual MCP settlement");
            tokio::pin!(settlement);
            let mut events = control.handle.events;
            let reader = tokio::spawn(async move {
                let mut observed = Vec::new();
                while let Some(event) = events.next().await {
                    observed.push(event);
                }
                observed
            });
            let completion = control.handle.completion;
            tokio::pin!(completion);
            if child == "component-child" {
                tokio::time::timeout(Duration::from_secs(3), async {
                    while !entered.is_file() {
                        tokio::task::yield_now().await;
                    }
                })
                .await
                .unwrap();
                assert!(
                    tokio::time::timeout(Duration::from_millis(40), &mut completion)
                        .await
                        .is_err()
                );
                assert!(!shutdown.exists());
                fs::write(&release_turn, "").unwrap();
                tokio::time::timeout(Duration::from_secs(3), async {
                    while !shutdown.is_file() {
                        tokio::task::yield_now().await;
                    }
                })
                .await
                .unwrap();
                assert!(
                    tokio::time::timeout(Duration::from_millis(20), &mut completion)
                        .await
                        .is_err()
                );
                assert!(tokio::time::timeout(Duration::from_millis(20), &mut settlement).await.is_err(),
                    "turn completion notification/response does not acknowledge live app-server custody");
                fs::write(&release, b"release").unwrap();
            }
            let result = tokio::time::timeout(Duration::from_secs(3), &mut completion)
                .await
                .unwrap();
            let observed = reader.await.unwrap();
            settlement.await.unwrap();
            if child == "component-child" {
                let result = result.unwrap();
                assert!(entered.is_file());
                assert!(
                    observed.iter().any(|event| event
                        .data
                        .as_ref()
                        .is_some_and(|data| data["session"]["id"] == "component-child")),
                    "actual turn/completed notification must traverse the UAA event path"
                );
                assert_eq!(result.data.unwrap()["session"]["id"], "component-child");
            } else {
                assert!(
                    result.is_err(),
                    "invalid native child identity must fail startup"
                );
                assert!(
                    !entered.exists(),
                    "invalid child must never reach turn/start"
                );
            }
        }
    }
}

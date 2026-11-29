use sip_core::agent::{UserAgent, UserAgentEvent};
use std::time::Duration;

#[tokio::test]
async fn test_e2e_events() {
    let (bob, mut bob_rx) = UserAgent::new("127.0.0.1:0").await.unwrap();
    let bob_addr = bob.local_addr;

    let (alice, _alice_rx) = UserAgent::new("127.0.0.1:0").await.unwrap();

    let target = format!("sip:bob@127.0.0.1:{}", bob_addr.port());
    alice.make_call(&target, None).await.unwrap();

    let event = tokio::time::timeout(Duration::from_secs(2), bob_rx.recv()).await.unwrap().unwrap();
    println!("Bob event: {:?}", event);
}

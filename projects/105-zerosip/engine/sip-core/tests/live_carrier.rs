// Env-driven live carrier interoperability test harness (Asterisk / FreePBX / Twilio / Telnyx).
// Run manually when credentials are set:
//   ZEROSIP_CARRIER_URI=sip:sip.provider.com \
//   ZEROSIP_AOR=sip:alice@sip.provider.com \
//   ZEROSIP_CARRIER_USER=alice \
//   ZEROSIP_CARRIER_PASS=secret \
//   ZEROSIP_TARGET_URI=sip:echo@sip.provider.com \
//   cargo test -p sip-core-2026 --test live_carrier -- --ignored --nocapture

use sip_core::agent::{UserAgent, UserAgentEvent};
use std::time::Duration;

#[tokio::test]
#[ignore]
async fn test_live_carrier_register_and_call() {
    let registrar = std::env::var("ZEROSIP_CARRIER_URI").expect("set ZEROSIP_CARRIER_URI");
    let aor = std::env::var("ZEROSIP_AOR").expect("set ZEROSIP_AOR");
    let user = std::env::var("ZEROSIP_CARRIER_USER").expect("set ZEROSIP_CARRIER_USER");
    let pass = std::env::var("ZEROSIP_CARRIER_PASS").expect("set ZEROSIP_CARRIER_PASS");
    let target = std::env::var("ZEROSIP_TARGET_URI").expect("set ZEROSIP_TARGET_URI");

    let (ua, mut rx) = UserAgent::new("0.0.0.0:0").await.unwrap();
    if let Ok(stun) = std::env::var("ZEROSIP_STUN_SERVER") {
        let _ = ua.discover_public_ip(&stun).await;
    }

    ua.register(&registrar, &aor, &user, &pass, 300).await.unwrap();
    let reg_ev = tokio::time::timeout(Duration::from_secs(10), rx.recv())
        .await
        .expect("register timeout")
        .expect("event channel closed");
    println!("Registration event: {:?}", reg_ev);
    assert!(matches!(reg_ev, UserAgentEvent::Registered { .. }));

    ua.make_call_with_auth(&target, None, Some(&user), Some(&pass))
        .await
        .unwrap();

    let mut answered_cid = None;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    while tokio::time::Instant::now() < deadline {
        if let Ok(Some(ev)) = tokio::time::timeout(Duration::from_secs(2), rx.recv()).await {
            println!("Carrier event: {:?}", ev);
            if let UserAgentEvent::CallAnswered { call_id } = ev {
                answered_cid = Some(call_id);
                break;
            }
        }
    }

    if let Some(cid) = answered_cid {
        ua.hangup_by_call_id(&cid).await.unwrap();
    } else {
        panic!("Live carrier call was not answered within timeout");
    }
}

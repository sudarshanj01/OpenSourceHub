const sip = require('./sip_node.node');

async function runTest() {
    console.log("Starting End-to-End Test...");

    // Bob (answering side) — ephemeral port to avoid EADDRINUSE collisions
    const bob = new sip.NodeUserAgent("127.0.0.1:0");
    console.log("Bob is listening on", bob.localAddr);

    let bobReceivedCall = false;
    let bobAnswered = false;
    let bobGotAudio = false;
    let bobHungUp = false;

    const bobInterval = setInterval(() => {
        const e = bob.pollEvent();
        if (e) {
            if (e.type === 'IncomingCall') {
                bobReceivedCall = true;
                bob.answer(e.callId, null);
                bobAnswered = true;
            } else if (e.type === 'AudioFrame') {
                bobGotAudio = true;
            } else if (e.type === 'CallHungUp') {
                bobHungUp = true;
            }
        }
    }, 10);

    // Alice (calling side)
    const alice = new sip.NodeUserAgent("127.0.0.1:0");
    console.log("Alice is calling from", alice.localAddr);

    await new Promise(resolve => setTimeout(resolve, 100));

    const callKey = alice.makeCall(`sip:bob@${bob.localAddr}`, null);
    console.log("Alice placed call:", callKey);

    let aliceCallAnswered = false;
    let activeCallId = null;

    const aliceInterval = setInterval(() => {
        const e = alice.pollEvent();
        if (e) {
            if (e.type === 'CallAnswered') {
                aliceCallAnswered = true;
                activeCallId = e.callId;
                alice.sendAudioFrame(e.callId, Buffer.alloc(160, 0x7f), 160);
                setTimeout(() => alice.hangup(e.callId), 100);
            }
        }
    }, 10);

    await new Promise(resolve => setTimeout(resolve, 1500));

    clearInterval(bobInterval);
    clearInterval(aliceInterval);

    if (bobReceivedCall && bobAnswered && aliceCallAnswered && bobGotAudio && bobHungUp) {
        console.log("✅ End-to-End Test PASSED (call + audio + hangup)!");
        process.exit(0);
    } else {
        console.error("❌ End-to-End Test FAILED!", {
            bobReceivedCall,
            bobAnswered,
            aliceCallAnswered,
            activeCallId,
            bobGotAudio,
            bobHungUp,
        });
        process.exit(1);
    }
}

runTest().catch(e => {
    console.error("Error:", e);
    process.exit(1);
});

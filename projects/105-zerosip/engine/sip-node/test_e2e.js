const sip = require('./sip_node.node');

async function runTest() {
    console.log("Starting End-to-End Test...");
    
    // Process 1: Bob (answering side)
    const bob = new sip.NodeUserAgent("127.0.0.1:5060");
    console.log("Bob is listening on", bob.localAddr);
    
    let bobReceivedCall = false;
    let bobAnswered = false;

    const bobInterval = setInterval(() => {
        const e = bob.pollEvent();
        if (e) {
            console.log("Bob received event:", e);
            if (e.type === 'IncomingCall') {
                bobReceivedCall = true;
                console.log(`Bob answering call from ${e.from}`);
                bob.answer(e.callId, null);
                bobAnswered = true;
            }
        }
    }, 10);

    // Process 2: Alice (calling side)
    const alice = new sip.NodeUserAgent("127.0.0.1:5061");
    console.log("Alice is calling from", alice.localAddr);
    
    await new Promise(resolve => setTimeout(resolve, 100));
    
    const callId = alice.makeCall("sip:bob@127.0.0.1:5060");
    console.log("Alice placed call:", callId);
    
    let aliceCallAnswered = false;
    
    const aliceInterval = setInterval(() => {
        const e = alice.pollEvent();
        if (e) {
            console.log("Alice received event:", e);
            if (e.type === 'CallAnswered') {
                aliceCallAnswered = true;
                console.log("Alice's call was answered!");
            }
        }
    }, 10);

    // Wait for the test to complete
    await new Promise(resolve => setTimeout(resolve, 2000));
    
    clearInterval(bobInterval);
    clearInterval(aliceInterval);
    
    if (bobReceivedCall && bobAnswered && aliceCallAnswered) {
        console.log("✅ End-to-End Test PASSED!");
        process.exit(0);
    } else {
        console.error("❌ End-to-End Test FAILED!");
        console.error("bobReceivedCall:", bobReceivedCall, "bobAnswered:", bobAnswered, "aliceCallAnswered:", aliceCallAnswered);
        process.exit(1);
    }
}

runTest().catch(e => {
    console.error("Error:", e);
    process.exit(1);
});

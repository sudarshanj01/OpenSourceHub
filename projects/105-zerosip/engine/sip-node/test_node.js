const sip = require('./sip_node.node');

console.log("--- Testing Node.js napi-rs bindings ---");

const inviteRaw = Buffer.from(
    "INVITE sip:bob@biloxi.com SIP/2.0\r\n" +
    "Via: SIP/2.0/UDP pc33.atlanta.com;branch=z9hG4bK776\r\n" +
    "From: Alice <sip:alice@atlanta.com>;tag=1928301774\r\n" +
    "To: Bob <sip:bob@biloxi.com>\r\n" +
    "Call-ID: node-call-id-12345\r\n" +
    "CSeq: 1 INVITE\r\n" +
    "Content-Length: 0\r\n\r\n"
);

const req = sip.parseRequest(inviteRaw);
console.log("Parsed Request Method:", req.method);
console.log("Parsed Request URI:", req.uri);
console.log("Parsed Request Call-ID:", req.callId);

if (req.method !== "INVITE" || req.callId !== "node-call-id-12345") {
    console.error("FAILED Request test!");
    process.exit(1);
}

const ua = new sip.NodeUserAgent("127.0.0.1:0");
console.log("NodeUserAgent Local Address:", ua.localAddr);

const key = ua.makeCall("sip:bob@127.0.0.1:5060", null);
console.log("Node.js Placed Call Key:", key);

console.log("✅ All Node.js integration tests PASSED!");

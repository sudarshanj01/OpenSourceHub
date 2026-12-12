/* tslint:disable */
/* eslint-disable */

export declare function parseRequest(data: Buffer): JsSipRequest
export declare function parseResponse(data: Buffer): JsSipResponse
export declare function parseSdp(data: Buffer): JsSessionDescription

/** Parsed SIP Request exposed to JavaScript. */
export declare class JsSipRequest {
  get method(): string
  get uri(): string
  get callId(): string | null
  toBytes(): Buffer
}

/** Parsed SIP Response exposed to JavaScript. */
export declare class JsSipResponse {
  get statusCode(): number
  get reasonPhrase(): string
  get callId(): string | null
  isSuccess(): boolean
  toBytes(): Buffer
}

/** Parsed SDP Session Description exposed to JavaScript. */
export declare class JsSessionDescription {
  get codecs(): Array<string>
  get address(): string | null
  toBytes(): Buffer
}

export type SipUserAgentEvent =
  | { type: 'IncomingCall'; callId: string; from: string; to: string; sdp?: Buffer }
  | { type: 'CallRinging'; callId: string }
  | { type: 'CallAnswered'; callId: string }
  | { type: 'CallHungUp'; callId: string }
  | { type: 'CallFailed'; callId: string; code: number; reason: string }
  | { type: 'Registered'; aor: string }
  | { type: 'RegistrationFailed'; aor: string; code: number; reason: string }
  | { type: 'AudioFrame'; callId: string; payloadType: number; sequenceNumber: number; timestamp: number; payload: Buffer }
  | { type: 'MessageReceived'; from: string; to: string; body: string }

/** UserAgent engine for Node.js (zero C compiler, pure-Rust core). */
export declare class NodeUserAgent {
  constructor(bindAddr: string)
  get localAddr(): string
  setPublicIp(ip: string): void
  discoverPublicIp(stunServer: string): string
  sendOptions(targetUri: string): string
  sendMessage(targetUri: string, text: string): string
  makeCall(targetUri: string, sdp?: Buffer | undefined | null): string
  makeCallWithAuth(
    targetUri: string,
    sdp?: Buffer | undefined | null,
    username?: string | undefined | null,
    password?: string | undefined | null
  ): string
  answer(callId: string, sdp?: Buffer | undefined | null): void
  reject(callId: string, statusCode: number): void
  hangup(callId: string): void
  cancel(callId: string): void
  hold(callId: string): void
  resume(callId: string): void
  transfer(callId: string, targetUri: string): void
  register(registrar: string, aor: string, username: string, password: string, expiry: number): void
  sendAudioFrame(callId: string, payload: Buffer, samplesCount: number): void
  sendPcmAudio(callId: string, pcmSamples: Array<number>, sampleRate: number): void
  sendDtmf(callId: string, digit: string, durationMs: number): void
  pollEvent(): SipUserAgentEvent | null
}

/** Multi-IP SIP registrar & proxy router (Kamailio-style, zero global singletons). */
export declare class NodeSipEngine {
  constructor()
  addUdpListener(bindAddr: string): string
  listenerAddrs(): Array<string>
  registerLocation(aor: string, contactAddr: string): void
  lookupLocation(aor: string): string | null
}

export interface RelayAudioTapEvent {
  sessionId: string
  leg: 'a' | 'b'
  payloadType: number
  sequenceNumber: number
  payload: Buffer
}

/** Bidirectional symmetric RTP relay with live Voice AI audio tapping (RTPEngine-style). */
export declare class NodeMediaRelay {
  constructor(sessionId: string, bindIp: string)
  get aLegAddr(): string
  get bLegAddr(): string
  setPeers(aPeer?: string | undefined | null, bPeer?: string | undefined | null): void
  pollTapEvent(): RelayAudioTapEvent | null
}

const { EventEmitter } = require('events');
const { NodeUserAgent } = require('./index.js');

/**
 * Opt-in EventEmitter wrapper around NodeUserAgent.
 * Emits: IncomingCall, CallRinging, CallAnswered, CallHungUp, CallFailed,
 *        Registered, RegistrationFailed, AudioFrame.
 */
class AsyncUserAgent extends EventEmitter {
  constructor(bindAddr = '0.0.0.0:0', pollIntervalMs = 10) {
    super();
    this.ua = new NodeUserAgent(bindAddr);
    this.pollIntervalMs = pollIntervalMs;
    this._timer = null;
  }

  get localAddr() {
    return this.ua.localAddr;
  }

  start() {
    if (this._timer) return this;
    this._timer = setInterval(() => {
      let event;
      while ((event = this.ua.pollEvent())) {
        this.emit(event.type, event);
        this.emit('event', event);
      }
    }, this.pollIntervalMs);
    if (this._timer.unref) this._timer.unref();
    return this;
  }

  stop() {
    if (this._timer) {
      clearInterval(this._timer);
      this._timer = null;
    }
  }

  setPublicIp(ip) { return this.ua.setPublicIp(ip); }
  discoverPublicIp(stunServer) { return this.ua.discoverPublicIp(stunServer); }
  sendOptions(targetUri) { return this.ua.sendOptions(targetUri); }
  makeCall(targetUri, sdp = null) { return this.ua.makeCall(targetUri, sdp); }
  makeCallWithAuth(targetUri, sdp, username, password) {
    return this.ua.makeCallWithAuth(targetUri, sdp, username, password);
  }
  answer(callId, sdp = null) { return this.ua.answer(callId, sdp); }
  reject(callId, statusCode) { return this.ua.reject(callId, statusCode); }
  hangup(callId) { return this.ua.hangup(callId); }
  cancel(callId) { return this.ua.cancel(callId); }
  hold(callId) { return this.ua.hold(callId); }
  resume(callId) { return this.ua.resume(callId); }
  transfer(callId, targetUri) { return this.ua.transfer(callId, targetUri); }
  register(registrar, aor, username, password, expiry) {
    return this.ua.register(registrar, aor, username, password, expiry);
  }
  sendAudioFrame(callId, payload, samplesCount) {
    return this.ua.sendAudioFrame(callId, payload, samplesCount);
  }
  sendPcmAudio(callId, pcmSamples, sampleRate) {
    return this.ua.sendPcmAudio(callId, pcmSamples, sampleRate);
  }
  sendDtmf(callId, digit, durationMs) {
    return this.ua.sendDtmf(callId, digit, durationMs);
  }
}

module.exports = { AsyncUserAgent };

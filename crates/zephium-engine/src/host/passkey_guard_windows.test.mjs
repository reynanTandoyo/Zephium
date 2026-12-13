// Fork (T-780): behaviour tests for passkey_guard_windows.js. Run by the
// Rust test `windows_native_passkey_guard_behaviour` with the passkey-upgrade
// guard's source as the first argument, so both guards run in install order.
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {test} from 'node:test';
import vm from 'node:vm';

const guard = readFileSync(new URL('./passkey_guard_windows.js', import.meta.url), 'utf8');
const upgradeGuard = process.argv[2] ?? '';
const publicKey = Object.freeze({challenge: new Uint8Array([1]), rp: {id: 'example.test'}});
const native = 'native credential';
const managed = 'credential from the manager';

// A page world with WebView2's WebAuthn surface. Every call that reaches the
// native methods is recorded: for a `publicKey` request it would open the
// Windows "Choose a passkey" dialog.
function page() {
  const reached = [];
  class CredentialsContainer {
    get(options) { return this.request('get', options); }
    create(options) { return this.request('create', options); }
  }
  Object.defineProperty(CredentialsContainer.prototype, 'request', {value(kind, options) {
    try {
      assert.equal(this, credentials);
      // WebIDL reads the dictionary once, in order, before any IPC.
      const entry = {kind};
      for (const key of ['mediation', 'password', 'publicKey', 'signal']) {
        entry[key] = options == null ? undefined : options[key];
      }
      reached.push(entry);
      return Promise.resolve(native);
    } catch (error) { return Promise.reject(error); }
  }});
  const credentials = new CredentialsContainer();
  class PublicKeyCredential {
    static isUserVerifyingPlatformAuthenticatorAvailable() { return Promise.resolve(true); }
    static isConditionalMediationAvailable() { return Promise.resolve(true); }
    static getClientCapabilities() {
      return Promise.resolve({conditionalCreate: true, conditionalGet: true, hybridTransport: true});
    }
  }
  const context = vm.createContext({
    CredentialsContainer, PublicKeyCredential, DOMException, AbortController, AbortSignal,
    EventTarget, navigator: {credentials}
  });
  if (upgradeGuard) vm.runInContext(upgradeGuard, context);
  vm.runInContext(guard, context);
  return {context, credentials, CredentialsContainer, PublicKeyCredential, reached};
}

// Bitwarden's MAIN-world fido2 page script (apps/browser/src/autofill/fido2/
// content/fido2-page-script.ts), reduced to how it wraps navigator.credentials:
// it binds the methods it finds as "the browser", replaces them on the
// instance, calls the browser on a requested fallback and races the browser
// against its own offer for conditional sign-in.
const bitwarden = `'use strict';
globalThis.manager = (() => {
  const BrowserPublicKeyCredential = globalThis.PublicKeyCredential;
  const browserNativeWebauthnSupport = BrowserPublicKeyCredential != undefined;
  let browserNativeWebauthnPlatformAuthenticatorSupport = false;
  const platformChecked = BrowserPublicKeyCredential.isUserVerifyingPlatformAuthenticatorAvailable()
    .then(available => {
      browserNativeWebauthnPlatformAuthenticatorSupport = available;
      if (!available) {
        globalThis.PublicKeyCredential.isUserVerifyingPlatformAuthenticatorAvailable = () =>
          Promise.resolve(true);
      }
    });
  const browserCredentials = {
    create: navigator.credentials.create.bind(navigator.credentials),
    get: navigator.credentials.get.bind(navigator.credentials),
  };
  const state = {platformChecked, respond: null, requests: [], fallbacks: 0};
  const request = (data, signal) => new Promise((resolve, reject) => {
    state.requests.push({data, signal});
    state.respond = {resolve, reject};
  });
  const isWebauthnCall = options => options != null && 'publicKey' in options;
  navigator.credentials.create = async function createWebAuthnCredential(options) {
    if (!isWebauthnCall(options)) return await browserCredentials.create(options);
    const platform = options?.publicKey?.authenticatorSelection?.authenticatorAttachment === 'platform';
    const fallbackSupported = (platform && browserNativeWebauthnPlatformAuthenticatorSupport) ||
      (!platform && browserNativeWebauthnSupport);
    try {
      return await request({kind: 'create', fallbackSupported}, options?.signal);
    } catch (error) {
      if (fallbackSupported && error instanceof Object && 'fallbackRequested' in error && error.fallbackRequested) {
        state.fallbacks++;
        return await browserCredentials.create(options);
      }
      throw error;
    }
  };
  navigator.credentials.get = async function getWebAuthnCredential(options) {
    if (!isWebauthnCall(options)) return await browserCredentials.get(options);
    const abortSignal = options?.signal || new AbortController().signal;
    const fallbackSupported = browserNativeWebauthnSupport;
    if (options?.mediation && options.mediation === 'conditional') {
      const internal = [new AbortController(), new AbortController()];
      const bitwardenResponse = async controller => {
        try { return await request({kind: 'get', conditional: true}, controller.signal); } catch {}
      };
      const browserResponse = controller => browserCredentials.get({...options, signal: controller.signal});
      const abortListener = () => internal.forEach(controller => controller.abort());
      abortSignal.addEventListener('abort', abortListener);
      const response = await Promise.race([bitwardenResponse(internal[0]), browserResponse(internal[1])]);
      abortSignal.removeEventListener('abort', abortListener);
      internal.forEach(controller => controller.abort());
      return response ?? null;
    }
    try {
      return await request({kind: 'get', fallbackSupported}, options?.signal);
    } catch (error) {
      if (fallbackSupported && error instanceof Object && 'fallbackRequested' in error && error.fallbackRequested) {
        state.fallbacks++;
        return await browserCredentials.get(options);
      }
      throw error;
    }
  };
  // Created here, in the page world, as Bitwarden's messenger would.
  state.fallback = () => state.respond.reject({fallbackRequested: true});
  state.destroy = () => {
    navigator.credentials.create = browserCredentials.create;
    navigator.credentials.get = browserCredentials.get;
  };
  return state;
})();`;

function withBitwarden() {
  const fixture = page();
  vm.runInContext(bitwarden, fixture.context);
  return {...fixture, manager: fixture.context.manager};
}

const tick = () => new Promise(resolve => setImmediate(resolve));
async function pending(promise) {
  let settled = false;
  promise.then(() => { settled = true; }, () => { settled = true; });
  await tick();
  return !settled;
}
const notAllowed = error => error instanceof DOMException && error.name === 'NotAllowedError';

test('passkey sign-in and creation are refused like a cancelled request and never reach WebView2', async () => {
  const {credentials, CredentialsContainer, reached} = page();
  for (const mediation of [undefined, 'optional', 'required', 'silent', 'immediate']) {
    await assert.rejects(credentials.get(Object.freeze({mediation, publicKey})), notAllowed);
  }
  const platform = {...publicKey, authenticatorSelection: {authenticatorAttachment: 'platform'}};
  for (const mediation of [undefined, 'required', 'conditional']) {
    await assert.rejects(credentials.create(Object.freeze({mediation, publicKey: platform})), notAllowed);
  }
  // Reflection, bound copies and the prototype all lead to the same guard.
  await assert.rejects(Reflect.apply(CredentialsContainer.prototype.get, credentials, [{publicKey}]), notAllowed);
  await assert.rejects(credentials.create.bind(credentials)({publicKey}), notAllowed);
  // A malformed `publicKey` never reaches native validation (and its UI) either.
  await assert.rejects(credentials.get({publicKey: 42}), notAllowed);
  assert.deepEqual(reached, []);
});

test('requests without publicKey keep their native behaviour and cannot switch to WebAuthn', async () => {
  const {credentials, reached} = page();
  assert.equal(await credentials.get(), native);
  assert.equal(await credentials.get(undefined), native);
  assert.equal(await credentials.get({password: true, mediation: 'optional'}), native);
  assert.equal(await credentials.create({password: {id: 'person'}}), native);
  assert.deepEqual(reached.map(entry => [entry.kind, entry.password, entry.publicKey]), [
    ['get', undefined, undefined], ['get', undefined, undefined],
    ['get', true, undefined], ['create', {id: 'person'}, undefined]
  ]);
  // A getter that first answers undefined and then a key must not reach WebAuthn.
  let reads = 0;
  const flip = {password: true, get publicKey() { reads++; return reads > 1 ? publicKey : undefined; }};
  assert.equal(await credentials.get(flip), native);
  assert.equal(reads, 1);
  assert.equal(reached.at(-1).publicKey, undefined);
  assert.equal(reached.at(-1).password, true);
});

test('each member is read once and malformed members reject asynchronously', async () => {
  const {credentials, reached} = page();
  let publicKeyReads = 0, mediationReads = 0, conversions = 0;
  const options = Object.freeze({
    get publicKey() { publicKeyReads++; return publicKey; },
    get mediation() { mediationReads++; return {toString() { conversions++; return 'required'; }}; }
  });
  await assert.rejects(credentials.get(options), notAllowed);
  assert.deepEqual([publicKeyReads, mediationReads, conversions], [1, 1, 1]);
  const failure = new Error('page getter');
  const throwing = credentials.get({get publicKey() { throw failure; }});
  assert.equal(typeof throwing.then, 'function', 'a page getter never throws synchronously');
  await assert.rejects(throwing, error => error === failure);
  await assert.rejects(credentials.get({publicKey, get mediation() { throw failure; }}), error => error === failure);
  await assert.rejects(credentials.get({publicKey, mediation: Symbol('conditional')}), {name: 'TypeError'});
  for (const signal of [null, {}, 'signal']) {
    await assert.rejects(credentials.get({publicKey, signal}), {name: 'TypeError'});
    await assert.rejects(credentials.create({publicKey, signal}), {name: 'TypeError'});
  }
  assert.deepEqual(reached, []);
});

test('an aborted signal rejects with its reason', async () => {
  const {credentials, reached} = page();
  const controller = new AbortController();
  const reason = new Error('page aborted');
  controller.abort(reason);
  for (const mediation of [undefined, 'conditional']) {
    await assert.rejects(credentials.get({publicKey, mediation, signal: controller.signal}), error => error === reason);
  }
  await assert.rejects(credentials.create({publicKey, signal: controller.signal}), error => error === reason);
  assert.deepEqual(reached, []);
});

test('conditional sign-in waits off WebView2 until its signal aborts', async () => {
  const {credentials, reached} = page();
  const controller = new AbortController();
  const request = credentials.get({publicKey, mediation: 'conditional', signal: controller.signal});
  assert.ok(await pending(request), 'conditional sign-in must not settle by itself');
  controller.abort();
  await assert.rejects(request, {name: 'AbortError'});
  assert.ok(await pending(credentials.get({publicKey, mediation: 'conditional'})));
  assert.deepEqual(reached, []);
});

test('no platform authenticator is offered, but conditional mediation stays available', async () => {
  const {PublicKeyCredential} = page();
  assert.equal(await PublicKeyCredential.isUserVerifyingPlatformAuthenticatorAvailable(), false);
  assert.equal(await PublicKeyCredential.isConditionalMediationAvailable(), true);
  const capabilities = await PublicKeyCredential.getClientCapabilities();
  assert.equal(capabilities.conditionalGet, true);
  assert.equal(capabilities.conditionalCreate, upgradeGuard ? false : true);
  const descriptor = Object.getOwnPropertyDescriptor(PublicKeyCredential, 'isUserVerifyingPlatformAuthenticatorAvailable');
  assert.equal(descriptor.writable, true, 'a manager may replace it');
});

test('the guarded members keep native attributes and hide the guard', () => {
  const {CredentialsContainer, PublicKeyCredential} = page();
  for (const [owner, name] of [
    [CredentialsContainer.prototype, 'get'], [CredentialsContainer.prototype, 'create'],
    [PublicKeyCredential, 'isUserVerifyingPlatformAuthenticatorAvailable']
  ]) {
    const descriptor = Object.getOwnPropertyDescriptor(owner, name);
    assert.equal(descriptor.writable, true);
    assert.equal(typeof descriptor.value, 'function');
    const source = Function.prototype.toString.call(descriptor.value);
    assert.match(source, /\[native code\]/);
    assert.doesNotMatch(source, /NotAllowedError/);
  }
});

test('Bitwarden installed above the guard: its own passkey flow works, its browser fallback is refused', async () => {
  const {credentials, PublicKeyCredential, manager, reached} = withBitwarden();
  await manager.platformChecked;
  // Its strict-mode polyfill assignment succeeds, so sites still see a platform option.
  assert.equal(await PublicKeyCredential.isUserVerifyingPlatformAuthenticatorAvailable(), true);

  // The person picks a passkey in Bitwarden's popout.
  const signIn = credentials.get({publicKey});
  await tick();
  assert.equal(manager.requests.at(-1).data.fallbackSupported, true);
  manager.respond.resolve(managed);
  assert.equal(await signIn, managed);

  // The person closes the popout: Bitwarden falls back to the browser.
  const closed = credentials.get({publicKey});
  await tick();
  manager.fallback();
  await assert.rejects(closed, notAllowed);
  assert.equal(manager.fallbacks, 1);

  // Creation: the fallback is refused too.
  const created = credentials.create({publicKey});
  await tick();
  manager.fallback();
  await assert.rejects(created, notAllowed);

  // A platform-only creation is not even offered a browser fallback.
  const platform = credentials.create({publicKey: {...publicKey, authenticatorSelection: {authenticatorAttachment: 'platform'}}});
  await tick();
  assert.equal(manager.requests.at(-1).data.fallbackSupported, false);
  manager.fallback();
  await assert.rejects(platform, error => error.fallbackRequested === true);

  // Non-WebAuthn calls still pass straight through Bitwarden and the guard.
  assert.equal(await credentials.get({password: true}), native);
  assert.equal(reached.filter(entry => entry.publicKey !== undefined).length, 0);
  assert.equal(reached.length, 1);
});

test('Bitwarden conditional sign-in: its inline offer wins the race and the browser side never opens', async () => {
  const {credentials, manager, reached} = withBitwarden();
  const site = new AbortController();
  const autofill = credentials.get({publicKey, mediation: 'conditional', signal: site.signal});
  await tick();
  assert.ok(await pending(autofill), 'the guard must not end Bitwarden\'s race early');
  assert.equal(manager.requests.at(-1).data.conditional, true);
  manager.respond.resolve(managed);
  assert.equal(await autofill, managed);

  // The site aborts its autofill request (e.g. the person typed a password).
  const second = new AbortController();
  const abandoned = credentials.get({publicKey, mediation: 'conditional', signal: second.signal});
  await tick();
  assert.ok(await pending(abandoned));
  second.abort();
  await assert.rejects(abandoned, {name: 'AbortError'});
  assert.deepEqual(reached, []);
});

test('Bitwarden disconnecting restores the guard, not native WebAuthn', async () => {
  const {credentials, manager, reached} = withBitwarden();
  manager.destroy();
  await assert.rejects(credentials.get({publicKey}), notAllowed);
  await assert.rejects(credentials.create({publicKey}), notAllowed);
  assert.deepEqual(reached, []);
});

test('the passkey-upgrade guard keeps working underneath', async () => {
  if (!upgradeGuard) return;
  const {credentials, reached} = page();
  // Conditional creation without publicKey still meets the upgrade guard.
  await assert.rejects(credentials.create({mediation: 'conditional', password: {id: 'person'}}), {name: 'NotSupportedError'});
  assert.equal(await credentials.create({mediation: 'optional', password: {id: 'person'}}), native);
  assert.equal(reached.length, 1);
  assert.equal(reached[0].mediation, 'optional');
});

test('documents without WebAuthn are left alone', () => {
  vm.runInNewContext(guard, {});
  vm.runInNewContext(guard, {CredentialsContainer: class {}});
  vm.runInNewContext(guard, {PublicKeyCredential: class {}});
});

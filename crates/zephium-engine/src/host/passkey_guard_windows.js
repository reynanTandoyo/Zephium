// Fork (T-780, DEC-082): on Windows, WebView2's own WebAuthn opens the
// Windows Security "Choose a passkey" dialog (CredentialUIBroker). It is
// modal on Zephium's window, outlives the tab and cannot be closed by
// Zephium, so passkeys go only through the password manager extension.
//
// This page-world document-start script runs before every page script and
// before extension MAIN-world content scripts (WebView2 runs it when the
// window object is created, before <html> exists). A manager such as
// Bitwarden binds `navigator.credentials.get/create` to call "the browser"
// when the person picks its fallback; that binding is this guard, so the
// fallback is refused like a cancelled request, while the manager's own
// passkey flow never calls it. Calls without `publicKey` (passwords, FedCM,
// OTP) keep their native behaviour.
(() => {
  'use strict';
  const container = globalThis.CredentialsContainer?.prototype;
  const credential = globalThis.PublicKeyCredential;
  if (!container || !credential) return; // Insecure documents have no WebAuthn.
  const apply = Reflect.apply;
  const read = Reflect.get;
  const describe = Object.getOwnPropertyDescriptor;
  const define = Object.defineProperty;
  const NativeProxy = Proxy;
  const NativePromise = Promise;
  const Exception = DOMException;
  const InvalidType = TypeError;
  const toString = String;
  const signals = globalThis.AbortSignal?.prototype;
  const aborted = signals && describe(signals, 'aborted')?.get;
  const reason = signals && describe(signals, 'reason')?.get;
  const listen = globalThis.EventTarget?.prototype?.addEventListener;
  const MESSAGE = 'The operation either timed out or was not allowed. ' +
    'See: https://www.w3.org/TR/webauthn-2/#sctn-privacy-considerations-client.';
  const isObject = value =>
    value !== null && (typeof value === 'object' || typeof value === 'function');
  const rejected = error => new NativePromise((_resolve, reject) => reject(error));

  // Settles like a native request the person cancelled. Each member is read
  // once; a throwing getter or a malformed member rejects, as WebIDL would.
  // Conditional sign-in (passkey autofill) waits, as natively, until its
  // signal aborts: Bitwarden races it against its own inline offer, so an
  // early refusal would end the race before the person picks a passkey.
  const refuse = (options, conditionalAllowed) => new NativePromise((_resolve, reject) => {
    let conditional = false;
    if (conditionalAllowed) {
      const mediation = read(options, 'mediation', options);
      if (typeof mediation === 'symbol') throw new InvalidType('Invalid mediation.');
      conditional = mediation !== undefined && toString(mediation) === 'conditional';
    }
    const signal = read(options, 'signal', options);
    if (signal !== undefined && typeof aborted === 'function' && typeof reason === 'function') {
      // A value that is not an AbortSignal throws here: a TypeError, as natively.
      if (apply(aborted, signal, [])) return reject(apply(reason, signal, []));
      if (conditional && typeof listen === 'function') {
        apply(listen, signal, ['abort', () => reject(apply(reason, signal, []))]);
      }
    }
    if (!conditional) reject(new Exception(MESSAGE, 'NotAllowedError'));
  });

  const guard = (name, conditionalAllowed) => {
    const native = describe(container, name);
    if (typeof native?.value !== 'function') return;
    // Keep the native attributes: managers assign their wrapper on the
    // `navigator.credentials` instance, which needs a writable prototype
    // member. The native function stays out of reach inside the proxy.
    define(container, name, {...native, value: new NativeProxy(native.value, {
      apply(target, receiver, args) {
        const options = args[0];
        if (!isObject(options)) return apply(target, receiver, args);
        let publicKey;
        try {
          publicKey = read(options, 'publicKey', options);
        } catch (error) {
          return rejected(error);
        }
        if (publicKey !== undefined) return refuse(options, conditionalAllowed);
        // A getter must not turn into WebAuthn on the native second read.
        args[0] = new NativeProxy({}, {
          get(_target, key) {
            return key === 'publicKey' ? undefined : read(options, key, options);
          }
        });
        return apply(target, receiver, args);
      }
    })});
  };
  guard('get', true);
  guard('create', false);

  // No platform authenticator is reachable, so sites do not offer to make a
  // passkey "on this device". Bitwarden reads this once and, seeing false,
  // assigns its own `() => Promise.resolve(true)`; the member stays writable
  // so that keeps working. Conditional mediation stays native (true): the
  // guard above keeps it off WebView2, and sites need it to start the
  // autofill request that the manager answers.
  const platform = describe(credential, 'isUserVerifyingPlatformAuthenticatorAvailable');
  if (typeof platform?.value === 'function') {
    define(credential, 'isUserVerifyingPlatformAuthenticatorAvailable', {...platform,
      value: new NativeProxy(platform.value, {
        apply() {
          return new NativePromise(resolve => resolve(false));
        }
      })
    });
  }
})();

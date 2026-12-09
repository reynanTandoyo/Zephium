// WebView2 omits `chrome.privacy`, while Zephium already disables native
// password saving and general autofill on every WebView2 controller.
(() => {
  if (typeof location !== 'undefined' && location.protocol !== 'chrome-extension:') return;
  if (typeof chrome === 'undefined' || chrome.privacy || !chrome.runtime) return;

  const STORAGE_KEY = '__zephium_privacy_overrides';
  const storage = chrome.storage?.local;
  const fallback = Object.create(null);
  const settings = new Map();

  const loadOverrides = () => {
    if (!storage?.get) return Promise.resolve({...fallback});
    return new Promise(resolve => {
      try {
        storage.get([STORAGE_KEY], items => {
          void chrome.runtime?.lastError;
          const stored = items && typeof items[STORAGE_KEY] === 'object' && items[STORAGE_KEY] !== null
            ? items[STORAGE_KEY]
            : {};
          resolve({...stored});
        });
      } catch {
        resolve({...fallback});
      }
    });
  };

  const saveOverrides = next => {
    for (const key of Object.keys(fallback)) delete fallback[key];
    Object.assign(fallback, next);
    if (!storage?.set) return Promise.resolve();
    return new Promise(resolve => {
      try {
        storage.set({[STORAGE_KEY]: next}, () => {
          void chrome.runtime?.lastError;
          resolve();
        });
      } catch {
        resolve();
      }
    });
  };

  const withCallback = (promise, callback) => {
    if (typeof callback !== 'function') return promise;
    promise.then(value => callback(value), () => callback());
  };

  const setting = (name, defaultValue) => {
    const listeners = new Set();
    const emit = details => {
      for (const listener of [...listeners]) {
        try {
          listener(details);
        } catch {
          // Keep notifying remaining listeners.
        }
      }
    };
    const read = async () => {
      const overrides = await loadOverrides();
      const hasOverride = Object.prototype.hasOwnProperty.call(overrides, name);
      return {
        value: hasOverride ? Boolean(overrides[name]) : defaultValue,
        levelOfControl: hasOverride
          ? 'controlled_by_this_extension'
          : 'controllable_by_this_extension',
      };
    };
    const entry = {
      defaultValue,
      emit,
      api: {
        get: (details, callback) => {
          if (typeof details === 'function') callback = details;
          return withCallback(read(), callback);
        },
        set: (details, callback) =>
          withCallback(
            (async () => {
              const nextValue = Boolean(details && details.value);
              const overrides = await loadOverrides();
              overrides[name] = nextValue;
              await saveOverrides(overrides);
              emit({value: nextValue, levelOfControl: 'controlled_by_this_extension'});
            })(),
            callback,
          ),
        clear: (details, callback) => {
          if (typeof details === 'function') callback = details;
          return withCallback(
            (async () => {
              const overrides = await loadOverrides();
              delete overrides[name];
              await saveOverrides(overrides);
              emit({value: defaultValue, levelOfControl: 'controllable_by_this_extension'});
            })(),
            callback,
          );
        },
        onChange: {
          addListener: fn => { if (typeof fn === 'function') listeners.add(fn); },
          removeListener: fn => listeners.delete(fn),
          hasListener: fn => listeners.has(fn),
        },
      },
    };
    settings.set(name, entry);
    return entry.api;
  };

  chrome.storage?.onChanged?.addListener?.((changes, area) => {
    if (area !== 'local' || !changes?.[STORAGE_KEY]) return;
    const next = changes[STORAGE_KEY].newValue || {};
    const prev = changes[STORAGE_KEY].oldValue || {};
    for (const [name, entry] of settings) {
      const hadPrev = Object.prototype.hasOwnProperty.call(prev, name);
      const hasNext = Object.prototype.hasOwnProperty.call(next, name);
      const prevVal = hadPrev ? Boolean(prev[name]) : entry.defaultValue;
      const nextVal = hasNext ? Boolean(next[name]) : entry.defaultValue;
      if (hadPrev !== hasNext || prevVal !== nextVal) {
        entry.emit({
          value: nextVal,
          levelOfControl: hasNext ? 'controlled_by_this_extension' : 'controllable_by_this_extension',
        });
      }
    }
  });

  chrome.privacy = {
    services: {
      passwordSavingEnabled: setting('services.passwordSavingEnabled', false),
      autofillEnabled: setting('services.autofillEnabled', false),
      autofillAddressEnabled: setting('services.autofillAddressEnabled', false),
      autofillCreditCardEnabled: setting('services.autofillCreditCardEnabled', false),
    },
  };

  // WebView2 hangs forever on `chrome.permissions.request({ permissions: ['privacy'] })`
  // because it has no native `privacy` permission prompt. Since Zephium already
  // enforces native autofill/password-saving off, treat `privacy` as granted.
  const perms = chrome.permissions;
  if (perms?.contains && perms?.request) {
    const origContains = perms.contains.bind(perms);
    const origRequest = perms.request.bind(perms);
    const splitPrivacy = query => {
      const list = Array.isArray(query?.permissions) ? query.permissions : [];
      const hasPrivacy = list.includes('privacy');
      if (!hasPrivacy) return {hasPrivacy: false, rest: query};
      const restPerms = list.filter(p => p !== 'privacy');
      const rest = {...query, permissions: restPerms};
      const hasOther = restPerms.length > 0 || (Array.isArray(query?.origins) && query.origins.length > 0);
      return {hasPrivacy: true, hasOther, rest};
    };
    const wrapPermCall = orig => function (query, callback) {
      const {hasPrivacy, hasOther, rest} = splitPrivacy(query);
      if (!hasPrivacy) return Reflect.apply(orig, this, [query, callback]);
      const p = hasOther
        ? new Promise((resolve, reject) => {
            try {
              const maybe = orig(rest, res => {
                if (chrome.runtime?.lastError) reject(new Error(chrome.runtime.lastError.message));
                else resolve(Boolean(res));
              });
              if (maybe && typeof maybe.then === 'function') maybe.then(resolve, reject);
            } catch (e) {
              reject(e);
            }
          })
        : Promise.resolve(true);
      return withCallback(p, callback);
    };
    perms.contains = wrapPermCall(origContains);
    perms.request = wrapPermCall(origRequest);
  }
})();

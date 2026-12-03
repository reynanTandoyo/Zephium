import { commands, type OAuthProviderV1 } from "./bindings";

let known: Promise<ReadonlySet<OAuthProviderV1>> | null = null;

/**
 * Which providers have a sign-in client built into this copy of Zephium
 * (names only; the ID and secret never leave native code). A failed ask counts
 * as "none" and is asked again next time, so the form falls back to the
 * person's own client ID.
 */
export function builtInProviders(): Promise<ReadonlySet<OAuthProviderV1>> {
  known ??= (async () => {
    try {
      const names = await commands.oauthBuiltinProviders();
      return new Set<OAuthProviderV1>(Array.isArray(names) ? names : []);
    } catch {
      known = null;
      return new Set<OAuthProviderV1>();
    }
  })();
  return known;
}

/** Forgets the answer (tests only). */
export function resetBuiltInProviders(): void {
  known = null;
}

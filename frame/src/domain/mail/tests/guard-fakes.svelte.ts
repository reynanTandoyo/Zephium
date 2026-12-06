/** Reactive stand-ins for the preference, profile and tab state the guard watches. */
export const fakes = $state({
  mailEnabled: "true",
  inPrivate: false,
  profileId: "p1" as string | null,
  profileKind: "persistent" as string,
});

export const preferencesFake = {
  value: (key: string) => (key === "mail.enabled" ? fakes.mailEnabled : ""),
};

export const profilesFake = {
  retain: () => Promise.resolve(),
  inPrivate: () => fakes.inPrivate,
};

export const tabsFake = {
  profile: () =>
    fakes.profileId === null ? null : { id: fakes.profileId, kind: fakes.profileKind },
};

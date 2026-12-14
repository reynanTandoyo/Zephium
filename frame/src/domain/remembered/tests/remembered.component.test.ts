import { expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";

const native = await vi.hoisted(async () =>
  (await import("$shared/testing/remembered-native")).createRememberedNative(),
);
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({ settingGet: native.get, settingSet: native.set });
});

import Probe from "./RememberedProbe.svelte";

test("a view shows the default at first, then updates when the stored value arrives", async () => {
  let arrive: (value: string) => void = () => {};
  native.get.mockImplementationOnce(
    () =>
      new Promise<string | null>((resolve) => {
        arrive = resolve;
      }),
  );
  const screen = await render(Probe, { name: "zephium.rail.tabs-fold.v1" });
  await expect.element(screen.getByTestId("value")).toHaveTextContent("default");
  arrive(JSON.stringify({ "zephium.rail.tabs-fold.v1": "folded" }));
  await expect.element(screen.getByTestId("value")).toHaveTextContent("folded");
});

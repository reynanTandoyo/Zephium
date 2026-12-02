import "$styles/global.css";
import { afterEach, expect, test } from "vitest";
import { render } from "vitest-browser-svelte";
import SegmentedControl from "$shared/ui/SegmentedControl";

const sizes = ["12", "13", "14", "15", "16", "17", "18"];

afterEach(() => document.documentElement.removeAttribute("data-font-size"));

// The interface size picker must hold its labels at every size: the control
// grows with the text and every label sits in the middle of its segment.
test("the interface size picker holds and centres its labels at every size", async () => {
  for (const size of sizes) {
    document.documentElement.dataset.fontSize = size;
    const screen = await render(SegmentedControl, {
      label: "Interface size",
      size: "compact",
      value: size,
      options: sizes.map((value) => ({ value, label: value })),
    });
    const group = screen.container.querySelector<HTMLElement>(".segmented")!;
    const box = group.getBoundingClientRect();
    for (const text of group.querySelectorAll<HTMLElement>(".text")) {
      expect(text.scrollHeight, `size ${size}`).toBeLessThanOrEqual(text.clientHeight + 1);
      const at = text.getBoundingClientRect();
      expect(at.top, `size ${size}`).toBeGreaterThanOrEqual(box.top);
      expect(at.bottom, `size ${size}`).toBeLessThanOrEqual(box.bottom);
      const above = at.top - box.top;
      const below = box.bottom - at.bottom;
      expect(Math.abs(above - below), `size ${size} centred`).toBeLessThanOrEqual(2);
    }
    await screen.unmount();
  }
});

import "$styles/global.css";
import { afterEach, expect, test } from "vitest";
import { cleanup, render } from "vitest-browser-svelte";
import CalendarTitle from "../components/CalendarTitle.svelte";

// T-761: the toolbar title shows the longest of its forms that fits, never a cut one.
const FORMS = ["7 – 13 Dec 2026", "7 – 13 Dec"];

afterEach(() => cleanup());

async function titleIn(width: number, forms: readonly string[] = FORMS) {
  const screen = await render(CalendarTitle, { forms });
  screen.container.style.cssText = `inline-size:${width}px`;
  const heading = screen.container.querySelector<HTMLElement>("h1")!;
  return { screen, heading };
}

const whole = (heading: HTMLElement) => heading.scrollWidth <= heading.clientWidth;

test("with room the full range stands, with no tooltip of its own", async () => {
  const { heading } = await titleIn(800);
  await expect.poll(() => heading.textContent).toBe(FORMS[0]);
  expect(whole(heading)).toBe(true);
  expect(heading.getAttribute("aria-label")).toBe(FORMS[0]);
  expect(heading.hasAttribute("title")).toBe(false);
});

test("short of room it drops the year rather than cutting it, and keeps the full range as its name", async () => {
  // Measure both forms where everything fits, then give the title less than the full one.
  const wide = await titleIn(800);
  const measure = wide.screen.container.querySelectorAll<HTMLElement>(".measure > span");
  const [full, short] = [...measure].map((span) => span.offsetWidth);
  expect(short).toBeLessThan(full!);
  cleanup();
  // The wrapper has 8px of margin on each side.
  const { heading } = await titleIn(Math.floor((full! + short!) / 2) + 16);
  await expect.poll(() => heading.textContent).toBe(FORMS[1]);
  expect(whole(heading)).toBe(true);
  expect(heading.getAttribute("title")).toBe(FORMS[0]);
  expect(heading.getAttribute("aria-label")).toBe(FORMS[0]);
});

test("given more room again it shows the full range again", async () => {
  const { screen, heading } = await titleIn(140);
  await expect.poll(() => heading.textContent).not.toBe(FORMS[0]);
  screen.container.style.cssText = "inline-size:800px";
  await expect.poll(() => heading.textContent).toBe(FORMS[0]);
  expect(heading.hasAttribute("title")).toBe(false);
});

test("where no form fits, the shortest stands and only then is cut", async () => {
  const { heading } = await titleIn(40);
  await expect.poll(() => heading.textContent).toBe(FORMS[1]);
  expect(heading.getAttribute("aria-label")).toBe(FORMS[0]);
});

test("a single form is shown as it is", async () => {
  const { heading } = await titleIn(800, ["2026"]);
  await expect.poll(() => heading.textContent).toBe("2026");
  expect(heading.hasAttribute("title")).toBe(false);
});

test("new forms replace the old ones without reading their widths", async () => {
  const { screen, heading } = await titleIn(800);
  await expect.poll(() => heading.textContent).toBe(FORMS[0]);
  await screen.rerender({ forms: ["December 2026", "Dec 2026"] });
  await expect.poll(() => heading.textContent).toBe("December 2026");
  expect(screen.container.querySelectorAll(".measure > span")).toHaveLength(2);
});

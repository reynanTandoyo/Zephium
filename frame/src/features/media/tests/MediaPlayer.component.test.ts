import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import type { MediaPlayerView } from "$shared/ipc/bindings";
import { emitNativeEvent } from "$shared/testing/native-events";
import { mediaPlayer } from "$domain/media-player";
import MediaPlayer from "../components/MediaPlayer.svelte";

const native = vi.hoisted(() => ({ player: vi.fn(), mute: vi.fn(), settle: vi.fn() }));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({ mediaPlayer: native.player, tabSetMuted: native.mute });
});
vi.mock("$domain/operations", async (original) => ({
  ...(await original<typeof import("$domain/operations")>()),
  settle: native.settle,
}));

function view(overrides: Partial<MediaPlayerView> = {}): MediaPlayerView {
  return {
    tab_id: "tab-1",
    title: "Night Drive",
    artist: "Neon Coast",
    icon: null,
    cover: null,
    duration: 200,
    position: 65,
    rate: 1,
    playing: true,
    waiting: false,
    can_pip: true,
    in_pip: false,
    can_previous: false,
    can_next: false,
    muted: false,
    can_mute: true,
    ...overrides,
  };
}

/** A 64x64 cover of one colour, as native sends it. */
function coverOf(rgba: number[]): string {
  let binary = "";
  for (let index = 0; index < 64 * 64; index += 1) binary += String.fromCharCode(...rgba);
  return btoa(binary);
}

beforeEach(async () => {
  vi.clearAllMocks();
  native.player.mockResolvedValue({ accepted: true, operation_id: "player" });
  native.mute.mockResolvedValue({ accepted: true, operation_id: "mute" });
  native.settle.mockResolvedValue({ outcome: "applied", disposition: null });
  await mediaPlayer.init();
});

afterEach(() => mediaPlayer.dispose());

test("nothing shows until native names a player, and it goes when native says so", async () => {
  const screen = await render(MediaPlayer);
  expect(screen.container.querySelector("section")).toBeNull();
  emitNativeEvent("mediaPlayerChanged", view());
  await expect.element(screen.getByRole("region", { name: "Now playing" })).toBeInTheDocument();
  await expect.element(screen.getByText("Night Drive")).toBeInTheDocument();
  await expect.element(screen.getByText("Neon Coast")).toBeInTheDocument();
  emitNativeEvent("mediaPlayerChanged", null);
  await expect.poll(() => screen.container.querySelector("section")).toBeNull();
});

test("the compact card plays, pauses and mutes its tab", async () => {
  const screen = await render(MediaPlayer);
  emitNativeEvent("mediaPlayerChanged", view());
  await screen.getByRole("button", { name: "Pause", exact: true }).click();
  expect(native.player).toHaveBeenLastCalledWith("tab-1", { kind: "pause" });
  await screen.getByRole("button", { name: "Mute tab" }).click();
  expect(native.mute).toHaveBeenLastCalledWith("tab-1", true);
  emitNativeEvent("mediaPlayerChanged", view({ playing: false, muted: true }));
  await screen.getByRole("button", { name: "Play", exact: true }).click();
  expect(native.player).toHaveBeenLastCalledWith("tab-1", { kind: "play" });
  const unmute = screen.getByRole("button", { name: "Unmute tab" });
  await expect.element(unmute).toHaveAttribute("aria-pressed", "true");
});

test("previous and next show only where the site has them, and press them (T-693)", async () => {
  const screen = await render(MediaPlayer);
  emitNativeEvent("mediaPlayerChanged", view());
  await expect.element(screen.getByRole("button", { name: "Pause", exact: true })).toBeVisible();
  expect(screen.container.querySelector('[aria-label="Previous"]')).toBeNull();
  expect(screen.container.querySelector('[aria-label="Next"]')).toBeNull();
  emitNativeEvent("mediaPlayerChanged", view({ can_previous: true, can_next: true }));
  await screen.getByRole("button", { name: "Next", exact: true }).click();
  expect(native.player).toHaveBeenLastCalledWith("tab-1", { kind: "next" });
  await screen.getByRole("button", { name: "Previous", exact: true }).click();
  expect(native.player).toHaveBeenLastCalledWith("tab-1", { kind: "previous" });
  // The title keeps its room: the card stays within its column.
  const card = screen.getByRole("region", { name: "Now playing" }).element();
  const title = card.querySelector<HTMLElement>("[data-media-title]")!;
  expect(title.getBoundingClientRect().right).toBeLessThanOrEqual(
    card.getBoundingClientRect().right,
  );
});

test("in a 220px sidebar the title and artist keep the card's width on lines of their own (T-750)", async () => {
  const screen = await render(MediaPlayer);
  screen.container.style.width = "220px";
  const longTitle = "Luis Fonsi - Despacito ft. Daddy Yankee (Official Music Video, Remastered)";
  emitNativeEvent(
    "mediaPlayerChanged",
    view({ title: longTitle, artist: "Luis Fonsi", can_previous: true, can_next: true }),
  );
  const region = screen.getByRole("region", { name: "Now playing" });
  await expect.element(region).toBeInTheDocument();
  await expect.element(screen.getByText("Luis Fonsi", { exact: true })).toBeInTheDocument();
  const card = region.element() as HTMLElement;
  const title = card.querySelector<HTMLElement>("[data-media-title]")!;
  const artist = card.querySelector<HTMLElement>(".media-artist")!;
  const controls = card.querySelector<HTMLElement>(".media-head")!;
  expect(title.getBoundingClientRect().width).toBeGreaterThanOrEqual(150);
  expect(artist.getBoundingClientRect().width).toBeGreaterThanOrEqual(150);
  // One line each, cut with an ellipsis and readable in full on hover.
  for (const line of [title, artist]) {
    const style = getComputedStyle(line);
    expect(style.whiteSpace).toBe("nowrap");
    expect(style.textOverflow).toBe("ellipsis");
    expect(line.getBoundingClientRect().height).toBe(16);
  }
  expect(title.scrollWidth).toBeGreaterThan(title.clientWidth);
  expect(title.getAttribute("title")).toBe(longTitle);
  // The text sits above the controls and never beside them.
  expect(title.getBoundingClientRect().bottom).toBeLessThanOrEqual(
    controls.getBoundingClientRect().top,
  );
});

test("the card keeps its height with or without an artist, and between tracks (T-750)", async () => {
  const screen = await render(MediaPlayer);
  screen.container.style.width = "220px";
  emitNativeEvent("mediaPlayerChanged", view());
  const region = screen.getByRole("region", { name: "Now playing" });
  await expect.element(region).toBeInTheDocument();
  await expect.element(screen.getByText("Neon Coast")).toBeInTheDocument();
  const card = region.element() as HTMLElement;
  const controls = card.querySelector<HTMLElement>(".media-head")!;
  const height = card.offsetHeight;
  const top = controls.getBoundingClientRect().top - card.getBoundingClientRect().top;
  emitNativeEvent("mediaPlayerChanged", view({ title: "A much longer second track", artist: "" }));
  await expect.element(screen.getByText("A much longer second track")).toBeInTheDocument();
  expect(card.offsetHeight).toBe(height);
  expect(controls.getBoundingClientRect().top - card.getBoundingClientRect().top).toBe(top);
});

test("the rest opens under the pointer: progress, times, picture in picture and close", async () => {
  const screen = await render(MediaPlayer);
  emitNativeEvent("mediaPlayerChanged", view({ playing: false }));
  const card = screen.getByRole("region", { name: "Now playing" });
  await expect.element(card).toBeInTheDocument();
  const more = card.element().querySelector(".media-more")!;
  expect(more.hasAttribute("inert")).toBe(true);
  await card.hover();
  await expect.poll(() => more.hasAttribute("inert")).toBe(false);
  const slider = screen.getByRole("slider", { name: "Playback position" });
  await expect.element(slider).toHaveAttribute("aria-valuetext", "1:05 of 3:20");
  await expect.element(screen.getByText("-2:15")).toBeInTheDocument();
  await screen.getByRole("button", { name: "Picture in picture" }).click();
  expect(native.player).toHaveBeenLastCalledWith("tab-1", { kind: "picture_in_picture" });
  await screen.getByRole("button", { name: "Pause and close player" }).click();
  expect(native.player).toHaveBeenLastCalledWith("tab-1", { kind: "close" });
});

test("seeking asks native and holds its place until the page answers", async () => {
  const screen = await render(MediaPlayer);
  emitNativeEvent("mediaPlayerChanged", view({ playing: false }));
  await screen.getByRole("region", { name: "Now playing" }).hover();
  const slider = screen.getByRole("slider", { name: "Playback position" });
  const input = slider.element() as HTMLInputElement;
  input.value = "150";
  input.dispatchEvent(new Event("change", { bubbles: true }));
  expect(native.player).toHaveBeenLastCalledWith("tab-1", { kind: "seek", seconds: 150 });
  await expect.element(slider).toHaveAttribute("aria-valuetext", "2:30 of 3:20");
});

test("a live stream shows that it is live instead of a length", async () => {
  const screen = await render(MediaPlayer);
  emitNativeEvent("mediaPlayerChanged", view({ duration: null, can_pip: false }));
  await screen.getByRole("region", { name: "Now playing" }).hover();
  await expect.element(screen.getByText("Live")).toBeInTheDocument();
  expect(screen.container.querySelector("input[type=range]")).toBeNull();
  expect(screen.container.querySelector('[aria-label="Picture in picture"]')).toBeNull();
});

test("the site goes to the tab, and the rail's disc plays or pauses", async () => {
  const screen = await render(MediaPlayer);
  emitNativeEvent("mediaPlayerChanged", view());
  await screen.getByRole("button", { name: "Go to the tab playing Night Drive" }).click();
  expect(native.player).toHaveBeenLastCalledWith("tab-1", { kind: "show" });
  screen.unmount();
  const rail = await render(MediaPlayer, { compact: true });
  await rail.getByRole("button", { name: "Pause: Night Drive" }).click();
  expect(native.player).toHaveBeenLastCalledWith("tab-1", { kind: "pause" });
});

test("without engine mute the player offers none", async () => {
  const screen = await render(MediaPlayer);
  emitNativeEvent("mediaPlayerChanged", view({ can_mute: false }));
  await expect
    .element(screen.getByRole("button", { name: "Pause", exact: true }))
    .toBeInTheDocument();
  expect(screen.container.querySelector('[aria-label="Mute tab"]')).toBeNull();
});

test("the card sits flush with the column's edges, which the window already insets", async () => {
  const screen = await render(MediaPlayer);
  emitNativeEvent("mediaPlayerChanged", view());
  const card = screen.getByRole("region", { name: "Now playing" });
  await expect.element(card).toBeInTheDocument();
  const edges = card.element().getBoundingClientRect();
  const column = screen.container.getBoundingClientRect();
  expect(edges.left).toBe(column.left);
  expect(edges.right).toBe(column.right);
});

test("the cover paints in the card in place of the site icon and goes back to it (T-826)", async () => {
  const screen = await render(MediaPlayer);
  emitNativeEvent("mediaPlayerChanged", view({ cover: null }));
  const card = screen.getByRole("region", { name: "Now playing" });
  await expect.element(card).toBeInTheDocument();
  const root = card.element() as HTMLElement;
  expect(root.querySelector("[data-media-cover]")).toBeNull();
  expect(root.querySelector(".media-site [data-favicon]")).not.toBeNull();

  emitNativeEvent("mediaPlayerChanged", view({ cover: coverOf([200, 30, 30, 255]) }));
  await expect.poll(() => root.querySelectorAll("[data-media-cover]").length).toBe(2);
  const site = root.querySelector<HTMLElement>(".media-site")!;
  expect(site.querySelector("[data-media-cover]")).not.toBeNull();
  expect(root.querySelector(".media-ambient [data-media-cover]")).not.toBeNull();
  expect(site.querySelector("[data-favicon]")).toBeNull();
  // Nothing changes size when the cover arrives.
  const { width, height } = site.getBoundingClientRect();
  expect([width, height]).toEqual([30, 30]);
  const canvas = site.querySelector<HTMLCanvasElement>("[data-media-cover]")!;
  expect([canvas.width, canvas.height]).toEqual([64, 64]);
  const pixel = canvas.getContext("2d")!.getImageData(10, 10, 1, 1).data;
  expect([pixel[0], pixel[1], pixel[2], pixel[3]]).toEqual([200, 30, 30, 255]);

  // A malformed cover is no cover: the icon stands in.
  emitNativeEvent("mediaPlayerChanged", view({ cover: "AAAA" }));
  await expect.poll(() => root.querySelector("[data-media-cover]")).toBeNull();
  expect(root.querySelector(".media-site [data-favicon]")).not.toBeNull();
  expect(site.getBoundingClientRect().width).toBe(30);
});

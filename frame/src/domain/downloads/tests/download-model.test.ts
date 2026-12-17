import { describe, expect, it } from "vitest";
import {
  displayDirectory,
  downloadProgress,
  formatDownloadBytes,
  isBoosted,
  laterChoices,
} from "../download-model";
import type { DownloadView } from "$shared/ipc/bindings";

const entry: DownloadView = {
  id: "download",
  revision: "00000001",
  created_at: "1",
  filename: "file",
  source: "https://example.com",
  source_is_context: false,
  state: "receiving",
  received: "512",
  total: null,
  error: null,
  insecure: false,
  connections: 0,
  scheduled_at: null,
};
describe("native download progress", () => {
  it("keeps an unknown transfer length indeterminate", () => {
    expect(downloadProgress(entry)).toBeUndefined();
    expect(downloadProgress({ ...entry, total: "0" })).toBeUndefined();
    expect(downloadProgress({ ...entry, total: "1024" })).toBe(0.5);
  });
  it("bounds progress when native byte counts differ from response length", () => {
    expect(downloadProgress({ ...entry, total: "100" })).toBe(1);
    expect(formatDownloadBytes("1024")).toContain("KB");
    expect(formatDownloadBytes("invalid")).toBe("—");
  });
});
describe("download folder", () => {
  it("shows a Windows folder without the verbatim prefix", () => {
    expect(displayDirectory("\\\\?\\C:\\Users\\qa\\Saved")).toBe("C:\\Users\\qa\\Saved");
    expect(displayDirectory("\\\\?\\UNC\\server\\share\\in")).toBe("\\\\server\\share\\in");
    expect(displayDirectory("/Users/qa/Downloads")).toBe("/Users/qa/Downloads");
  });
});
describe("download later choices", () => {
  const unix = (date: Date) => String(Math.floor(date.getTime() / 1000));
  it("offers an hour on, tonight at 01:00 and tomorrow at 08:00 from the afternoon", () => {
    expect(laterChoices(new Date(2026, 11, 15, 14, 30))).toEqual([
      { key: "hour", at: unix(new Date(2026, 11, 15, 15, 30)) },
      { key: "tonight", at: unix(new Date(2026, 11, 16, 1, 0)) },
      { key: "morning", at: unix(new Date(2026, 11, 16, 8, 0)) },
    ]);
  });
  it("counts 01:00 as tonight only while it is still ahead", () => {
    expect(laterChoices(new Date(2026, 11, 16, 0, 30))).toEqual([
      { key: "hour", at: unix(new Date(2026, 11, 16, 1, 30)) },
      { key: "tonight", at: unix(new Date(2026, 11, 16, 1, 0)) },
      { key: "morning", at: unix(new Date(2026, 11, 17, 8, 0)) },
    ]);
    expect(laterChoices(new Date(2026, 11, 16, 1, 0))[1]).toEqual({
      key: "tonight",
      at: unix(new Date(2026, 11, 17, 1, 0)),
    });
  });
});
describe("boosted downloads", () => {
  it("counts a download as boosted only while it has parallel connections", () => {
    expect(isBoosted({ ...entry, connections: 0 })).toBe(false);
    expect(isBoosted({ ...entry, connections: 4 })).toBe(true);
  });
});

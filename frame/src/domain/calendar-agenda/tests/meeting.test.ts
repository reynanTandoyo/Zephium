import { describe, expect, it } from "vitest";
import { meetingLink } from "../meeting";

const event = (patch: { url?: string | null; location?: string; description?: string }) => ({
  url: null,
  location: "",
  description: "",
  ...patch,
});

describe("meetingLink", () => {
  it("recognises the Teams v1, live and v2 hosts", () => {
    for (const url of [
      "https://teams.microsoft.com/l/meetup-join/19%3ameeting_abc%40thread.v2/0",
      "https://teams.live.com/meet/9876543210",
      "https://teams.cloud.microsoft/l/meetup-join/19%3ameeting_abc%40thread.v2/0",
      "https://teams.cloud.microsoft/meet/9876543210?p=abc",
    ]) {
      expect(meetingLink(event({ description: `Join: ${url}.` }))).toEqual({
        service: "teams",
        url: new URL(url).href,
      });
    }
  });

  it("refuses other Teams paths, look-alike hosts and plain http", () => {
    for (const url of [
      "https://teams.cloud.microsoft/_#/conversations",
      "https://teams.cloud.microsoft.evil.example/meet/123",
      "https://evilteams.cloud.microsoft/meet/123",
      "http://teams.cloud.microsoft/meet/123",
    ]) {
      expect(meetingLink(event({ location: url }))).toBeNull();
    }
  });

  it("still finds Meet and Zoom and prefers the event link", () => {
    expect(meetingLink(event({ location: "https://meet.google.com/abc-defg-hij" }))?.service).toBe(
      "meet",
    );
    expect(meetingLink(event({ description: "https://acme.zoom.us/j/123456" }))?.service).toBe(
      "zoom",
    );
    expect(
      meetingLink(
        event({
          url: "https://teams.cloud.microsoft/meet/1",
          description: "https://meet.google.com/abc-defg-hij",
        }),
      )?.service,
    ).toBe("teams");
    expect(meetingLink(event({}))).toBeNull();
  });
});

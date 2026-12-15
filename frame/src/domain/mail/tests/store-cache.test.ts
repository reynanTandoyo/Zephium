import { afterEach, beforeEach, expect, test, vi } from "vitest";
import {
  disposeAllMailStores,
  disposeMailStores,
  holdMailStore,
  mailStoreFor,
  releaseMailStore,
} from "..";

beforeEach(() => {
  vi.useFakeTimers();
});

afterEach(() => {
  disposeAllMailStores();
  vi.useRealTimers();
});

test("returns the same store per profile and distinct stores for different profiles", () => {
  const a1 = mailStoreFor("p1");
  const a2 = mailStoreFor("p1");
  const b = mailStoreFor("p2");
  expect(a1).toBe(a2);
  expect(a1).not.toBe(b);
});

test("release then hold keeps the store alive past 15 minutes", () => {
  const store = mailStoreFor("p1");
  const dispose = vi.spyOn(store, "dispose");
  releaseMailStore("p1");
  vi.advanceTimersByTime(10 * 60 * 1000);
  holdMailStore("p1");
  vi.advanceTimersByTime(20 * 60 * 1000);
  expect(dispose).not.toHaveBeenCalled();
  expect(mailStoreFor("p1")).toBe(store);
});

test("release lets message bodies go after a minute hidden, keeping the store alive", () => {
  const store = mailStoreFor("p1");
  const releaseBodies = vi.spyOn(store, "releaseBodies");
  releaseMailStore("p1");
  vi.advanceTimersByTime(59 * 1000);
  expect(releaseBodies).not.toHaveBeenCalled();
  vi.advanceTimersByTime(1000);
  expect(releaseBodies).toHaveBeenCalledTimes(1);
  expect(mailStoreFor("p1")).toBe(store);
});

test("coming back within the minute keeps the open message's body", () => {
  const store = mailStoreFor("p1");
  const releaseBodies = vi.spyOn(store, "releaseBodies");
  releaseMailStore("p1");
  vi.advanceTimersByTime(30 * 1000);
  holdMailStore("p1");
  vi.advanceTimersByTime(20 * 60 * 1000);
  expect(releaseBodies).not.toHaveBeenCalled();
});

test("release disposes and removes the store after 15 minutes", () => {
  const store = mailStoreFor("p1");
  const dispose = vi.spyOn(store, "dispose");
  releaseMailStore("p1");
  vi.advanceTimersByTime(15 * 60 * 1000);
  expect(dispose).toHaveBeenCalledTimes(1);
  expect(mailStoreFor("p1")).not.toBe(store);
});

test("creating a fifth store disposes the oldest released one", () => {
  const s1 = mailStoreFor("p1");
  const s2 = mailStoreFor("p2");
  mailStoreFor("p3");
  mailStoreFor("p4");
  const d1 = vi.spyOn(s1, "dispose");
  const d2 = vi.spyOn(s2, "dispose");

  releaseMailStore("p2");
  releaseMailStore("p1");
  mailStoreFor("p5");

  expect(d2).toHaveBeenCalledTimes(1);
  expect(d1).not.toHaveBeenCalled();
});

test("disposeMailStores immediately disposes all stores and clears pending timers", () => {
  const s1 = mailStoreFor("p1");
  const s2 = mailStoreFor("p2");
  const d1 = vi.spyOn(s1, "dispose");
  const d2 = vi.spyOn(s2, "dispose");
  releaseMailStore("p1");

  disposeMailStores("mail_disabled");
  expect(d1).toHaveBeenCalledTimes(1);
  expect(d2).toHaveBeenCalledTimes(1);
  expect(vi.getTimerCount()).toBe(0);

  const s3 = mailStoreFor("p3");
  const d3 = vi.spyOn(s3, "dispose");
  disposeMailStores("private_window");
  expect(d3).toHaveBeenCalledTimes(1);
  expect(vi.getTimerCount()).toBe(0);

  const s4 = mailStoreFor("p4");
  const d4 = vi.spyOn(s4, "dispose");
  disposeMailStores("cache_cleared");
  expect(d4).toHaveBeenCalledTimes(1);
  expect(vi.getTimerCount()).toBe(0);
});

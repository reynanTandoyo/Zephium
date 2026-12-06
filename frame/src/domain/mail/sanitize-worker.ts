// Mail HTML cleaned off the main thread (T-412). The same sanitiser as the
// main thread answers each request, so a worker result equals a direct one.
import { sanitizeMailHtml } from "./sanitize";
import type { SanitizeReply, SanitizeRequest } from "./sanitize-client";

const scope = self as unknown as {
  addEventListener(type: "message", listener: (event: MessageEvent<SanitizeRequest>) => void): void;
  postMessage(message: SanitizeReply): void;
};

scope.addEventListener("message", (event) => {
  const { id, html, options } = event.data;
  try {
    scope.postMessage({ id, result: sanitizeMailHtml(html, options) });
  } catch (error) {
    scope.postMessage({ id, error: error instanceof Error ? error.message : "sanitize" });
  }
});

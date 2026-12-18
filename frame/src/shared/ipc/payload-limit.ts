/**
 * The webview host bounds one command message at 64 KiB
 * (`CUSTOM_PROTOCOL_BODY_LIMIT` and `IPC_PAYLOAD_LIMIT` in
 * `vendor/wry/src/native_bounds.rs`) and, past that, answers neither the
 * custom-protocol request nor the postMessage fallback. The invoke promise then
 * never settles. Tauri defines `__TAURI_INTERNALS__.invoke` as a frozen
 * property, so the limit cannot be enforced by wrapping it; a caller that may
 * send a large argument measures it here and refuses, or sends pieces.
 */

/** The host's hard ceiling for one command body. */
export const IPC_BODY_LIMIT_BYTES = 64 * 1024;

/**
 * What a caller may send in one command. Leaves room for the message envelope
 * (command name, callback ids, options) that the postMessage path carries in
 * the same bounded string.
 */
export const IPC_SAFE_BODY_BYTES = 60 * 1024;

/** Largest text piece (UTF-16 units, so at most 48 KiB of UTF-8) per command. */
export const IPC_PIECE_UNITS = 16 * 1024;

/** A command argument that cannot be delivered in one message. */
export class IpcPayloadTooLargeError extends Error {
  readonly command: string;
  readonly bytes: number;
  readonly limit: number;

  constructor(command: string, bytes: number, limit: number) {
    super(`${command}: ${bytes} bytes exceed the ${limit} byte command limit`);
    this.name = "IpcPayloadTooLargeError";
    this.command = command;
    this.bytes = bytes;
    this.limit = limit;
  }
}

function utf8Length(text: string): number {
  let bytes = 0;
  for (let at = 0; at < text.length; at += 1) {
    const unit = text.charCodeAt(at);
    if (unit < 0x80) bytes += 1;
    else if (unit < 0x800) bytes += 2;
    else if (unit >= 0xd800 && unit <= 0xdbff && at + 1 < text.length) {
      const next = text.charCodeAt(at + 1);
      if (next >= 0xdc00 && next <= 0xdfff) {
        bytes += 4;
        at += 1;
      } else bytes += 3;
    } else bytes += 3;
  }
  return bytes;
}

/**
 * Bytes the host would receive for these arguments: binary values as they are,
 * anything else as the JSON text Tauri sends. Over-estimates nothing the host
 * would accept, so a value that fits here fits there.
 */
export function ipcPayloadBytes(args: unknown): number {
  if (args instanceof ArrayBuffer) return args.byteLength;
  if (ArrayBuffer.isView(args)) return args.byteLength;
  const json = JSON.stringify(args ?? {});
  return json === undefined ? 0 : utf8Length(json);
}

/** True when one command can carry `args`. */
export function fitsIpcLimit(args: unknown, limit: number = IPC_SAFE_BODY_BYTES): boolean {
  return ipcPayloadBytes(args) <= limit;
}

/** Throws {@link IpcPayloadTooLargeError} instead of letting the call hang. */
export function assertIpcPayload(
  command: string,
  args: unknown,
  limit: number = IPC_SAFE_BODY_BYTES,
): void {
  const bytes = ipcPayloadBytes(args);
  if (bytes > limit) throw new IpcPayloadTooLargeError(command, bytes, limit);
}

/**
 * Splits text into pieces that each fit one command. Never cuts a surrogate
 * pair; joining the pieces gives back the exact input.
 */
export function ipcTextPieces(text: string, units: number = IPC_PIECE_UNITS): string[] {
  if (!Number.isInteger(units) || units < 2) throw new RangeError("piece size must be at least 2");
  const pieces: string[] = [];
  let start = 0;
  while (start < text.length) {
    let end = Math.min(start + units, text.length);
    if (end < text.length) {
      const last = text.charCodeAt(end - 1);
      if (last >= 0xd800 && last <= 0xdbff) end -= 1;
    }
    pieces.push(text.slice(start, end));
    start = end;
  }
  return pieces;
}

/** The cover art native sends: one fixed 64x64 RGBA raster, base64 (T-826). */
export const COVER_SIDE = 64;
const BYTE_LENGTH = COVER_SIDE * COVER_SIDE * 4;
const BASE64_LENGTH = Math.ceil(BYTE_LENGTH / 3) * 4;

/**
 * The raster's bytes, or null unless the string is exactly the base64 length
 * and decodes to exactly the byte length. A page's image never reaches chrome
 * as an address; only this fixed buffer does.
 */
export function decodeCover(encoded: string | null | undefined): Uint8ClampedArray | null {
  if (!encoded || encoded.length !== BASE64_LENGTH) return null;
  try {
    const binary = atob(encoded);
    if (binary.length !== BYTE_LENGTH) return null;
    const bytes = new Uint8ClampedArray(new ArrayBuffer(BYTE_LENGTH));
    for (let index = 0; index < BYTE_LENGTH; index += 1) bytes[index] = binary.charCodeAt(index);
    return bytes;
  } catch {
    return null;
  }
}

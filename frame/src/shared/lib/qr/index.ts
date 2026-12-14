import { Ecc, QrCode } from "./qrcodegen";

export { Ecc, QrCode, QrSegment } from "./qrcodegen";

export type QrSvgData = {
  size: number;
  path: string;
};

/** Encodes a string into a QR code SVG path string (each dark module is a 1x1 square).
 *  Returns null if the input is empty or exceeds QR capacity. */
export function qrSvgPath(text: string, ecl: Ecc = Ecc.MEDIUM): QrSvgData | null {
  if (!text) return null;
  let qr: QrCode;
  try {
    qr = QrCode.encodeText(text, ecl);
  } catch {
    return null;
  }
  const parts: string[] = [];
  for (let y = 0; y < qr.size; y++) {
    for (let x = 0; x < qr.size; x++) {
      if (qr.getModule(x, y)) parts.push(`M${x},${y}h1v1h-1z`);
    }
  }
  return { size: qr.size, path: parts.join("") };
}

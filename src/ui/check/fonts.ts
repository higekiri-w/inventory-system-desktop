// 画面の書体（src/ui/fonts/）の file を、検査から読む
import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";

const read = (file: string) => fs.readFileSync(path.join(import.meta.dirname, "../fonts", file));

/** 書体を中に入れ、file を 1 つ渡すだけで同じ字が出る HTML にする */
export const embed = (html: string) =>
  html.replace(
    /url\((?:\.\.\/)*fonts\/([\w-]+\.woff)\)/g,
    (_, file: string) => `url(data:font/woff;base64,${read(file).toString("base64")})`,
  );

/** 書体の太さと、1 字の送り幅（em）。形は https://www.w3.org/TR/WOFF/ と OpenType の表のとおり */
export function face(file: string) {
  const woff = read(file);
  const table = (tag: string) => {
    for (let at = 44; at < 44 + 20 * woff.readUInt16BE(12); at += 20) {
      if (woff.toString("latin1", at, at + 4) !== tag) continue;
      const [from, size, full] = [4, 8, 12].map((k) => woff.readUInt32BE(at + k));
      const data = woff.subarray(from, from + size);
      return size < full ? zlib.inflateSync(data) : data;
    }
    throw new Error(`${file} に ${tag} が無い`);
  };
  const [cmap, hmtx] = [table("cmap"), table("hmtx")];
  const [unit, wide] = [table("head").readUInt16BE(18), table("hhea").readUInt16BE(34)];
  const maps = Array.from({ length: cmap.readUInt16BE(2) }, (_, k) => cmap.readUInt32BE(8 + 8 * k));
  const map = maps.find((at) => cmap.readUInt16BE(at) === 12);
  if (map === undefined) throw new Error(`${file} の字の表が、読める形でない`);
  const em = (char: string) => {
    const code = char.codePointAt(0) ?? -1;
    for (let k = 0, at = map + 16; k < cmap.readUInt32BE(map + 12); k++, at += 12) {
      const [first, last, glyph] = [0, 4, 8].map((n) => cmap.readUInt32BE(at + n));
      if (code < first || code > last) continue;
      return hmtx.readUInt16BE(4 * Math.min(glyph + code - first, wide - 1)) / unit;
    }
    throw new Error(`${file} に「${char}」の字が無い`);
  };
  return { weight: table("OS/2").readUInt16BE(4), em };
}

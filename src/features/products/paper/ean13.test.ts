// src/features/products/paper/ean13.test.ts
//
// REQ-101 / 67 §67.12a・UI_TECH_STACK §6.5.5（Test Plan barcode_print の (a)）: EAN-13 のバー。
// 符号表は production の定数を import せず、GS1 General Specifications の EAN-13 の表から別に写した文字列で照らす。

import { describe, expect, it } from "vitest";

import { encodeEan13, isEan13 } from "./ean13";

// GS1 General Specifications の EAN-13 の符号表（数字 0〜9 の順）
const L = [
  "0001101",
  "0011001",
  "0010011",
  "0111101",
  "0100011",
  "0110001",
  "0101111",
  "0111011",
  "0110111",
  "0001011",
];
const G = [
  "0100111",
  "0110011",
  "0011011",
  "0100001",
  "0011101",
  "0111001",
  "0000101",
  "0010001",
  "0001001",
  "0010111",
];
const R = [
  "1110010",
  "1100110",
  "1101100",
  "1000010",
  "1011100",
  "1001110",
  "1010000",
  "1000100",
  "1001000",
  "1110100",
];
// 先頭が 2 の左の組の選び方（GS1 の左の組の表、ZXing の EAN13Reader の先頭 2 の値 0x0D = 001101 で G の位置が 1）
const LEFT_FOR_2 = "LLGGLG";

/** 規格の表から組んだ、期待の 95 module */
function expectedModules(code: string): string {
  const digits = Array.from(code, Number);
  const left = digits
    .slice(1, 7)
    .map((digit, index) => (LEFT_FOR_2[index] === "L" ? L[digit] : G[digit]))
    .join("");
  const right = digits
    .slice(7)
    .map((digit) => R[digit])
    .join("");
  return `101${left}01010${right}101`;
}

// 7 つとも S1 の形の検査を通る（先頭 24・部門 01〜21・仲間番号と枝番 1 以上・検査数字）。
// 後の 6 つを合わせると L・G・R の 30 の符号を全部使う
const NUMBERS = [
  "2401000010019",
  "2401238456788",
  "2412359901231",
  "2421460345674",
  "2414571789017",
  "2415682234564",
  "2416793567893",
];

describe("EAN-13 のバー（barcode_print (a)、REQ-101）", () => {
  it("UI-08 / 67 §67.12a: 7 つの番号のバーが規格の符号表と一致し、30 の符号を全部使う", () => {
    const used = new Set<string>();
    for (const code of NUMBERS) {
      expect(isEan13(code)).toBe(true);
      const { modules, text } = encodeEan13(code);
      expect(modules).toHaveLength(95);
      expect(modules).toBe(expectedModules(code));
      expect(text).toBe(code);
      const digits = Array.from(code, Number);
      digits.slice(1, 7).forEach((digit, index) => {
        used.add(`${LEFT_FOR_2[index]}${String(digit)}`);
      });
      digits.slice(7).forEach((digit) => {
        used.add(`R${String(digit)}`);
      });
    }
    expect(used.size).toBe(30);
  });

  it("UI-08 / 67 §67.12a: 検査数字の違う番号と 13 桁でない番号は描かない", () => {
    for (const code of ["2401000010010", "240100001001", "24010000100190", "24010000l0019"]) {
      expect(isEan13(code)).toBe(false);
      expect(() => encodeEan13(code)).toThrow();
    }
  });
});

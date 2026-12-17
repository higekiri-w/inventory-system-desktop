// src/features/products/paper/ean13.ts
//
// 67 §67.12a・UI_TECH_STACK §6.5.5: EAN-13 のバーを依存を足さずに組む。表とラベルはこの 1 つの関数が作った
// module の並びと番号の文字を使う（同じ品の表とラベルで番号を違えない）。
// 符号表は GS1 General Specifications の EAN-13 の L・G・R の組と、先頭の数字ごとの左の組の選び方。

/** 左の組（奇数のパリティ） */
const L_CODES = [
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
] as const;

/** 右の組。G は R を左右に返したもの */
const R_CODES = [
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
] as const;

const G_CODES = R_CODES.map((code) => Array.from(code).reverse().join(""));

/** 先頭の数字ごとの、左の 6 桁の組の選び方 */
const LEFT_PARITY = [
  "LLLLLL",
  "LLGLGG",
  "LLGGLG",
  "LLGGGL",
  "LGLLGG",
  "LGGLLG",
  "LGGGLL",
  "LGLGLG",
  "LGLGGL",
  "LGGLGL",
] as const;

/** バーの左と右に取る空き（クワイエットゾーン。module の数） */
export const QUIET_LEFT = 11;
export const QUIET_RIGHT = 7;
/** 空きを含む 1 つのバーの module の数 */
export const EAN13_TOTAL_MODULES = QUIET_LEFT + 95 + QUIET_RIGHT;

export interface Ean13 {
  /** 95 の module（`1` がバー、`0` が空き）。左右の空きは含まない */
  modules: string;
  /** 人が読む番号 */
  text: string;
}

function digitsOf(code: string): number[] {
  return Array.from(code, Number);
}

/** 13 桁で検査数字が合うか */
export function isEan13(code: string): boolean {
  if (!/^\d{13}$/.test(code)) return false;
  const digits = digitsOf(code);
  const sum = digits
    .slice(0, 12)
    .reduce((total, digit, index) => total + digit * (index % 2 === 0 ? 1 : 3), 0);
  return (10 - (sum % 10)) % 10 === digits[12];
}

/** 13 桁の番号から、バーの module の並びと番号の文字を作る。形の正しくない番号は描かない */
export function encodeEan13(code: string): Ean13 {
  if (!isEan13(code)) {
    throw new Error(`EAN-13 の番号ではありません: ${code}`);
  }
  const digits = digitsOf(code);
  const parity = LEFT_PARITY[digits[0]];
  const left = digits
    .slice(1, 7)
    .map((digit, index) => (parity[index] === "L" ? L_CODES[digit] : G_CODES[digit]))
    .join("");
  const right = digits
    .slice(7)
    .map((digit) => R_CODES[digit])
    .join("");
  return { modules: `101${left}01010${right}101`, text: code };
}

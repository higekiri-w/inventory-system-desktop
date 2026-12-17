// src/features/products/paper/label-papers.test.ts
//
// REQ-101 / 67 §67.12a（Test Plan barcode_print の (d)）: 2 つの用紙の面の番号・並び・範囲の外の値。
// 寸法の期待はメーカーの書式図（F65A4-1・F200A4-1）の値を packet S4 の 4 の表から写した。

import { describe, expect, it } from "vitest";

import {
  facesOf,
  labelPaperOf,
  parseStartFace,
  placeLabels,
  startFaceMessage,
} from "./label-papers";

describe("ラベルの用紙（barcode_print (d)、REQ-101）", () => {
  it("UI-08 / 67 §67.12a: 2 つの用紙の面数と配置は書式図の値で、A4 の幅と高さに合う", () => {
    const p60265 = labelPaperOf("60265");
    const p31297 = labelPaperOf("31297");
    expect(facesOf(p60265)).toBe(65);
    expect(facesOf(p31297)).toBe(200);
    for (const paper of [p60265, p31297]) {
      const width =
        paper.leftMm * 2 + paper.columns * paper.widthMm + (paper.columns - 1) * paper.columnGapMm;
      expect(width).toBeCloseTo(210, 6);
      const height = paper.topMm + paper.rows * paper.heightMm + (paper.rows - 1) * paper.rowGapMm;
      expect(height).toBeLessThanOrEqual(297);
    }
    // 60265 は品名を描き、module の幅は GS1 の最小 0.264 mm 以上
    expect(p60265.withName).toBe(true);
    expect(p60265.moduleMm).toBeGreaterThanOrEqual(0.264);
  });

  it("UI-08 / 67 §67.12a: 選んだ面から面の番号の順に置き、最後の面を越えたら次の紙の 1 面目から", () => {
    const at = (id: "60265" | "31297", start: number) =>
      placeLabels(3, labelPaperOf(id), start).map(({ sheet, face }) => [sheet, face]);
    expect(at("60265", 64)).toEqual([
      [1, 64],
      [1, 65],
      [2, 1],
    ]);
    expect(at("31297", 200)).toEqual([
      [1, 200],
      [2, 1],
      [2, 2],
    ]);
    expect(at("60265", 4)).toEqual([
      [1, 4],
      [1, 5],
      [1, 6],
    ]);
    // 面は左上を 1 とし、左から右へ、段を上から下へ数える（60265 の 6 面目は 2 段目の左端）
    const [fourth, , sixth] = placeLabels(3, labelPaperOf("60265"), 4);
    expect([fourth.xMm, fourth.yMm]).toEqual([4.75 + 3 * (38.1 + 2.5), 10.92]);
    expect([sixth.xMm, sixth.yMm]).toEqual([4.75, 10.92 + 21.2]);
  });

  it("UI-08 / 67 §67.12a: 刷り始める面は 1 以上で面数以下の整数だけを受ける", () => {
    const p60265 = labelPaperOf("60265");
    const p31297 = labelPaperOf("31297");
    for (const bad of ["", " ", "0", "1.5", "66", "-1", "abc"]) {
      expect(parseStartFace(bad, p60265)).toBeNull();
    }
    expect(parseStartFace("66", p31297)).toBe(66);
    expect(parseStartFace("65", p60265)).toBe(65);
    expect(parseStartFace("６４", p60265)).toBe(64);
    expect(startFaceMessage(p60265)).toBe("1 から 65 までの数を入れてください");
    expect(startFaceMessage(p31297)).toBe("1 から 200 までの数を入れてください");
  });
});

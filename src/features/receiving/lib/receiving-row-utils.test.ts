import { describe, expect, it } from "vitest";

import { makeMockProductWithRelations } from "@/features/products/lib/test-fixtures";
import { addProductToRows } from "./receiving-row-utils";

describe("receiving-row-utils (UI-02-D6 / REQ-201)", () => {
  it("adds a new product row with quantity 1 and product cost", () => {
    const rows = addProductToRows(
      [],
      makeMockProductWithRelations({
        product_code: "P-001",
        name: "はさみ",
        cost_price_centi: 12000,
      }),
    );

    expect(rows[0].rowId).toMatch(/^item-.+/);
    expect(rows).toEqual([
      {
        rowId: rows[0].rowId,
        autoNumbers: [],
        productCode: "P-001",
        productName: "はさみ",
        stockUnit: "pcs",
        quantity: "1",
        costPrice: "120",
      },
    ]);
  });

  it("increments quantity when the same product is added again", () => {
    const product = makeMockProductWithRelations({ product_code: "P-001" });
    const once = addProductToRows([], product);
    const twice = addProductToRows(once, product);

    expect(twice).toHaveLength(1);
    expect(twice[0].quantity).toBe("2");
  });
});

describe("receiving-row-utils の単位ごとの数量（REQ-201 / UI-02-D7 / SPEC-UNIT-D3）", () => {
  const readd = (stockUnit: "m" | "pcs", quantity: string) => {
    const product = makeMockProductWithRelations({ product_code: "P-U", stock_unit: stockUnit });
    const [row] = addProductToRows([], product);
    expect(row.quantity).toBe("1");
    return addProductToRows([{ ...row, quantity }], product)[0]?.quantity;
  };

  it("REQ-201: 再追加は m が +1 m（1.3 → 2.3、1.27 → 2.27）、個数は +1", () => {
    expect(readd("m", "1.3")).toBe("2.3");
    expect(readd("m", "1.27")).toBe("2.27");
    expect(readd("pcs", "3")).toBe("4");
  });

  it("REQ-201 / TD-1451: 入庫の再追加は空・途中・不正・加算で上限を超える入力を保つ", () => {
    for (const text of ["", "1.", "abc", "1.234", "0", "99999.99"])
      expect(readd("m", text)).toBe(text);
    for (const text of ["1.3", "-1", "9999999"]) expect(readd("pcs", text)).toBe(text);
    expect(readd("m", "99998.99")).toBe("99999.99");
  });

  it("REQ-201 / TD-1452: 自動で選んだ番号だけを重複せず残し、加算失敗では増やさない", () => {
    const p = makeMockProductWithRelations({ product_code: "P-U" });
    const first = addProductToRows([], p, "01234565");
    const again = addProductToRows(first, p, "01234565");
    const third = addProductToRows(again, p, "2401000010026");
    expect(addProductToRows(third, p)[0]).toMatchObject({
      quantity: "4",
      autoNumbers: ["01234565", "2401000010026"],
    });
    expect(addProductToRows([{ ...first[0], quantity: "" }], p, "2401000010026")[0]).toMatchObject({
      quantity: "",
      autoNumbers: ["01234565"],
    });
  });
});

it("REQ-201 / D-191: 長い商品コードでも下書きの行IDは128バイト以内で再追加時も変わらない", () => {
  const product = makeMockProductWithRelations({ product_code: "赤".repeat(100) });
  const first = addProductToRows([], product);
  expect(new TextEncoder().encode(first[0].rowId).length).toBeLessThanOrEqual(128);
  expect(addProductToRows(first, product)[0].rowId).toBe(first[0].rowId);
});

import { describe, expect, it } from "vitest";

import type { ReturnExchangeFormValues, ReturnExchangeRow } from "../types";
import {
  buildReturnExchangeRequest,
  buildReturnExchangeSignature,
} from "./return-exchange-request";

function createRow(overrides: Partial<ReturnExchangeRow> = {}): ReturnExchangeRow {
  return {
    productCode: "RT-001",
    productName: "返品商品",
    departmentName: "布",
    stockUnit: "pcs",
    currentStockQuantity: 5,
    direction: "in",
    quantity: "2",
    registerProcessed: true,
    ...overrides,
  };
}

function createValues(overrides: Partial<ReturnExchangeFormValues> = {}): ReturnExchangeFormValues {
  return {
    returnDate: "2026-06-26",
    returnType: "return",
    note: "",
    rows: [createRow()],
    ...overrides,
  };
}

describe("return exchange request builder (UI-03 / REQ-202)", () => {
  it("REQ-202 builds the generated createReturn request shape", () => {
    const built = buildReturnExchangeRequest(createValues({ note: "レシートあり" }), "ret-key-1", {
      receiptImagePath: "images/receipts/test.jpg",
    });

    expect(built.errors).toEqual({});
    expect(built.request).toEqual({
      idempotency_key: "ret-key-1",
      return_type: "return",
      return_date: "2026-06-26",
      receipt_image_path: "images/receipts/test.jpg",
      note: "レシートあり",
      items: [{ product_code: "RT-001", direction: "in", quantity: 2, register_processed: true }],
    });
  });

  it("REQ-202 / UI-03-D25 (U1): 答えていない行ごとに行の error を出し、request を作らない", () => {
    const built = buildReturnExchangeRequest(
      createValues({
        returnType: "exchange",
        rows: [
          createRow({ registerProcessed: null }),
          createRow({ productCode: "RT-002", direction: "out", registerProcessed: false }),
          createRow({ productCode: "RT-003", direction: "out", registerProcessed: null }),
        ],
      }),
      "ret-key-1",
      { receiptImagePath: null },
    );

    expect(built.request).toBeNull();
    // 数量の error（rows）とは別の map で、答えた行には出さない
    expect(built.errors).toEqual({
      rowAnswers: {
        "RT-001:in": "レジで読んだかを選んでください",
        "RT-003:out": "レジで読んだかを選んでください",
      },
    });
  });

  it("REQ-202 / UI-03-D25 (U1): 答えていない行の数量の error は、答えの error と別に出る", () => {
    const built = buildReturnExchangeRequest(
      createValues({ rows: [createRow({ quantity: "0", registerProcessed: null })] }),
      "ret-key-1",
      { receiptImagePath: null },
    );

    expect(built.request).toBeNull();
    expect(built.errors).toEqual({
      rows: { "RT-001:in": "数量は1以上の整数で入力してください" },
      rowAnswers: { "RT-001:in": "レジで読んだかを選んでください" },
    });
  });

  it("REQ-202 / UI-03-D25 (U4): 選んだ答えを行ごとにそのまま register_processed にする", () => {
    const built = buildReturnExchangeRequest(
      createValues({
        returnType: "exchange",
        rows: [
          createRow({ registerProcessed: true }),
          createRow({ productCode: "RT-002", direction: "out", registerProcessed: false }),
        ],
      }),
      "ret-key-1",
      { receiptImagePath: null },
    );

    expect(built.errors).toEqual({});
    expect(built.request).not.toHaveProperty("register_processed");
    expect(built.request?.items).toEqual([
      { product_code: "RT-001", direction: "in", quantity: 2, register_processed: true },
      { product_code: "RT-002", direction: "out", quantity: 2, register_processed: false },
    ]);
  });

  it("REQ-202 / UI-03-D13・D25: 行の答えは signature に入る（失敗の後に答えを変えたら別の要求）", () => {
    const signatureOf = (registerProcessed: boolean | null) =>
      buildReturnExchangeSignature(
        createValues({ rows: [createRow({ registerProcessed })] }),
        null,
      );

    expect(new Set([signatureOf(true), signatureOf(false), signatureOf(null)]).size).toBe(3);
  });

  it("REQ-202 blocks return with out direction before submit", () => {
    const built = buildReturnExchangeRequest(
      createValues({
        rows: [createRow({ direction: "out", quantity: "1" })],
      }),
      "ret-key-1",
      { receiptImagePath: null },
    );

    expect(built.request).toBeNull();
    expect(built.errors.items).toBe("返品では渡し明細を指定できません");
  });

  it("REQ-202 blocks exchange missing either in or out rows", () => {
    const onlyIn = buildReturnExchangeRequest(
      createValues({ returnType: "exchange" }),
      "ret-key-1",
      { receiptImagePath: null },
    );
    const onlyOut = buildReturnExchangeRequest(
      createValues({
        returnType: "exchange",
        rows: [createRow({ productCode: "RT-002", direction: "out", quantity: "1" })],
      }),
      "ret-key-2",
      { receiptImagePath: null },
    );

    expect(onlyIn.request).toBeNull();
    expect(onlyOut.request).toBeNull();
    expect(onlyIn.errors.items).toBe("交換では戻り明細と渡し明細がそれぞれ必要です");
    expect(onlyOut.errors.items).toBe("交換では戻り明細と渡し明細がそれぞれ必要です");
  });

  it("REQ-202 includes note and image path in the UI signature", () => {
    const before = buildReturnExchangeSignature(createValues({ note: "" }), null);
    const afterNote = buildReturnExchangeSignature(createValues({ note: "変更" }), null);
    const afterImage = buildReturnExchangeSignature(
      createValues({ note: "" }),
      "images/receipts/test.jpg",
    );

    expect(afterNote).not.toBe(before);
    expect(afterImage).not.toBe(before);
  });
});

describe("return exchange request の単位と上限（REQ-202 / UI-03-D12 / SPEC-UNIT-D3、X1）", () => {
  const build = (stockUnit: "m" | "pcs", quantity: string) => {
    const base = createValues().rows[0];
    return buildReturnExchangeRequest(
      createValues({ rows: [{ ...base, stockUnit, quantity }] }),
      "ret-key-u",
      { receiptImagePath: null },
    );
  };

  it("REQ-202: m の商品は m で受けて cm の整数で送る（0.3 → 30）", () => {
    expect(build("m", "0.3").request?.items).toEqual([
      { product_code: "RT-001", direction: "in", quantity: 30, register_processed: true },
    ]);
  });

  it("REQ-202: 数量は上限の端まで送れ、1 つ外は入力の error", () => {
    expect(build("pcs", "9999999").request?.items[0]?.quantity).toBe(9999999);
    expect(build("m", "99999.99").request?.items[0]?.quantity).toBe(9999999);
    expect(build("pcs", "10000000").errors.rows?.["RT-001:in"]).toBe("数量が大きすぎます");
    expect(build("m", "100000").errors.rows?.["RT-001:in"]).toBe("数量が大きすぎます");
    expect(build("m", "1.234").errors.rows?.["RT-001:in"]).toBe(
      "数量は0.01以上で、小数は2桁までの m で入力してください",
    );
    expect(build("pcs", "0").errors.rows?.["RT-001:in"]).toBe(
      "数量は1以上の整数で入力してください",
    );
  });
});

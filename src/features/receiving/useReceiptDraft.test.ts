import { act, renderHook } from "@testing-library/react";
import { expect, it, vi, beforeEach } from "vitest";
import { commands, type DraftInput } from "@/lib/bindings";
import { draftInput, toForm, useReceiptDraft } from "./useReceiptDraft";

vi.mock("@/lib/bindings", () => ({
  commands: { saveReceivingDraft: vi.fn(), getReceivingDraft: vi.fn() },
}));
const save = vi.mocked(commands.saveReceivingDraft);
const input = (quantity: string): DraftInput => ({
  receiving_date: "2026-12-12",
  slip_date: null,
  note: "",
  supplier_id: null,
  wholesaler_id: null,
  rows: [
    {
      product_name: "赤",
      product_code: "R",
      row_id: "item-R",
      auto_numbers: [],
      quantity,
      stock_unit: "ball",
      cost_price: "300",
      new_product: null,
    },
  ],
});
beforeEach(() => save.mockReset());

it("REQ-201 / TD-1460: 編集だけでは書き込まず、手動保存の二重操作では1回だけ保存する", async () => {
  save.mockResolvedValueOnce({ status: "ok", data: 1 });
  vi.useFakeTimers();
  try {
    const hook = renderHook((qty: string) => useReceiptDraft(input(qty), true), {
      initialProps: "9",
    });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(1000);
    });
    expect(save).not.toHaveBeenCalled();
    expect(hook.result.current).toMatchObject({ dirty: true, writing: false, revision: 0 });
    await act(async () => {
      const { flush } = hook.result.current;
      const [first, second] = await Promise.all([flush(), flush()]);
      expect(second).toEqual(first);
    });
    expect(save).toHaveBeenCalledTimes(1);
    expect(hook.result.current).toMatchObject({ dirty: false, writing: false, revision: 1 });
    hook.rerender("8");
    await act(async () => {
      await vi.advanceTimersByTimeAsync(1000);
    });
    expect(save).toHaveBeenCalledTimes(1);
    expect(hook.result.current.dirty).toBe(true);
  } finally {
    vi.useRealTimers();
  }
});

it("REQ-201 / TD-1460: 日付だけの保存版を同じ日付で開いても、入力を消した扱いにしない", async () => {
  const blank = { ...input(""), rows: [] };
  const hook = renderHook(() => useReceiptDraft(draftInput(toForm(blank), []), false));
  const saved = {
    draft_id: "date-only",
    revision: 2,
    state: "editing",
    updated_at: "2026-12-11T16:00:00",
    input: blank,
    pending: null,
    result: null,
    review_row_ids: [],
  };
  act(() => {
    hook.result.current.reset(saved);
  });
  expect(hook.result.current).toMatchObject({ dirty: false, empty: false });
  act(() => {
    hook.result.current.reset({ ...saved, input: input("9") });
  });
  expect(hook.result.current).toMatchObject({ dirty: false, empty: true });
  await act(async () => {
    await hook.result.current.flush();
  });
  expect(save).not.toHaveBeenCalled();
  expect(hook.result.current.revision).toBe(2);
});

it("UI-02-D21 / REQ-201: 先に9玉の保存が返っても編集中の8玉を保存済みにしない", async () => {
  let release: () => void = () => {
    throw Error("保存開始前");
  };
  save.mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        release = () => {
          resolve({ status: "ok", data: 1 });
        };
      }),
  );
  save.mockResolvedValueOnce({ status: "ok", data: 2 });
  const hook = renderHook((qty: string) => useReceiptDraft(input(qty), true), {
    initialProps: "9",
  });
  let first: Promise<unknown>;
  await act(async () => {
    first = hook.result.current.flush();
    await Promise.resolve();
  });
  expect(save).toHaveBeenCalledTimes(1);
  hook.rerender("8");
  expect(hook.result.current.writing).toBe(true);
  await act(async () => {
    release();
    await first;
  });
  expect(hook.result.current.dirty).toBe(true);
  expect(save).toHaveBeenCalledTimes(1);
  await act(async () => {
    await hook.result.current.flush();
  });
  expect(hook.result.current.dirty).toBe(false);
  expect(save.mock.calls[1][0]).toMatchObject({
    revision: 1,
    draft_id: save.mock.calls[0][0].draft_id,
    input: input("8"),
  });
});

it("UI-USW-D5 / REQ-201: 8玉が失敗しても9玉が残る。再開と再試行を区別する", async () => {
  save.mockResolvedValueOnce({ status: "ok", data: 1 });
  save.mockRejectedValueOnce(new Error("保存に失敗"));
  save.mockResolvedValueOnce({ status: "ok", data: 2 });
  const hook = renderHook((qty: string) => useReceiptDraft(input(qty), true), {
    initialProps: "9",
  });
  await act(async () => {
    await hook.result.current.flush();
  });
  expect(hook.result.current.revision).toBe(1);
  hook.rerender("8");
  await act(async () => {
    await expect(hook.result.current.flush()).rejects.toThrow("保存に失敗");
  });
  expect(hook.result.current.failure?.unknown).toBe(true);
  expect(hook.result.current.dirty).toBe(true);
  expect(JSON.parse(hook.result.current.saved)).toEqual(input("9"));
  await act(async () => {
    await hook.result.current.flush();
  });
  expect(hook.result.current.revision).toBe(2);
  expect(JSON.parse(hook.result.current.saved)).toEqual(input("8"));
  expect(hook.result.current.failure).toBeNull();
});

it("REQ-201 / D-191: 9玉の保存応答を失い8玉に変更しても、旧版を照合してから次を保存する", async () => {
  save
    .mockRejectedValueOnce(new Error("応答なし"))
    .mockResolvedValueOnce({ status: "ok", data: 1 })
    .mockResolvedValueOnce({ status: "ok", data: 2 });
  const hook = renderHook((qty: string) => useReceiptDraft(input(qty), true), {
    initialProps: "9",
  });
  await act(async () => {
    await expect(hook.result.current.flush()).rejects.toThrow("応答なし");
  });
  expect(hook.result.current.failure?.unknown).toBe(true);
  hook.rerender("8");
  await act(async () => {
    await hook.result.current.flush();
  });
  expect(save.mock.calls[1][0]).toEqual(save.mock.calls[0][0]);
  expect(save.mock.calls[2][0]).toMatchObject({ revision: 1, input: input("8") });
  expect(hook.result.current.dirty).toBe(false);
});

it("REQ-201 / TD-1460: 保存結果が不明なまま空にしたら、元の内容だけ照合する", async () => {
  save
    .mockRejectedValueOnce(new Error("応答なし"))
    .mockResolvedValueOnce({ status: "ok", data: 1 });
  const hook = renderHook(
    (empty: boolean) => useReceiptDraft(empty ? { ...input(""), rows: [] } : input("9"), !empty),
    { initialProps: false },
  );
  await act(async () => {
    await expect(hook.result.current.flush()).rejects.toThrow("応答なし");
  });
  hook.rerender(true);
  expect(hook.result.current).toMatchObject({ empty: true, failure: { unknown: true } });
  await act(async () => {
    await hook.result.current.flush();
  });
  expect(save).toHaveBeenCalledTimes(2);
  expect(save.mock.calls[1][0]).toEqual(save.mock.calls[0][0]);
  expect(hook.result.current).toMatchObject({ revision: 1, empty: true, failure: null });
  expect(JSON.parse(hook.result.current.saved)).toEqual(input("9"));
});

it("REQ-201 / TD-1460: 入力エラーを直したら、失敗した入力を再送せず訂正版だけ保存する", async () => {
  save
    .mockResolvedValueOnce({
      status: "error",
      error: {
        kind: "validation",
        message: "下書きの行を確認してください",
        field: null,
        error_id: null,
        stocktake_recovery: null,
      },
    })
    .mockResolvedValueOnce({ status: "ok", data: 1 });
  const hook = renderHook(
    (id: string) => {
      const draft = input("9");
      draft.rows[0].row_id = id;
      return useReceiptDraft(draft, true);
    },
    { initialProps: "" },
  );
  await act(async () => {
    await expect(hook.result.current.flush()).rejects.toThrow("下書きの行を確認してください");
  });
  expect(hook.result.current).toMatchObject({
    revision: 0,
    saved: "",
    dirty: true,
    writing: false,
    failure: { unknown: false },
  });
  hook.rerender("item-R");
  await act(async () => {
    await hook.result.current.flush();
  });
  expect(save).toHaveBeenCalledTimes(2);
  expect(save.mock.calls[1][0]).toEqual({
    draft_id: save.mock.calls[0][0].draft_id,
    revision: 0,
    input: input("9"),
  });
  expect(hook.result.current).toMatchObject({ revision: 1, dirty: false, failure: null });
});

it("REQ-201 / TD-1460: 切替前の保存操作が遅れても別の伝票に書き込まない", async () => {
  save.mockResolvedValueOnce({ status: "ok", data: 1 });
  const hook = renderHook(() => useReceiptDraft(input("9"), true));
  const previous = hook.result.current;
  act(() => {
    previous.reset();
  });
  expect(hook.result.current.id).not.toBe(previous.id);
  await act(async () => {
    await expect(previous.flush()).rejects.toThrow("別の入庫に切り替わりました");
  });
  expect(save).not.toHaveBeenCalled();
  expect(hook.result.current).toMatchObject({
    revision: 0,
    saved: "",
    writing: false,
    failure: null,
  });
});

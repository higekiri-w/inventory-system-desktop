import { act, renderHook, waitFor } from "@testing-library/react";
import { expect, it, vi, beforeEach } from "vitest";
import { commands, type DraftInput } from "@/lib/bindings";
import { useReceiptDraft } from "./useReceiptDraft";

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
  const hook = renderHook((qty: string) => useReceiptDraft(input(qty), true, false), {
    initialProps: "9",
  });
  await waitFor(() => {
    expect(save).toHaveBeenCalledTimes(1);
  });
  hook.rerender("8");
  expect(hook.result.current.writing).toBe(true);
  await act(async () => {
    release();
    await Promise.resolve();
  });
  expect(hook.result.current.dirty).toBe(true);
  await waitFor(() => {
    expect(hook.result.current.dirty).toBe(false);
  });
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
  const hook = renderHook((qty: string) => useReceiptDraft(input(qty), true, false), {
    initialProps: "9",
  });
  await waitFor(() => {
    expect(hook.result.current.revision).toBe(1);
  });
  hook.rerender("8");
  await waitFor(() => {
    expect(hook.result.current.failure).not.toBeNull();
  });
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
  const hook = renderHook((qty: string) => useReceiptDraft(input(qty), true, false), {
    initialProps: "9",
  });
  await waitFor(() => {
    expect(hook.result.current.failure?.unknown).toBe(true);
  });
  hook.rerender("8");
  await act(async () => {
    await hook.result.current.flush();
  });
  expect(save.mock.calls[1][0]).toEqual(save.mock.calls[0][0]);
  expect(save.mock.calls[2][0]).toMatchObject({ revision: 1, input: input("8") });
  expect(hook.result.current.dirty).toBe(false);
});

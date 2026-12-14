import { vi } from "vitest";
import { commands, type ReceivingDraft } from "@/lib/bindings";
import { makeMockDepartment } from "../../products/lib/test-fixtures";

// UI-02-D21: 従来の既存品の試験は、実際に保存した版と確定要求から伝票の内容を検査する。
// 新規行・応答喪失は別途、新しいコマンドを直接検査する。
export function installDraftFixtures() {
  const saved = new Map<string, ReceivingDraft>();
  vi.mocked(commands.listDepartments).mockResolvedValue({
    status: "ok",
    data: [makeMockDepartment()],
  });
  vi.mocked(commands.listReceivingDrafts).mockResolvedValue({ status: "ok", data: [] });
  vi.mocked(commands.lookupProductNumber).mockResolvedValue({ status: "ok", data: [] });
  vi.mocked(commands.saveReceivingDraft).mockImplementation((req) => {
    const revision = req.revision + 1;
    saved.set(req.draft_id, {
      ...req,
      state: "editing",
      review_row_ids: [],
      revision,
      updated_at: "2026-12-13T12:00:00",
      pending: null,
      result: null,
    });
    return Promise.resolve({ status: "ok", data: revision });
  });
  vi.mocked(commands.getReceivingDraft).mockImplementation((id) => {
    const data = saved.get(id);
    if (!data) throw new Error("下書きがありません");
    return Promise.resolve({ status: "ok", data });
  });
  vi.mocked(commands.commitReceivingDraft).mockImplementation(async (req) => {
    const draft = saved.get(req.draft_id);
    if (draft?.revision !== req.revision) throw new Error("保存した版と違います");
    const { rows, note, ...header } = draft.input;
    const response = await commands.createReceiving({
      ...header,
      note: note.trim() || null,
      idempotency_key: req.idempotency_key,
      items: rows.map((l) => ({
        product_code: l.product_code ?? "",
        quantity: Math.round(Number(l.quantity) * (l.stock_unit === "m" ? 100 : 1)),
        cost_price_centi: Math.round(Number(l.cost_price) * 100),
      })),
    });
    if (response.status === "error") return response;
    return {
      status: "ok",
      data: { receipt: response.data, products: { rows: [], reassigned: [], warnings: [] } },
    };
  });
}

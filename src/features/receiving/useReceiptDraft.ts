import { useCallback, useRef, useState } from "react";
import { commands, type DraftInput, type ReceivingDraft } from "@/lib/bindings";
import { describeError } from "@/lib/describe-error";
import { isInvokeError, unwrapResult, type InvokeError } from "@/lib/invoke";
import { createPrefixedIdempotencyKey } from "@/lib/request-helpers";
import type { EntryRow } from "../products/lib/batch-entry";
import type { ReceivingFormValues } from "./types";

export function draftInput(values: ReceivingFormValues, entries: EntryRow[]): DraftInput {
  const {
    supplierId: supplier_id,
    wholesalerId: wholesaler_id,
    receivingDate: receiving_date,
    slipDate: slip_date,
    note,
  } = values;
  return {
    supplier_id,
    wholesaler_id,
    receiving_date,
    slip_date,
    note,
    rows: [
      ...values.rows.map((row) => ({
        row_id: row.rowId,
        auto_numbers: row.autoNumbers,
        product_code: row.productCode,
        product_name: row.productName,
        quantity: row.quantity,
        cost_price: row.costPrice,
        stock_unit: row.stockUnit,
        new_product: null,
      })),
      ...entries.map(({ row_id, product_name, stock_unit, quantity, cost_price, new_product }) => ({
        row_id,
        auto_numbers: [],
        product_name,
        stock_unit,
        quantity,
        cost_price,
        new_product,
        product_code: null,
      })),
    ],
  };
}
export function toForm(input: DraftInput): ReceivingFormValues {
  return {
    supplierId: input.supplier_id,
    wholesalerId: input.wholesaler_id,
    receivingDate: input.receiving_date,
    slipDate: input.slip_date,
    note: input.note,
    rows: input.rows.flatMap((l) =>
      l.product_code === null
        ? []
        : [
            {
              rowId: l.row_id,
              autoNumbers: l.auto_numbers ?? [],
              productCode: l.product_code,
              productName: l.product_name,
              stockUnit: l.stock_unit,
              quantity: l.quantity,
              costPrice: l.cost_price,
            },
          ],
    ),
  };
}
export function toEntries(input: DraftInput): EntryRow[] {
  return input.rows.flatMap((l) =>
    l.new_product
      ? [{ ...l, new_product: l.new_product, syncTouched: true, pluTouched: true }]
      : [],
  );
}

function session(d?: ReceivingDraft) {
  return {
    id: d?.draft_id ?? createPrefixedIdempotencyKey("draft"),
    revision: d?.revision ?? 0,
    saved: d ? JSON.stringify(draftInput(toForm(d.input), toEntries(d.input))) : "",
    uncertain: "",
    conflict: null as InvokeError | null,
    tail: Promise.resolve(),
    waiting: 0,
  };
}
export function useReceiptDraft(input: DraftInput, changed: boolean) {
  const [first] = useState(() => session());
  const current = useRef(first);
  const [version, setVersion] = useState({ id: first.id, revision: 0 });
  const [saved, setSaved] = useState("");
  const [writing, setWriting] = useState(false);
  const [failure, setFailure] = useState<{
    message: string;
    unknown: boolean;
    conflict: boolean;
  } | null>(null);
  const serialized = JSON.stringify(input);
  const differs = serialized !== saved;
  const unresolved = failure !== null && (failure.unknown || failure.conflict);
  const empty = !changed && ((!!saved && differs) || unresolved);
  const dirty = changed && (differs || unresolved);
  const reset = useCallback((draft?: ReceivingDraft) => {
    const next = session(draft);
    current.current = next;
    setVersion({ id: next.id, revision: next.revision });
    setSaved(next.saved);
    setWriting(false);
    setFailure(null);
  }, []);
  // 伝票をまたいで完了通知を使わない。先行する保存の版で次の変更を送る。
  const flush = useCallback(async () => {
    const s = current.current;
    if (s.id !== version.id) throw new Error("別の入庫に切り替わりました");
    if (s.revision !== version.revision) throw new Error("下書きの版が変わりました");

    s.waiting++;
    setWriting(true);
    const run = s.tail.then(async () => {
      if (s !== current.current) throw new Error("別の入庫に切り替わりました");
      // 競合した版では、すでに待っていた保存も含めて再送しない。
      if (s.conflict) throw s.conflict;
      // 応答を受け取れなかった保存は同じ版・内容で再照合し、次の編集で上書きしない。
      // 入力をすべて消した場合も、応答を失った直前の版だけ照合し、空の伝票では上書きしない。
      const attempts = new Set<string>();
      if (s.uncertain) attempts.add(s.uncertain);
      if (changed) attempts.add(serialized);
      for (const snapshot of attempts) {
        if (snapshot === s.saved) continue;
        const data = JSON.parse(snapshot) as DraftInput;
        s.uncertain = snapshot;
        const revision = await unwrapResult(
          commands.saveReceivingDraft({ draft_id: s.id, revision: s.revision, input: data }),
          { source: "commands", cmd: "save_receiving_draft" },
        );
        if (current.current !== s) throw new Error("別の入庫に切り替わりました");
        s.revision = revision;
        s.saved = snapshot;
        s.uncertain = "";
        setVersion({ id: s.id, revision });
        setSaved(snapshot);
      }
      setFailure(null);
    });
    s.tail = run.catch(() => undefined);
    try {
      await run;
      return { draft_id: s.id, revision: s.revision };
    } catch (e) {
      const unknown = !isInvokeError(e) || e.cmdError.kind === "internal";
      const conflict = isInvokeError(e) && e.cmdError.kind === "idempotency_conflict";
      if (!unknown) s.uncertain = "";
      if (conflict) s.conflict = e;
      if (s === current.current) setFailure({ message: describeError(e), unknown, conflict });
      throw e;
    } finally {
      s.waiting--;
      if (s === current.current && s.waiting === 0) setWriting(false);
    }
  }, [changed, serialized, version]);
  return {
    ...version,
    dirty,
    empty,
    writing,
    saved,
    failure,
    flush,
    reset,
  };
}

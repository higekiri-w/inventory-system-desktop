import { useState, useLayoutEffect, useRef } from "react";
import { useQuery } from "@tanstack/react-query";
import { Button } from "@/components/ui/button";
import { commands, type DraftSummary, type ReceivingDraft, type Wholesaler } from "@/lib/bindings";
import { describeError } from "@/lib/describe-error";
import { unwrapResult } from "@/lib/invoke";
import { formatDateTime } from "@/lib/date-time";
import { queryKeys } from "@/lib/query-keys";

export function DraftList({
  onOpen,
  onStart,
  wholesalers,
}: {
  onOpen: (draft: ReceivingDraft) => void;
  onStart: () => void;
  wholesalers: Wholesaler[];
}) {
  const active = useRef(true);
  useLayoutEffect(() => {
    active.current = true;
    return () => {
      active.current = false;
    };
  }, []);
  const [view, setView] = useState("active");
  const [page, setPage] = useState(1);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [remove, setRemove] = useState<DraftSummary | null>(null);
  const [undo, setUndo] = useState<DraftSummary | null>(null);
  const [newReceipt, setNewReceipt] = useState(false);
  const list = useQuery({
    queryKey: queryKeys.receivings.drafts(view, page),
    retry: false,
    staleTime: 0,
    gcTime: 0,
    queryFn: () =>
      unwrapResult(commands.listReceivingDrafts(view, page), {
        source: "commands",
        cmd: "list_receiving_drafts",
      }),
  });
  function switchView(to: string) {
    setPage(1);
    setView(to);
    setRemove(null);
    setError("");
  }
  async function act(row: DraftSummary, action: "open" | "remove" | "restore") {
    setError("");
    setBusy(true);
    try {
      if (action === "open") {
        onStart();
        const d = await unwrapResult(commands.getReceivingDraft(row.draft_id), {
          source: "commands",
          cmd: "get_receiving_draft",
        });
        if (d.draft_id !== row.draft_id || d.revision !== row.revision || d.state !== row.state)
          throw new Error("下書きが更新されています。一覧を更新してください");
        if (active.current) onOpen(d);
      } else {
        const deleted = action === "remove";
        const version = await unwrapResult(
          commands.setReceivingDraftDeleted(row.draft_id, row.revision, deleted),
          { source: "commands", cmd: "set_receiving_draft_deleted" },
        );
        setUndo(deleted ? { ...row, revision: version, state: "deleted" } : null);
        setRemove(null);
        setNewReceipt(false);
        if (!deleted) switchView("active");
        await list.refetch();
      }
    } catch (e) {
      setError(describeError(e));
      void list.refetch();
    } finally {
      setBusy(false);
    }
  }
  const rows = list.data ?? [];
  return (
    <fieldset className="space-y-2" disabled={busy}>
      <div className="flex flex-wrap gap-2">
        {Object.entries({
          active: "入力中の入庫",
          committed: "確定結果を見る",
          deleted: "削除した下書き",
        }).map(([key, title]) => (
          <Button
            key={key}
            variant={view === key ? "secondary" : "outline"}
            aria-pressed={view === key}
            onClick={() => {
              switchView(key);
              setNewReceipt(false);
            }}
          >
            {title}
          </Button>
        ))}
      </div>
      {(list.isError || error) && (
        <p role="alert">
          一覧を確認できませんでした。{error || describeError(list.error)}{" "}
          <Button onClick={() => void list.refetch()}>再試行</Button>
        </p>
      )}
      {undo && (
        <div role="status">
          下書きを削除しました。
          <Button variant="outline" onClick={() => void act(undo, "restore")}>
            削除を取り消す
          </Button>
        </div>
      )}
      {!newReceipt &&
        rows.map((row) => (
          <div
            key={row.draft_id}
            className="flex flex-wrap items-center gap-3 rounded-md border p-3"
          >
            <div className="mr-auto">
              <strong>
                {wholesalers.find((w) => w.id === row.wholesaler_id)?.name ?? "問屋未指定"}
                {row.receiving_date}着
              </strong>
              <p>
                {row.names.join(" ／ ")} {row.count}行
              </p>
              <p>最終保存 {formatDateTime(row.updated_at)}</p>
            </div>
            {row.state === "deleted" ? (
              <Button onClick={() => void act(row, "restore")}>下書きを復帰</Button>
            ) : (
              <Button onClick={() => void act(row, "open")}>
                {row.state === "committed"
                  ? "結果を開く"
                  : row.state === "pending"
                    ? "確定待ちを確認"
                    : "続きを開く"}
              </Button>
            )}
            {row.state === "editing" &&
              (remove?.draft_id === row.draft_id ? (
                <div>
                  この下書きだけを削除しますか？
                  <Button
                    variant="outline"
                    onClick={() => {
                      setRemove(null);
                    }}
                  >
                    やめる
                  </Button>
                  <Button variant="destructive" onClick={() => void act(row, "remove")}>
                    この下書きを削除
                  </Button>
                </div>
              ) : (
                <Button
                  variant="outline"
                  onClick={() => {
                    setRemove(row);
                  }}
                >
                  下書きを削除
                </Button>
              ))}
          </div>
        ))}
      {!newReceipt && view !== "active" && list.isSuccess && rows.length === 0 && (
        <p>該当する記録はありません。</p>
      )}
      {page > 1 && (
        <Button
          onClick={() => {
            setPage(page - 1);
          }}
        >
          前へ
        </Button>
      )}
      {rows.length === 200 && (
        <Button
          onClick={() => {
            setPage(page + 1);
          }}
        >
          次へ
        </Button>
      )}
      {!newReceipt && rows.length > 0 && (
        <Button
          variant="outline"
          onClick={() => {
            onStart();
            switchView("active");
            setNewReceipt(true);
          }}
        >
          別の入庫を始める
        </Button>
      )}
    </fieldset>
  );
}

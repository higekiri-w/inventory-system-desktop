// UI-15 取引先管理の「問屋」の節。設計: docs/function-design/78-ui-supplier-management.md §78.7a（REQ-108、D-178）

import { useState, type KeyboardEvent } from "react";
import { toast } from "sonner";

import { ListSkeleton } from "@/components/patterns/ListSkeleton";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import type { Wholesaler } from "@/lib/bindings";
import { describeError } from "@/lib/describe-error";
import { useSaveWholesaler, useWholesalers } from "../hooks/useWholesalers";

const EMPTY_NAME_MESSAGE = "問屋名を入力してください";

function cutoffLabel(cutoff: string | null): string {
  return cutoff === null ? "境なし（届いた日で分けます）" : `${cutoff} までの伝票が年内`;
}

function WholesalerRow({ wholesaler }: { wholesaler: Wholesaler }) {
  const mutation = useSaveWholesaler();
  const [editing, setEditing] = useState(false);
  const [name, setName] = useState(wholesaler.name);
  const [cutoff, setCutoff] = useState(wholesaler.year_end_cutoff ?? "");
  const [error, setError] = useState<string | null>(null);

  const cancel = () => {
    setEditing(false);
    setError(null);
  };
  const submit = async () => {
    if (name.trim() === "") {
      setError(EMPTY_NAME_MESSAGE);
      return;
    }
    setError(null);
    try {
      await mutation.mutateAsync({
        wholesalerId: wholesaler.id,
        name: name.trim(),
        yearEndCutoff: cutoff,
      });
      setEditing(false);
      toast.success("問屋を変更しました");
    } catch (caught) {
      setError(describeError(caught, "問屋を変更できませんでした"));
    }
  };
  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Escape" && !mutation.isPending) {
      event.preventDefault();
      cancel();
    }
    if (event.key === "Enter" && !event.nativeEvent.isComposing) {
      event.preventDefault();
      void submit();
    }
  };

  if (!editing) {
    return (
      <TableRow>
        <TableCell className="min-w-64">{wholesaler.name}</TableCell>
        <TableCell>{cutoffLabel(wholesaler.year_end_cutoff)}</TableCell>
        <TableCell>
          <Button
            type="button"
            size="sm"
            variant="outline"
            aria-label={`${wholesaler.name}を変更`}
            onClick={() => {
              setName(wholesaler.name);
              setCutoff(wholesaler.year_end_cutoff ?? "");
              setEditing(true);
            }}
          >
            変更
          </Button>
        </TableCell>
      </TableRow>
    );
  }
  return (
    <TableRow>
      <TableCell className="min-w-64 space-y-2 align-top">
        <Input
          aria-label={`${wholesaler.name}の新しい問屋名`}
          value={name}
          disabled={mutation.isPending}
          onChange={(event) => {
            setName(event.target.value);
            setError(null);
          }}
          onKeyDown={onKeyDown}
        />
        {error !== null ? (
          <Alert variant="destructive" role="alert">
            <AlertDescription>{error}</AlertDescription>
          </Alert>
        ) : null}
      </TableCell>
      <TableCell className="align-top">
        <Input
          aria-label={`${wholesaler.name}の年内の境`}
          placeholder="12-20"
          value={cutoff}
          disabled={mutation.isPending}
          onChange={(event) => {
            setCutoff(event.target.value);
            setError(null);
          }}
          onKeyDown={onKeyDown}
        />
      </TableCell>
      <TableCell className="align-top">
        <div className="flex gap-2">
          <Button
            type="button"
            size="sm"
            variant="outline"
            disabled={mutation.isPending}
            onClick={cancel}
          >
            キャンセル
          </Button>
          <Button
            type="button"
            size="sm"
            disabled={mutation.isPending}
            onClick={() => void submit()}
          >
            {mutation.isPending ? "保存中" : "保存"}
          </Button>
        </div>
      </TableCell>
    </TableRow>
  );
}

export function WholesalerSection() {
  const wholesalersQuery = useWholesalers();
  const createMutation = useSaveWholesaler();
  const [name, setName] = useState("");
  const [cutoff, setCutoff] = useState("");
  const [error, setError] = useState<string | null>(null);

  const add = async () => {
    const trimmed = name.trim();
    if (trimmed === "") {
      setError(EMPTY_NAME_MESSAGE);
      return;
    }
    setError(null);
    try {
      const created = await createMutation.mutateAsync({ name: trimmed, yearEndCutoff: cutoff });
      setName("");
      setCutoff("");
      toast.success(`問屋「${created.name}」を追加しました`);
    } catch (caught) {
      setError(describeError(caught, "問屋を追加できませんでした"));
    }
  };

  return (
    <section className="space-y-4 rounded-md border p-4" aria-labelledby="wholesaler-section-title">
      <div className="space-y-1">
        <h2 id="wholesaler-section-title" className="text-xl font-semibold">
          問屋
        </h2>
        <p className="text-sm text-muted-foreground">
          納品書を出す仕入先です。入庫のときに選びます。年内の境を入れると、棚卸しの評価額から翌年の請求になる仕入れを外します。
        </p>
        <p className="text-sm text-muted-foreground">
          境を変えても、完了した棚卸しの評価額は変わりません。
        </p>
      </div>

      <form
        className="grid gap-3 sm:grid-cols-[minmax(0,1fr)_minmax(0,1fr)_auto] sm:items-start"
        onSubmit={(event) => {
          event.preventDefault();
          void add();
        }}
      >
        <div className="space-y-1">
          <Label htmlFor="wholesaler-new-name">問屋名</Label>
          <Input
            id="wholesaler-new-name"
            value={name}
            disabled={createMutation.isPending}
            onChange={(event) => {
              setName(event.target.value);
              setError(null);
            }}
          />
        </div>
        <div className="space-y-1">
          <Label htmlFor="wholesaler-new-cutoff">年内の境</Label>
          <Input
            id="wholesaler-new-cutoff"
            placeholder="12-20"
            value={cutoff}
            disabled={createMutation.isPending}
            aria-describedby="wholesaler-new-cutoff-description"
            onChange={(event) => {
              setCutoff(event.target.value);
              setError(null);
            }}
          />
          <p id="wholesaler-new-cutoff-description" className="text-sm text-muted-foreground">
            この日までの伝票が年内です。月末締め・現金・前払いの問屋は空のままにします
          </p>
        </div>
        <Button type="submit" className="sm:mt-6" disabled={createMutation.isPending}>
          {createMutation.isPending ? "追加中" : "問屋を追加"}
        </Button>
        {error !== null ? (
          <Alert variant="destructive" role="alert" className="sm:col-span-3">
            <AlertDescription>{error}</AlertDescription>
          </Alert>
        ) : null}
      </form>

      {wholesalersQuery.isLoading ? (
        <ListSkeleton rows={2} columns={3} />
      ) : wholesalersQuery.isError ? (
        <Alert variant="destructive" role="alert">
          <AlertTitle>問屋を読み込めませんでした</AlertTitle>
          <AlertDescription className="space-y-2">
            <p>{describeError(wholesalersQuery.error)}</p>
            <Button type="button" variant="outline" onClick={() => void wholesalersQuery.refetch()}>
              再試行
            </Button>
          </AlertDescription>
        </Alert>
      ) : wholesalersQuery.data?.length === 0 ? (
        <p className="text-sm text-muted-foreground">問屋はまだ登録されていません。</p>
      ) : wholesalersQuery.data ? (
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>問屋名</TableHead>
              <TableHead>年内の境</TableHead>
              <TableHead>操作</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {wholesalersQuery.data.map((wholesaler) => (
              <WholesalerRow key={wholesaler.id} wholesaler={wholesaler} />
            ))}
          </TableBody>
        </Table>
      ) : null}
    </section>
  );
}

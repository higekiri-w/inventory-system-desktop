// src/features/stock-history/StockHistoryPage.tsx
//
// UI-06d 在庫の履歴。全商品の在庫の動きを新しい順に並べ、選んだ 1 行の中身を右に出す。
// 設計: docs/function-design/81-ui-stock-history.md

import { defaultStringifySearch, Link } from "@tanstack/react-router";
import { PackageSearch } from "lucide-react";
import { useEffect, useRef, useState, type KeyboardEvent, type ReactNode, type Ref } from "react";

import { EmptyState } from "@/components/patterns/EmptyState";
import { Pagination, PaginationSummary } from "@/components/patterns/Pagination";
import { SearchBar } from "@/components/patterns/SearchBar";
import { WorkFrame } from "@/components/patterns/WorkFrame";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { MonthNavigator } from "@/features/monthly-sales/components/MonthNavigator";
import { StockWithRecheck } from "@/features/stock-inquiry/components/StockRecheckBadge";
import { StockRecheckNotice } from "@/features/stock-inquiry/components/StockRecheckNotice";
import { formatStockDisplay } from "@/features/stock-inquiry/lib/format-stock-display";
import { MovementQuantity } from "@/features/stock-movements/components/MovementTable";
import type { StockHistoryRow } from "@/lib/bindings";
import { formatDateTime } from "@/lib/date-time";
import { describeError } from "@/lib/describe-error";
import { scrollPageToTop } from "@/lib/page-scroll";
import { getLocalDateString } from "@/lib/request-helpers";
import { cn } from "@/lib/utils";
import {
  cutKeyword,
  formatHistoryDay,
  isDefaultFilter,
  normalizeStockHistorySearch,
  STOCK_HISTORY_GROUP_LABELS,
  STOCK_HISTORY_GROUPS,
  STOCK_HISTORY_PERIOD_LABELS,
  STOCK_HISTORY_PERIODS,
  stockHistoryRowId,
  toStockHistoryQuery,
  type NormalizedStockHistorySearch,
  type StockHistorySearch,
} from "./types";
import { useCurrentStock, useStockHistory } from "./useStockHistory";

export interface StockHistoryPageProps {
  search: StockHistorySearch;
  onSearchChange: (
    updater: (prev: StockHistorySearch) => StockHistorySearch,
    options?: { replace: boolean; resetScroll: boolean },
  ) => void;
}

export function StockHistoryPage({ search, onSearchChange }: StockHistoryPageProps) {
  const today = getLocalDateString();
  const normalized = normalizeStockHistorySearch(search, today);
  const historyQuery = useStockHistory(toStockHistoryQuery(normalized, today));
  const { isFetching, isError } = historyQuery;
  // 読み直しに失敗したときは、前に読んだ行も使わない（UI-06d-D10）
  const data = isError ? undefined : historyQuery.data;
  const rows = data?.items ?? [];

  // 行の中身は state に写さず、読取りの結果から毎回引く。選んでいなければ先頭の行
  const firstRow = rows.length > 0 ? rows[0] : undefined;
  const current =
    search.selected === undefined
      ? firstRow
      : rows.find((row) => stockHistoryRowId(row) === search.selected);
  const currentId = current && stockHistoryRowId(current);

  // 選んだ行で画面に入ったときと「この商品だけを見る」を押したときに、読み終えた一覧で 1 回だけ見える所へ動かす
  const revealRef = useRef(search.selected !== undefined);
  const currentRowRef = useRef<HTMLTableRowElement>(null);
  useEffect(() => {
    if (!revealRef.current || data === undefined || isFetching) return;
    revealRef.current = false;
    if (search.selected !== undefined) currentRowRef.current?.scrollIntoView({ block: "nearest" });
  }, [data, isFetching, search.selected]);

  // 条件を変えると、前の一覧のページと選んだ行を外して先頭から見せる
  const changeFilter = (patch: Partial<StockHistorySearch>) => {
    onSearchChange((prev) => ({ ...prev, page: undefined, selected: undefined, ...patch }));
    scrollPageToTop();
  };
  const selectRow = (selected: string) => {
    onSearchChange((prev) => ({ ...prev, selected }), { replace: true, resetScroll: false });
  };
  const showOnlyProduct = (product: string, selected: string) => {
    revealRef.current = true;
    onSearchChange((prev) => ({
      ...prev,
      q: undefined,
      kind: undefined,
      page: undefined,
      // 検索語を消した後の URL には、画面では 30 日と読む period=all が残る。出ている期間のほうを引き継ぐ
      period: prev.period && normalized.period,
      product,
      selected,
    }));
  };
  const toFirstPage = () => {
    changeFilter({});
  };
  const resetFilters = () => {
    onSearchChange(() => ({}));
    scrollPageToTop();
  };

  let list: ReactNode;
  let status: ReactNode;
  if (isError) {
    status = "在庫の履歴を読めませんでした";
    list = (
      <Alert variant="destructive" className="m-4 w-auto">
        <AlertTitle>在庫の履歴を読めませんでした</AlertTitle>
        <AlertDescription>
          <p>{describeError(historyQuery.error)}</p>
          <Button
            type="button"
            variant="outline"
            disabled={isFetching}
            onClick={() => void historyQuery.refetch()}
          >
            もう一度読む
          </Button>
        </AlertDescription>
      </Alert>
    );
  } else if (data === undefined) {
    status = "読み込んでいます…";
    list = (
      <div className="space-y-2 p-4">
        <Skeleton className="h-10 w-full" />
        <Skeleton className="h-10 w-full" />
        <Skeleton className="h-10 w-full" />
      </div>
    );
  } else if (rows.length === 0 && data.total_count > 0) {
    status = `このページに記録はありません（全 ${data.total_count.toLocaleString("ja-JP")} 件）`;
    list = (
      <div className="p-4">
        <EmptyState
          icon={PackageSearch}
          title="このページに記録はありません"
          action={
            <Button type="button" variant="outline" onClick={toFirstPage}>
              最初のページへ
            </Button>
          }
        />
      </div>
    );
  } else {
    const pagination = {
      page: data.page,
      perPage: data.per_page,
      totalCount: data.total_count,
    };
    status = <PaginationSummary {...pagination} />;
    list =
      rows.length === 0 ? (
        <div className="p-4">
          <EmptyState
            icon={PackageSearch}
            {...emptyMessage(normalized)}
            action={
              isDefaultFilter(normalized) ? undefined : (
                <Button type="button" variant="outline" onClick={resetFilters}>
                  絞り込みを解除
                </Button>
              )
            }
          />
        </div>
      ) : (
        <>
          <HistoryTable
            rows={rows}
            currentId={currentId}
            currentRowRef={currentRowRef}
            today={today}
            onSelect={selectRow}
          />
          <div className="p-4">
            <Pagination
              {...pagination}
              onPageChange={(page) => {
                changeFilter({ page });
              }}
            />
          </div>
        </>
      );
  }

  // 前に読んだ結果を出している間は、件数を言い切らない（UI-06d-D10）
  if (isFetching && historyQuery.data !== undefined) status = "読み直しています…";

  return (
    <WorkFrame
      title="在庫の履歴"
      filters={
        <HistoryFilters
          search={normalized}
          q={search.q ?? ""}
          productName={firstRow?.product_name}
          onChange={changeFilter}
          onShowAllProducts={() => {
            changeFilter({
              product: undefined,
              period: search.period === "all" ? undefined : search.period,
            });
          }}
        />
      }
      list={list}
      detailLabel="選んだ記録"
      detail={
        current && currentId !== undefined ? (
          <HistoryDetail
            row={current}
            today={today}
            // 押していない先頭の行も、戻ったときに同じ行が出るよう selected に入れる（UI-06d-D7）
            returnTo={`/inventory/history${defaultStringifySearch({ ...search, selected: currentId })}`}
            onShowOnlyProduct={
              normalized.product === undefined
                ? () => {
                    showOnlyProduct(current.product_code, currentId);
                  }
                : undefined
            }
          />
        ) : data !== undefined && !isFetching && search.selected !== undefined ? (
          // 先頭の行に黙って替えると、取り消した記録と取り違える（UI-06d-D8）
          <div className="space-y-3">
            <p>選んでいた記録は、この一覧にありません。</p>
            <CanceledRecordsLink />
          </div>
        ) : null
      }
      status={status}
    />
  );
}

/** 0 件の見出しと次の一手。期間を絞っているときは、期間の外に動きがあるかもしれない */
function emptyMessage({ period, canReadAll, product }: NormalizedStockHistorySearch) {
  if (period !== "all") {
    return {
      title: "この期間に在庫の動きはありません",
      description: canReadAll
        ? "期間を「すべて」にすると、もっと前の動きも探せます"
        : "期間を長くするか、前の月を選んでください",
    };
  }
  return {
    title: "在庫の動きはありません",
    description:
      product === undefined
        ? "検索語か「何があったか」を変えてください"
        : "「何があったか」を変えてください",
  };
}

/** 取り消した記録を見る道は、入出庫履歴の状態「取消済み」（UI-06d-D5） */
function CanceledRecordsLink() {
  return (
    <Button asChild variant="outline">
      <Link to="/inventory/records" search={{ status: "canceled" }}>
        取り消した記録を見る
      </Link>
    </Button>
  );
}

interface HistoryFiltersProps {
  search: NormalizedStockHistorySearch;
  /** 検索欄に出す、URL のままの検索語（空白を除いた値を戻すと、打っている途中の字が変わる） */
  q: string;
  /** 読めた行の商品名（1 つの商品に絞ったときに使う） */
  productName: string | undefined;
  onChange: (patch: Partial<StockHistorySearch>) => void;
  onShowAllProducts: () => void;
}

function HistoryFilters({
  search,
  q,
  productName,
  onChange,
  onShowAllProducts,
}: HistoryFiltersProps) {
  // 切った検索語が今の q と同じだと SearchBar の value が変わらず、欄に長い字が残る。key を替えて作り直す
  const [cutCount, setCutCount] = useState(0);
  return (
    <div className="flex flex-wrap items-end gap-3">
      {search.product === undefined ? (
        <SearchBar
          key={cutCount}
          value={q}
          debounceMs={200}
          label="商品名か番号"
          placeholder="商品名・商品コード・JAN・メーカー品番"
          inputClassName="w-80"
          onSearchChange={(value) => {
            const keyword = cutKeyword(value);
            if (keyword !== value) setCutCount((count) => count + 1);
            onChange({ q: keyword === "" ? undefined : keyword });
          }}
        />
      ) : (
        <ProductFilter
          productCode={search.product}
          productName={productName}
          onShowAllProducts={onShowAllProducts}
        />
      )}
      <div className="grid gap-1">
        <Label htmlFor="stock-history-kind" className="font-normal text-muted-foreground">
          何があったか
        </Label>
        <Select
          value={search.kind ?? "all"}
          onValueChange={(value) => {
            onChange({ kind: STOCK_HISTORY_GROUPS.find((group) => group === value) });
          }}
        >
          <SelectTrigger id="stock-history-kind" className="w-48">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="all">すべて</SelectItem>
            {STOCK_HISTORY_GROUPS.map((group) => (
              <SelectItem key={group} value={group}>
                {STOCK_HISTORY_GROUP_LABELS[group]}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </div>
      <div className="grid gap-1">
        <Label htmlFor="stock-history-period" className="font-normal text-muted-foreground">
          期間
        </Label>
        <Select
          value={search.period}
          onValueChange={(value) => {
            onChange({
              period: STOCK_HISTORY_PERIODS.find((period) => period === value),
              month: undefined,
            });
          }}
        >
          <SelectTrigger id="stock-history-period" className="w-32">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {STOCK_HISTORY_PERIODS.filter((period) => period !== "all" || search.canReadAll).map(
              (period) => (
                <SelectItem key={period} value={period}>
                  {STOCK_HISTORY_PERIOD_LABELS[period]}
                </SelectItem>
              ),
            )}
          </SelectContent>
        </Select>
      </div>
      {search.period === "month" ? (
        <MonthNavigator
          month={search.month}
          onChange={(month) => {
            onChange({ month });
          }}
        />
      ) : null}
      <CanceledRecordsLink />
    </div>
  );
}

interface ProductFilterProps {
  productCode: string;
  productName: string | undefined;
  onShowAllProducts: () => void;
}

/** 1 つの商品に絞っている間、検索欄の代わりに出す */
function ProductFilter({ productCode, productName, onShowAllProducts }: ProductFilterProps) {
  // 行が 1 つも無いときの商品名は、右の今の在庫と同じ読取りから引く
  const stockQuery = useCurrentStock(productCode);
  const name = productName ?? stockQuery.data?.product.name ?? productCode;
  // 押した「この商品だけを見る」は消えるので、focus をここへ移す（検索欄も出たときに focus を受ける）
  const buttonRef = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    buttonRef.current?.focus({ preventScroll: true });
  }, []);
  return (
    <div className="flex min-h-9 items-center gap-3">
      <p className="font-semibold">{name} だけを見ています</p>
      <Button ref={buttonRef} type="button" variant="outline" onClick={onShowAllProducts}>
        すべての商品に戻す
      </Button>
    </div>
  );
}

interface HistoryTableProps {
  rows: StockHistoryRow[];
  currentId: string | undefined;
  currentRowRef: Ref<HTMLTableRowElement>;
  today: string;
  onSelect: (id: string) => void;
}

// 増減の「増加・減少」は共有の MovementQuantity が 12px で出す。この画面の中だけ 14px にする
const QUANTITY_LABEL_SIZE = "[&_.text-xs]:text-sm";

function HistoryTable({ rows, currentId, currentRowRef, today, onSelect }: HistoryTableProps) {
  // Tab で止まるのは 1 行だけにする（選んだ行。無ければ先頭の行）
  const tabStopId = currentId ?? stockHistoryRowId(rows[0]);
  const handleKeyDown = (event: KeyboardEvent<HTMLButtonElement>, index: number) => {
    const moves: Partial<Record<string, number>> = {
      ArrowUp: index - 1,
      ArrowDown: index + 1,
      Home: 0,
      End: rows.length - 1,
    };
    const next = moves[event.key];
    if (next === undefined || next < 0 || next >= rows.length) return;
    event.preventDefault();
    onSelect(stockHistoryRowId(rows[next]));
    const row = event.currentTarget.closest("tbody")?.children[next];
    row?.querySelector("button")?.focus({ preventScroll: true });
    row?.scrollIntoView({ block: "nearest" });
  };
  return (
    <Table aria-label="在庫の動き" className={cn("text-base", QUANTITY_LABEL_SIZE)}>
      <TableHeader>
        <TableRow>
          <TableHead className="pl-6">日</TableHead>
          <TableHead>商品</TableHead>
          <TableHead>何があったか</TableHead>
          <TableHead>増減</TableHead>
          <TableHead className="pr-4 text-right">記録したときの在庫</TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        {rows.map((row, index) => {
          const id = stockHistoryRowId(row);
          const isCurrent = id === currentId;
          const { business_date: date, movement, count } = row.item;
          const isSameDay = index > 0 && rows[index - 1].item.business_date === date;
          const day = formatHistoryDay(date, today);
          const group = STOCK_HISTORY_GROUP_LABELS[row.group];
          return (
            // 行のどこを押しても選べる。キーボードは商品名の button から入り、click が行へ届く
            <TableRow
              key={id}
              ref={isCurrent ? currentRowRef : undefined}
              aria-current={isCurrent ? "true" : undefined}
              className={cn(
                "cursor-pointer",
                isCurrent &&
                  "bg-ongoing-soft hover:bg-ongoing-soft forced-colors:outline-2 forced-colors:-outline-offset-2",
              )}
              onClick={() => {
                onSelect(id);
              }}
            >
              <TableCell className="pl-6 tabular-nums">
                <span className={isSameDay ? "sr-only" : undefined}>{day}</span>
              </TableCell>
              <TableCell className="min-w-48 whitespace-normal">
                <Button
                  type="button"
                  variant="ghost"
                  tabIndex={id === tabStopId ? 0 : -1}
                  aria-current={isCurrent ? "true" : undefined}
                  // 同じ商品の行が並んでも、button だけをたどって区別できるようにする
                  aria-label={`${row.product_name} ${day} ${group}`}
                  onKeyDown={(event) => {
                    handleKeyDown(event, index);
                  }}
                  className={cn(
                    "h-auto w-full justify-start px-1 py-1 text-left text-base whitespace-normal hover:bg-transparent",
                    isCurrent ? "font-bold" : "font-normal",
                  )}
                >
                  {row.product_name}
                </Button>
              </TableCell>
              <TableCell>{group}</TableCell>
              <TableCell>
                {movement ? (
                  <MovementQuantity quantity={movement.quantity} unit={row.stock_unit} />
                ) : (
                  "—"
                )}
              </TableCell>
              <TableCell className="pr-4 text-right tabular-nums">
                {movement ? formatStockDisplay(movement.stock_after, row.stock_unit) : null}
                {count ? (
                  <>
                    <span className="mr-2 text-sm text-muted-foreground">記録した数</span>
                    {formatStockDisplay(count.count_value, row.stock_unit)}
                  </>
                ) : null}
              </TableCell>
            </TableRow>
          );
        })}
      </TableBody>
    </Table>
  );
}

interface HistoryDetailProps {
  row: StockHistoryRow;
  today: string;
  returnTo: string;
  /** すでに商品を 1 つに絞っているときは渡さない */
  onShowOnlyProduct: (() => void) | undefined;
}

function HistoryDetail({ row, today, returnTo, onShowOnlyProduct }: HistoryDetailProps) {
  const { business_date: date, saved_at: savedAt, movement, count } = row.item;
  const source = movement?.source ?? count?.source ?? null;
  return (
    <div className="space-y-5">
      <div>
        <h2 className="text-xl font-semibold break-words">{row.product_name}</h2>
        <p className="font-mono text-sm break-all text-muted-foreground">{row.product_code}</p>
      </div>
      <dl
        className={cn(
          "grid grid-cols-[auto_1fr] gap-x-4 gap-y-2 [&>dt]:text-muted-foreground",
          QUANTITY_LABEL_SIZE,
        )}
      >
        <dt>日</dt>
        <dd>{formatHistoryDay(date, today)}</dd>
        <dt>何があったか</dt>
        <dd>{STOCK_HISTORY_GROUP_LABELS[row.group]}</dd>
        <dt>増減</dt>
        <dd>
          {movement ? <MovementQuantity quantity={movement.quantity} unit={row.stock_unit} /> : "—"}
        </dd>
        {movement ? (
          <>
            <dt>記録したときの在庫</dt>
            <dd>{formatStockDisplay(movement.stock_after, row.stock_unit)}</dd>
          </>
        ) : null}
        {count ? (
          <>
            <dt>記録した数</dt>
            <dd>{formatStockDisplay(count.count_value, row.stock_unit)}</dd>
          </>
        ) : null}
        <dt>保存した日時</dt>
        <dd className="tabular-nums">{formatDateTime(savedAt)}</dd>
      </dl>
      {source ? (
        <Button asChild>
          {/* source.route は応答の文字列なので、to と search に分けて渡す */}
          <Link {...{ to: source.route, search: { returnTo } }}>{source.label} を開く</Link>
        </Button>
      ) : (
        <p className="text-muted-foreground">元の記録はありません</p>
      )}
      <CurrentStock productCode={row.product_code} />
      {onShowOnlyProduct ? (
        <Button type="button" variant="outline" onClick={onShowOnlyProduct}>
          この商品だけを見る
        </Button>
      ) : null}
    </div>
  );
}

/** 今の在庫。読み直している間と、読み直しに失敗したときは、前に読んだ数を出さない（UI-06d-D4・D10） */
function CurrentStock({ productCode }: { productCode: string }) {
  const { data, isError, isFetching, refetch } = useCurrentStock(productCode);
  return (
    <section aria-label="今の在庫" className="space-y-2 border-t pt-4">
      <h3 className="text-muted-foreground">今の在庫</h3>
      {isError ? (
        <>
          <p role="alert" className="text-destructive">
            今の在庫を読めませんでした
          </p>
          <Button
            type="button"
            variant="outline"
            disabled={isFetching}
            onClick={() => void refetch()}
          >
            今の在庫をもう一度読む
          </Button>
        </>
      ) : isFetching || data === undefined ? (
        <Skeleton className="h-8 w-32" />
      ) : (
        <>
          <div className="text-xl font-semibold tabular-nums">
            <StockWithRecheck product={data.product} />
          </div>
          <StockRecheckNotice
            productCode={data.product.product_code}
            stockRecheck={data.product.stock_recheck}
          />
        </>
      )}
    </section>
  );
}

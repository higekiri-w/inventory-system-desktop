// src/features/daily-sales/components/ProductTable.tsx
//
// shadcn Table 6 列 (商品コード / 商品名 / 部門 / 数量 / 単価 / 金額)。
// 部門小計行 (grey 帯) + 手動バッジ + 単価列 null = 「—」placeholder + 列ソート (5 列対応)。
// 設計: docs/function-design/56-ui-daily-sales.md §56.7

import { EmptyState } from "@/components/patterns/EmptyState";
import { SortableHeader } from "@/components/sales/SortableHeader";
import { Badge } from "@/components/ui/badge";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import {
  formatQuantityTotal,
  formatStockDisplay,
  formatUnitPrice,
} from "@/features/stock-inquiry/lib/format-stock-display";
import type { DailySaleItem, GrandTotal } from "@/lib/bindings";
import { calculateEffectiveUnitPrice } from "../lib/calculate-unit-price";
import {
  DAILY_SORT_DESCRIPTORS,
  type GroupedSection,
  type SortColumn,
  type SortDirection,
} from "../types";

export interface ProductTableProps {
  grouped: GroupedSection[];
  sortBy: SortColumn | null;
  sortDir: SortDirection;
  onSortChange: (column: SortColumn) => void;
  /// 全 items の合計 (department_subtotals の総和)。空テーブル時は表示しない。
  grandTotal: GrandTotal | null;
  emptyTitle?: string;
  emptyDescription?: string;
}

export function ProductTable({
  grouped,
  sortBy,
  sortDir,
  onSortChange,
  grandTotal,
  emptyTitle = "該当する売上明細がありません",
  emptyDescription = "日付や部門を変更してお試しください",
}: ProductTableProps) {
  if (grouped.length === 0) {
    // 意図的差分③: bare div → EmptyState 標準 UI（catalog ⑥）
    return <EmptyState title={emptyTitle} description={emptyDescription} />;
  }

  return (
    <div className="rounded-md border">
      <Table>
        <TableHeader>
          <TableRow>
            {DAILY_SORT_DESCRIPTORS.slice(0, 2).map((descriptor) => (
              <SortableHeader
                key={descriptor.value}
                column={descriptor.value}
                label={descriptor.label}
                sortBy={sortBy}
                sortDir={sortDir}
                onClick={onSortChange}
                align={descriptor.align}
              />
            ))}
            <TableHead>部門</TableHead>
            {DAILY_SORT_DESCRIPTORS.slice(2).map((descriptor) => (
              <SortableHeader
                key={descriptor.value}
                column={descriptor.value}
                label={descriptor.label}
                sortBy={sortBy}
                sortDir={sortDir}
                onClick={onSortChange}
                align={descriptor.align}
              />
            ))}
          </TableRow>
        </TableHeader>
        <TableBody>
          {grouped.map((section) => (
            <SectionRows key={section.departmentId} section={section} />
          ))}
          {grandTotal !== null && (
            <TableRow className="bg-muted font-medium">
              <TableCell colSpan={3}>合計</TableCell>
              <TableCell className="text-right">
                {formatQuantityTotal(grandTotal.count_points, grandTotal.length_cm)}
              </TableCell>
              <TableCell />
              <TableCell className="text-right">
                ¥{grandTotal.amount.toLocaleString("ja-JP")}
              </TableCell>
            </TableRow>
          )}
        </TableBody>
      </Table>
    </div>
  );
}

function SectionRows({ section }: { section: GroupedSection }) {
  return (
    <>
      <TableRow className="bg-card font-medium">
        <TableCell colSpan={3}>{section.departmentName}</TableCell>
        <TableCell className="text-right">
          {formatQuantityTotal(section.subtotal.count_points, section.subtotal.length_cm)}
        </TableCell>
        <TableCell />
        <TableCell className="text-right">
          ¥{section.subtotal.amount.toLocaleString("ja-JP")}
        </TableCell>
      </TableRow>
      {section.items.map((item, idx) => (
        <ItemRow key={`${item.product_code}-${String(idx)}`} item={item} />
      ))}
    </>
  );
}

function ItemRow({ item }: { item: DailySaleItem }) {
  const unitPrice = calculateEffectiveUnitPrice(item);
  return (
    <TableRow>
      <TableCell className="font-mono text-sm font-medium">{item.product_code}</TableCell>
      <TableCell>
        <div className="flex items-center gap-2">
          <span>{item.name}</span>
          {item.source === "manual" && <Badge variant="secondary">手動</Badge>}
        </div>
      </TableCell>
      <TableCell className="text-xs text-muted-foreground">{item.department_name}</TableCell>
      <TableCell className="text-right">
        {formatStockDisplay(item.quantity, item.stock_unit)}
      </TableCell>
      <TableCell className="text-right">
        {unitPrice === null ? "—" : formatUnitPrice(unitPrice, item.stock_unit)}
      </TableCell>
      <TableCell className="text-right">¥{item.amount.toLocaleString("ja-JP")}</TableCell>
    </TableRow>
  );
}

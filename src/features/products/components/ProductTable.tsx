// src/features/products/components/ProductTable.tsx
//
// UI-01a-D6: 商品コードと商品名を併記し、在庫単位と廃番状態を明示する。
// UI-01a-D10: 「レジ」の列で plu_target を「載せる」「載せない」と文字で示す（在庫数と操作の間。D-138 の前の build）。
// 50 §50.6: 行を押して印刷する品を選ぶ（useRowSelection。選んだ行は aria-selected と色でない印）。

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Link } from "@tanstack/react-router";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { PRODUCT_CODE_CELL_WRAPPER_WIDTH_CLASS } from "@/components/patterns/ListShell";
import { SelectionMark, type RowSelection } from "@/features/products/paper/useRowSelection";
import { StockWithRecheck } from "@/features/stock-inquiry/components/StockRecheckBadge";
import { formatCostYen } from "@/features/stock-inquiry/lib/format-stock-display";
import type { ProductWithRelations } from "@/lib/bindings";
import { cn } from "@/lib/utils";

export interface ProductTableProps {
  items: ProductWithRelations[];
  returnTo?: string;
  selection?: RowSelection;
}

const yenFormatter = new Intl.NumberFormat("ja-JP", {
  style: "currency",
  currency: "JPY",
  maximumFractionDigits: 0,
});

export function ProductTable({ items, returnTo = "/products", selection }: ProductTableProps) {
  return (
    <Table
      role={selection ? "grid" : undefined}
      aria-multiselectable={selection ? true : undefined}
      aria-label={selection ? "商品の一覧" : undefined}
    >
      <TableHeader>
        <TableRow>
          <TableHead className="min-w-36">
            <div className={PRODUCT_CODE_CELL_WRAPPER_WIDTH_CLASS}>商品コード</div>
          </TableHead>
          <TableHead>商品名</TableHead>
          <TableHead>部門</TableHead>
          <TableHead className="text-right">売価</TableHead>
          <TableHead className="text-right">原価</TableHead>
          <TableHead className="text-right">在庫数</TableHead>
          <TableHead>レジ</TableHead>
          <TableHead className="text-right">操作</TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        {items.map((item) => {
          const rowSelection = selection?.rowProps(item.product_code);
          return (
            <TableRow
              key={item.product_code}
              {...rowSelection}
              className={cn(
                rowSelection?.className,
                item.is_discontinued ? "text-muted-foreground" : undefined,
              )}
            >
              <TableCell className="min-w-36 font-mono text-sm font-medium">
                <div
                  className={`${PRODUCT_CODE_CELL_WRAPPER_WIDTH_CLASS} break-all whitespace-normal`}
                >
                  {selection ? (
                    <SelectionMark selected={selection.isSelected(item.product_code)}>
                      <span>{item.product_code}</span>
                    </SelectionMark>
                  ) : (
                    item.product_code
                  )}
                </div>
              </TableCell>
              <TableCell className="min-w-[14rem] whitespace-normal">
                <div className="flex flex-wrap items-center gap-2">
                  <span className="font-medium">{item.name}</span>
                  {item.is_discontinued && <Badge variant="secondary">廃番</Badge>}
                </div>
                {/* 50 §50.6: 販売番号（店内コードがあればそれ、無ければ元JAN）で同じ元JAN の品を見分ける */}
                {item.instore_code !== null && (
                  <div className="text-xs text-muted-foreground">
                    店内コード {item.instore_code}
                  </div>
                )}
                {item.jan_code !== null && (
                  <div className="text-xs text-muted-foreground">元JAN {item.jan_code}</div>
                )}
              </TableCell>
              <TableCell>{item.department_name}</TableCell>
              <TableCell className="text-right tabular-nums">
                {yenFormatter.format(item.selling_price)}
              </TableCell>
              <TableCell className="text-right tabular-nums">
                {formatCostYen(item.cost_price_centi)}
              </TableCell>
              <TableCell className="text-right tabular-nums">
                <StockWithRecheck product={item} />
              </TableCell>
              <TableCell>{item.plu_target ? "載せる" : "載せない"}</TableCell>
              <TableCell className="text-right">
                <Button type="button" variant="outline" size="sm" asChild>
                  <Link
                    to="/products/$code/edit"
                    params={{ code: item.product_code }}
                    search={{ returnTo }}
                  >
                    修正
                  </Link>
                </Button>
              </TableCell>
            </TableRow>
          );
        })}
      </TableBody>
    </Table>
  );
}

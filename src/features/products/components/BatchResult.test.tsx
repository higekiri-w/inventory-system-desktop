import { render, screen } from "@testing-library/react";
import { expect, it } from "vitest";
import { AssignmentResult } from "./BatchEntry";

it("REQ-101 / UI-01b-D30: 商品キーで販売番号を補わず、品ごとに値札とレジ作業を示す", () => {
  render(
    <AssignmentResult
      result={{
        rows: [
          {
            row_id: "A",
            product_name: "見本",
            product_code: "00000000",
            instore_code: null,
            sales_number: null,
            plu_target: false,
          },
          {
            row_id: "B",
            product_name: "白",
            product_code: "別キー",
            instore_code: null,
            sales_number: "01234565",
            plu_target: true,
          },
          { row_id: "C", product_name: "旧記録", product_code: "12345678", instore_code: null },
        ],
        reassigned: [
          {
            row_id: "D",
            product_name: "赤",
            product_code: "P-1",
            instore_code: "2401000010019",
            sales_number: "2401000010019",
            plu_target: false,
          },
        ],
        warnings: [],
      }}
    />,
  );
  expect(screen.queryByText(/販売番号 (00000000|12345678)/)).toBeNull();
  expect(screen.getByText(/見本.*販売番号なし.*レジ登録対象外/)).toBeVisible();
  expect(screen.getByText(/白.*販売番号 01234565.*レジに反映/)).toBeVisible();
  expect(screen.getByText(/赤.*2401000010019.*値札.*レジ登録対象外/)).toBeVisible();
  expect(screen.getByText(/旧記録.*登録時の販売番号は記録なし/)).toBeVisible();
});

import fs from "node:fs";
import path from "node:path";
import { expect, it } from "vitest";

// REQ-102 / PRODUCT-PATCH-D1（40 §5.4）: 商品の変更は、送らなかった項目を今のまま保つ。
// 生成元と生成物が一緒に変わると、作り直しの差の検査では気づけないので、生成物の形をここで固定する
const bindings = fs.readFileSync(path.join(import.meta.dirname, "../../lib/bindings.ts"), "utf8");
const FIELDS = [
  "name",
  "department_id",
  "selling_price",
  "cost_price_centi",
  "tax_rate",
  "stock_unit",
  "supplier_id",
  "maker_code",
  "jan_code",
  "confirmed_candidate_keys",
];
const fields = (type: string) => {
  const body = new RegExp(`export type ${type} = \\{([\\s\\S]*?)\\n\\};`).exec(bindings)?.[1] ?? "";
  return [...body.matchAll(/\n\t(\w+\??):/g)].map((m) => m[1]).sort();
};

it("REQ-102: 商品の変更で送る 10 項目は、どれも省ける", () => {
  expect(fields("ProductUpdateRequest_Deserialize")).toEqual(FIELDS.map((f) => `${f}?`).sort());
});
it("REQ-102: 商品の変更を Rust から返す形では、10 項目とも省けない", () => {
  expect(fields("ProductUpdateRequest_Serialize")).toEqual([...FIELDS].sort());
});
it.each(["createProduct", "updateProduct", "toggleDiscontinue", "listSuppliers"])(
  "REQ-101 / REQ-102: 商品の command %s が生成物にある",
  (command) => {
    expect(bindings).toMatch(new RegExp(`\\n\\t${command}:`));
  },
);

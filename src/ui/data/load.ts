// 商品と取引先を、店のデータから読む。command を呼ぶのは、この folder だけ
import {
  commands,
  type CmdError,
  type ProductStockUnit,
  type ProductWithRelations,
} from "../../lib/bindings";
import { byText } from "../shared";
import { items } from "./goods";
import { brands, houses } from "./regist";
import type { Item } from "./types";

const UNIT: Record<ProductStockUnit, string> = {
  pcs: "個",
  sheet: "枚",
  hon: "本",
  bag: "袋",
  box: "箱",
  kumi: "組",
  set: "セット",
  ball: "玉",
  cho: "丁",
  m: "m",
};
/** 断られたら、裏側の文のまま投げる。番号があれば、診断ログと突き合わせるために添える */
async function read<T>(
  r: Promise<{ status: "ok"; data: T } | { status: "error"; error: CmdError | string }>,
) {
  const v = await r;
  if (v.status === "ok") return v.data;
  const e = v.error; // 型に無い断り方（引数の誤りなど）は、文字で来る
  if (typeof e === "string") throw new Error(e);
  throw new Error(`${e.message}${e.error_id ? `（${e.error_id}）` : ""}`);
}
function toItem(p: ProductWithRelations): Item {
  // m の商品は、裏側が cm の整数で持つ
  const n = (v: number) => (p.stock_unit === "m" ? v / 100 : v);
  const { stock_range_low: low, stock_range_high: high } = p;
  return {
    // 大きさと色に分けるのは、商品の一覧の計画。それまでは、品名の全部を name に出す
    name: p.name,
    group: p.name,
    kind: "",
    size: "",
    color: "",
    unit: UNIT[p.stock_unit],
    no: p.jan_code ?? p.instore_code ?? "",
    inst: p.jan_code ? (p.instore_code ?? undefined) : undefined,
    code: p.maker_code ?? "",
    supplier: p.supplier_name ?? "",
    dept: p.department_name,
    base: n(p.stock_quantity),
    range: low === null || high === null ? undefined : [n(low), n(high)],
    price: p.selling_price,
    reg: p.selling_price, // レジとつなぐまで、違いは無いものとする
    cost: p.cost_price_centi / 100,
    gone: p.is_discontinued,
    moves: [],
    prev: null,
    count: null,
    app: null,
    day: "",
    again: "",
  };
}
/** 年内の境を、締め日の言葉にする（D-209） */
const closeOf = (cut: string | null) =>
  ({ "": "締め日なし", "12-20": "20日", "12-31": "月末", "11-30": "12月分は翌年" })[cut ?? ""] ??
  String(cut).replace(/^0?(\d+)-0?(\d+)$/, "$1月$2日");

/** 全部読めてから入れる。途中で失敗したら、何も入れずに投げる */
export async function load() {
  const found: Item[] = [];
  for (let page = 1, more = true; more; page++) {
    const r = await read(
      commands.searchProducts({
        keyword: null,
        department_id: null,
        is_discontinued: null,
        sort_key: "Name",
        sort_order: "Asc",
        page,
        per_page: 200, // 裏側の上限
      }),
    );
    found.push(...r.items.map(toItem));
    more = page * r.per_page < r.total_count;
  }
  const makers = await read(commands.listSuppliers());
  const wholesalers = await read(commands.listWholesalers());
  items.push(...found.sort((a, b) => byText(a.name, b.name))); // 画面と同じ順。開いた直後に、一覧の初めの商品を選ぶ
  brands.push(...makers.map(({ name }) => ({ name, house: "" })));
  houses.push(...wholesalers.map((w) => ({ name: w.name, close: closeOf(w.year_end_cutoff) })));
}

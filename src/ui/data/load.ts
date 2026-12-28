// 商品と取引先を、店のデータから読む。command を呼ぶのは、この folder だけ
import { commands, type CmdError } from "../../lib/bindings";
import { byText } from "../shared";
import { items, toItem } from "./goods";
import { brands, houses } from "./regist";
import type { Item } from "./types";

/** 裏側の文。番号があれば、診断ログと突き合わせるために添える */
export const whyOf = (e: CmdError | string) =>
  typeof e === "string" ? e : `${e.message}${e.error_id ? `（${e.error_id}）` : ""}`; // 型に無い断り方（引数の誤りなど）は、文字で来る
/** 断られたら、裏側の文のまま投げる */
export async function read<T>(
  r: Promise<{ status: "ok"; data: T } | { status: "error"; error: CmdError | string }>,
) {
  const v = await r;
  if (v.status === "ok") return v.data;
  throw new Error(whyOf(v.error));
}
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
  const makers = await read(commands.listSuppliersWithUsage());
  const wholesalers = await read(commands.listWholesalers());
  items.push(...found.sort((a, b) => byText(a.name, b.name))); // 画面と同じ順。開いた直後に、一覧の初めの商品を選ぶ
  houses.push(...wholesalers.map((w) => ({ id: w.id, name: w.name, cut: w.year_end_cutoff })));
  brands.push(
    ...makers.map((b) => ({
      id: b.id,
      name: b.name,
      house: houses.find((h) => h.id === b.default_wholesaler_id)?.name ?? "",
      got: b.receiving_record_count,
    })),
  );
}

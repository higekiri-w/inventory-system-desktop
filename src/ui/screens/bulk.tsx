// まとめて登録（#bulk）。そろった行だけ登録し、足りない行は表に残す
import { Fragment, type ClipboardEvent, type KeyboardEvent, type ReactNode } from "react";
import { openBox, select } from "../box";
import { kept, type Kept, type Win } from "../confirm";
import { addLine, deliveries, ln } from "../data/box";
import { DEPTS } from "../data/config";
import { addItem, all, depts, newItem, saveDept, topDept } from "../data/goods";
import { priceStop } from "../data/price";
import { addBrand, brands, houses, newNo } from "../data/regist";
import type { Change, Delivery, Item } from "../data/types";
import { Btn, Field, H2, List, Opt, Pane, Table, dataOf, useMark, view } from "../parts";
import { $, NAV, UNITS, both, digits, focusIn, yen } from "../shared";
import { S } from "../state";
import { narrow } from "./goods";
import { summary } from "./home";
import { enter } from "./shell";

const NAME = {
  jan: "JAN",
  maker: "メーカー",
  name: "商品名",
  size: "大きさ",
  color: "色・柄",
  price: "売価",
  cost: "原価",
  unit: "数え方",
  dept: "部門",
  qty: "数",
  note: "備考",
};
type Col = keyof typeof NAME;
type Row = Record<Col, string>;
/** 表に並ぶ順 */
const COLS = Object.keys(NAME) as Col[];
/** Enter で移る順 */
const STEPS: Col[] = ["jan", "name", "size", "color", "price", "cost", "qty"];
const LISTS = { unit: UNITS, dept: DEPTS };

const blank = (): Row => ({
  jan: "",
  maker: "",
  name: "",
  size: "",
  color: "",
  price: "",
  cost: "",
  unit: "",
  dept: "",
  qty: "",
  note: "",
});
let rows = [blank(), blank(), blank()];
let said = "";
/** 登録した直後だけ、表の代わりに出す結果。first は「登録した商品を見る」で開く商品 */
let done: { res: Kept; first: Item } | null = null;
/** 行に入れていないときに使う、上の欄の値 */
let common = { maker: "", dept: "", unit: "" };
S.kfrom = null;

const headView = view(); // 上の欄の選択肢と、数の見出し
const rowsView = view(); // redraw は行を作り直し、patch は行の状態と下の帯だけを描く

const text = (v: string) => v.normalize("NFKC").trim();
const num = (v: string) => +text(v).replace(/[,円¥\s]/g, "") || 0;
const isBlank = (x: Row) =>
  COLS.every((c) => c === "maker" || c === "unit" || c === "dept" || !text(x[c]));
const last = () => rows.map(isBlank).lastIndexOf(false);
const title = (x: Row) => [x.name, x.size, x.color].map(text).filter(Boolean).join(" ");
/** 行、上の欄の順に使う。部門がどちらにも無ければ、メーカーで多い部門 */
const val = (x: Row, c: keyof typeof common): string =>
  text(x[c]) || common[c] || (c === "dept" ? topDept(val(x, "maker")) : "");
/** 直すことと、直す欄。無ければ登録できる */
function wrong(x: Row, k: number): { word: string; at: Col } | undefined {
  if (isBlank(x)) return undefined;
  const jan = digits(x.jan);
  if (text(x.jan) && jan.length !== 8 && jan.length !== 13)
    return { word: "8桁か13桁です", at: "jan" };
  const same =
    (jan ? all().find((i) => i.no === jan) : undefined) ??
    (text(x.name) ? all().find((i) => i.name === title(x)) : undefined);
  if (same)
    return {
      word: `もう店にある（${same.name}${same.gone ? "、廃番" : ""}）`,
      at: jan && same.no === jan ? "jan" : "name",
    };
  const up = rows
    .slice(0, k)
    .findIndex((y) => !isBlank(y) && (jan ? digits(y.jan) === jan : title(y) === title(x)));
  if (up >= 0) return { word: `${up + 1}行目と同じ`, at: jan ? "jan" : "name" };
  if (!text(x.name)) return { word: "まだ", at: "name" };
  for (const at of ["price", "cost"] as const) if (!(num(x[at]) > 0)) return { word: "まだ", at };
  for (const at of ["price", "cost", "qty"] as const)
    if (num(x[at]) >= (at === "qty" ? 1e4 : 1e6)) return { word: "大きすぎる", at };
  if (num(x.qty) < 0) return { word: "小さすぎる", at: "qty" };
  for (const at of ["unit", "dept"] as const)
    if (!LISTS[at].includes(val(x, at))) return { word: "選ぶ", at };
  return undefined;
}
const ready = () => rows.filter((x, k) => !isBlank(x) && !wrong(x, k));
export const kfull = (): unknown[] => rows.filter((x) => !isBlank(x));

// ---- 描く
const readCommon = () => {
  common = {
    maker: text($("kmaker").value),
    dept: text($("kdept").value),
    unit: text($("kunit").value),
  };
};
/** 打つたび。欄は作り直さない */
function foot() {
  readCommon();
  rowsView.patch();
  summary();
}
export function kdraw(): void {
  const now = $("kdept").value;
  headView.redraw();
  $("kdept").value = DEPTS.includes(now) ? now : "";
  readCommon();
  rowsView.redraw();
  summary();
}
const focusCell = (k: number, c: Col) => {
  $("klist").children[k].querySelector<HTMLElement>(`[data-c=${c}]`)?.focus();
};
/** 中身のある行のすぐ下に入れる */
function push(x: Row) {
  const at = last() + 1;
  rows.splice(at, at < rows.length ? 1 : 0, x);
  kdraw();
  focusCell(at, "jan");
}
export const kadd = (d: Delivery, jan = "", name = ""): void => {
  S.kfrom = d;
  done = S.result = null;
  $("kmaker").value = houses.some((h) => h.name === d.house) ? "" : d.house;
  narrow();
  enter({ go: "bulk" }, "in", NAV("boxes"));
  if (jan || name) push({ ...blank(), jan, name });
  else kdraw();
  focusCell(jan || name ? last() : 0, jan ? "name" : "jan");
};
/** バックアップから戻した後。元の仕入れがもう無ければ、仕入れへは足さない */
export const forget = (): void => {
  if (S.kfrom && !deliveries.includes(S.kfrom)) S.kfrom = null;
};
/** この画面へ移ってきたとき */
export const arrive: (t: HTMLElement) => void = () => {
  done = null;
  narrow();
  kdraw();
  if (last() < 0) $("kmaker").focus();
  else focusCell(0, "jan");
};

// ---- 表
function Cell({ x, c, bad, label }: { x: Row; c: Col; bad: boolean; label: string }) {
  const cls = c === "jan" ? "jan" : c === "price" || c === "cost" || c === "qty" ? "n" : "";
  return (
    <Field
      data-c={c}
      cls={bad ? `${cls} bad` : cls}
      list={c === "maker" ? "nmakers" : undefined}
      placeholder={c === "maker" ? (isBlank(x) ? "" : common.maker) : undefined}
      inputMode={
        c === "jan" || c === "qty"
          ? "numeric"
          : c === "price" || c === "cost"
            ? "decimal"
            : undefined
      }
      autoComplete="off"
      first={x[c]}
      aria-label={label}
    />
  );
}
/** 選択肢に無い値は、空の選択肢の言葉に出す */
function Choice({
  x,
  c,
  bad,
  label,
}: {
  x: Row;
  c: keyof typeof LISTS;
  bad: boolean;
  label: string;
}) {
  const v = isBlank(x) ? text(x[c]) : val(x, c);
  const known = LISTS[c].includes(v);
  return (
    <select
      data-c={c}
      className={useMark(bad, "bad")}
      aria-label={label}
      ref={(e) => {
        if (e) e.value = known ? v : ""; // 選び直した後は、selected の属性だけでは値が変わらない
      }}
    >
      <option value="">{isBlank(x) || known ? "" : v}</option>
      {LISTS[c].map((o) => (
        <Opt on={o === v} key={o}>
          {o}
        </Opt>
      ))}
    </select>
  );
}
function Line({ x, k }: { x: Row; k: number }) {
  const ng = wrong(x, k);
  const ok = !isBlank(x) && !ng;
  return (
    <tr data-k={k}>
      {COLS.map((c) => {
        const cell = { x, bad: ng?.at === c, label: `${k + 1}行目の${NAME[c]}` };
        return (
          <td key={c}>
            {c === "unit" || c === "dept" ? <Choice c={c} {...cell} /> : <Cell c={c} {...cell} />}
            <span className="ng">{cell.bad && ng?.word}</span>
          </td>
        );
      })}
      <td className="kx">
        <i aria-label={ok ? "そろった" : ""}>{ok && "✓"}</i>
        <button type="button" data-del={k} aria-label={`${k + 1}行目を消す`}>
          ×
        </button>
      </td>
    </tr>
  );
}
const isA = (e: { target: EventTarget }, tag: "INPUT" | "SELECT") =>
  (e.target as HTMLElement).tagName === tag;
const rowOf = (e: { target: EventTarget }) => Number(dataOf(e, "tr")?.k);
function typed(e: { target: EventTarget }) {
  rows[rowOf(e)][dataOf(e)?.c as Col] = (e.target as HTMLInputElement).value;
  said = "";
  foot();
}
/** Enter で次の欄へ、行の終わりなら次の行へ */
function listKey(e: KeyboardEvent) {
  if (e.key !== "Enter" || e.nativeEvent.isComposing || !isA(e, "INPUT")) return;
  e.preventDefault();
  const k = rowOf(e);
  const c = dataOf(e)?.c as Col;
  const n = STEPS.indexOf(c === "maker" ? "jan" : c) + 1;
  if (n && n < STEPS.length) {
    focusCell(k, STEPS[n]);
    return;
  }
  if (k + 1 === rows.length) {
    rows.push(blank());
    kdraw();
  }
  focusCell(k + 1, "jan");
}
function remove(k: number) {
  rows.splice(k, 1);
  if (!rows.length) rows.push(blank());
  kdraw();
  focusCell(Math.min(k, rows.length - 1), "jan");
}

// 貼り付け: 何行でも一度に入る。見出しがあれば見出しで、店のシートの行（メーカー、商品コード、品名…）ならその順で、どちらでもなければ押した欄から右へ入れる
const HEADS = new Map<string, Col>([
  ["メーカー", "maker"],
  ["商品コード", "jan"],
  ["JAN", "jan"],
  ["JANコード", "jan"],
  ["品名", "name"],
  ["商品名", "name"],
  ["大きさ", "size"],
  ["色", "color"],
  ["売価", "price"],
  ["原価", "cost"],
  ["単位", "unit"],
  ["数え方", "unit"],
  ["部門", "dept"],
  ["数量", "qty"],
  ["備考", "note"],
]);
const SHEET = "maker,jan,name,price,cost,unit,qty,,,,,note".split(",") as (Col | "")[];
function paste(e: ClipboardEvent) {
  const t = e.clipboardData.getData("text/plain");
  if (!/[\t\n]/.test(t.trim())) return;
  e.preventDefault();
  let lines = t
    .replace(/\r/g, "")
    .replace(/\n+$/, "")
    .split("\n")
    .map((l) => l.split("\t").map((v) => v.trim()));
  const at = rowOf(e);
  const [head] = lines;
  let cols: (Col | "" | undefined)[] = COLS.slice(COLS.indexOf(dataOf(e)?.c as Col));
  if (head.filter((h) => HEADS.has(h)).length >= 2) {
    cols = head.map((h) => HEADS.get(h));
    lines = lines.slice(1);
  } else if (head.length >= 5 && lines.some((l) => /^(\d{8}|\d{13})$/.test(text(l.at(1) ?? ""))))
    cols = SHEET;
  lines = lines.filter((l) => l.some(Boolean));
  lines.forEach((l, n) => {
    if (at + n === rows.length) rows.push(blank());
    l.forEach((v, b) => {
      const c = cols[b];
      if (c) rows[at + n][c] = v;
    });
  });
  said = `${lines.length}行を貼り付けました。`;
  kdraw();
  focusCell(at, "jan");
}
function Rows() {
  const n = rowsView.useKey();
  return (
    <List
      id="klist"
      onInput={(e) => {
        if (isA(e, "INPUT")) typed(e);
      }}
      onChange={(e) => {
        if (isA(e, "SELECT")) typed(e);
      }}
      onKeyDown={listKey}
      onPaste={paste}
      onClick={(e) => {
        const del = dataOf(e)?.del;
        if (del !== undefined) remove(+del);
      }}
    >
      <Fragment key={n}>{n > 0 && rows.map((x, k) => <Line x={x} k={k} key={k} />)}</Fragment>
    </List>
  );
}
function More() {
  const on = rowsView.useKey() > 0;
  return (
    <p className="kadd">
      <button
        type="button"
        id="ksame"
        className="link"
        hidden={on && last() < 0}
        onClick={() => {
          push({ ...rows[last()], jan: "", color: "", qty: "", note: "" });
        }}
      >
        ＋ 色違いの行
      </button>
      <button
        type="button"
        id="kmore"
        className="link"
        onClick={() => {
          rows.push(blank());
          kdraw();
          focusCell(rows.length - 1, "jan");
        }}
      >
        ＋ 空の行
      </button>
      <span className="quiet">店のシートの行をコピーして、表のどこかに貼れます</span>
    </p>
  );
}

// ---- 登録
/** 登録する商品 */
const made = () =>
  ready().map((x) => {
    const [size, color] = [text(x.size), text(x.color)];
    const item = {
      group: text(x.name),
      kind: [size, color].filter(Boolean).join(" "),
      size,
      color,
      name: title(x),
      unit: val(x, "unit"),
      price: num(x.price),
      cost: num(x.cost),
      supplier: val(x, "maker"),
      note: text(x.note),
    };
    const to = { item, qty: num(x.qty), dept: val(x, "dept") };
    return { who: x, no: digits(x.jan), was: {}, to };
  }) satisfies Change<Row>[];
const isNewMaker = (name: string) => !!name && !brands.some((b) => b.name === name);
/** 仕入れから開いたときは、仕入れを在庫に入れるまで下書きのまま持つ */
function register({ no, to: { item, qty, dept } }: ReturnType<typeof made>[0], d: Delivery | null) {
  const { group, supplier } = item;
  if (isNewMaker(supplier)) addBrand(supplier);
  const i = newItem({ ...item, base: d ? 0 : qty, draft: !!d, code: "", no: no || newNo() });
  if (depts[group.split(" ")[0]] === undefined) saveDept(group, dept);
  addItem(i);
  if (d) addLine(d, ln(i, qty || null));
  return i;
}
/** 仕入れに足すだけなら、在庫に入れるときに確かめる */
export function bulkWin(): Win | null {
  if (S.kfrom) return null;
  const list = made();
  const rest = kfull().length - list.length;
  return {
    list,
    title: "この内容で登録しますか",
    go: "これで登録する",
    note: rest ? `直す行が${rest}つ残ります。` : "",
    sums: [
      ["新しい商品", `${list.length}商品`],
      [
        "店の数",
        both(
          list.map(({ to }) => [to.qty, to.item.unit]),
          "点",
        ),
      ],
    ],
    heads: [
      ["商品"],
      ["メーカー", 120],
      ["売価", 122, "num"],
      ["原価", 122, "num"],
      ["店の数", 90, "num aft"],
    ],
    rows: list.map(({ who, no, to: { item, qty } }) => ({
      who,
      no,
      name: item.name,
      stop: priceStop(undefined, item.price, item.cost),
      why: isNewMaker(item.supplier) ? ["新しいメーカー"] : [],
      c: [item.supplier || "—", yen(item.price), yen(item.cost), [qty, item.unit]],
    })),
  };
}
function go() {
  const r = made();
  const d = S.kfrom;
  const w = bulkWin(); // 仕入れに足すだけなら null
  const res = w && kept(w, "売価", "店の数");
  const got = r.map((x) => register(x, d));
  rows = rows.filter((x) => !r.some((y) => y.who === x) && !isBlank(x));
  const rest = rows.length;
  while (rows.length < 3) rows.push(blank());
  if (d && !rest) {
    S.kfrom = null;
    said = "";
    openBox(d);
    select(d.lines.length - r.length);
    return;
  }
  if (res) {
    done = { res, first: got[0] };
    said = "";
    kdraw();
    focusIn("kdone", "h2");
    return;
  }
  said = `${r.length}商品を仕入れに足しました。`;
  kdraw();
  focusCell(0, "jan");
}
function Foot() {
  const on = rowsView.useKey() > 0;
  const n = ready().length;
  const rest = kfull().length - n;
  return (
    <footer>
      <p id="kwill">
        {!done && n > 0 && <b>{n}商品</b>}
        {!done && said}
        {!done && rest > 0 && (n ? `直す行が${rest}つ残ります` : `直す行が${rest}つあります。`)}
      </p>
      <button id="kgo" hidden={on && (!n || !!done)} onClick={go}>
        {on && (S.kfrom ? "仕入れに足す" : "そろった行を登録")}
      </button>
    </footer>
  );
}

// ---- 骨組み
function Common() {
  const on = headView.useKey() > 0;
  return (
    <div className="form" id="kcommon">
      <h2>行に入れていないとき、これを使います</h2>
      <div className="row">
        <label>
          メーカー
          <input id="kmaker" list="nmakers" autoComplete="off" onInput={foot} />
        </label>
        <label>
          部門
          <select id="kdept" onChange={foot}>
            {on && <option value="">メーカーで多い部門</option>}
            {on && DEPTS.map((d) => <option key={d}>{d}</option>)}
          </select>
        </label>
        <label>
          数え方
          <select id="kunit" onChange={foot}>
            {on && UNITS.map((u) => <option key={u}>{u}</option>)}
          </select>
        </label>
      </div>
    </div>
  );
}
function Count() {
  const on = headView.useKey() > 0;
  return (
    <th className="num" id="kqty">
      {on && (S.kfrom ? "届いた" : "店の数")}
    </th>
  );
}
function Done() {
  const n = rowsView.useKey();
  const rest = kfull().length;
  return (
    <Pane
      id="kdone"
      aria-label="登録した商品"
      hidden={!done}
      onClick={(e) => {
        if (dataOf(e)?.act !== "kagain") return;
        done = null;
        kdraw();
        focusCell(0, "jan");
      }}
    >
      {done && (
        <Fragment key={n}>
          <H2>{`${done.res.rows.length}商品を登録しました`}</H2>
          <div className="ask">
            <Btn act="kagain" cls="main">
              {rest ? `残りの${rest}行へ` : "続けて登録"}
            </Btn>
            <button type="button" className="sub2" data-go="goods" data-name={done.first.name}>
              登録した商品を見る
            </button>
          </div>
          <Table {...done.res} />
        </Fragment>
      )}
    </Pane>
  );
}
function Left({ children }: { children: ReactNode }) {
  rowsView.useKey();
  return (
    <div className="left" hidden={!!done}>
      {children}
    </div>
  );
}
export const Bulk = () => (
  <main id="bulk" className="split one" hidden>
    <Left>
      <Common />
      <div className="sheet">
        <table id="ktable">
          <colgroup>
            <col className="k1" />
            <col className="km" />
            <col />
            <col className="k3" />
            <col className="k4" />
            <col className="k5" />
            <col className="k5" />
            <col className="ku" />
            <col className="kd" />
            <col className="k6" />
            <col className="kn" />
            <col className="k7" />
          </colgroup>
          <thead>
            <tr>
              <th>JAN</th>
              <th>メーカー</th>
              <th>商品名</th>
              <th>大きさ</th>
              <th>色・柄</th>
              <th className="num">売価</th>
              <th className="num">原価</th>
              <th>数え方</th>
              <th>部門</th>
              <Count />
              <th>備考</th>
              <th />
            </tr>
          </thead>
          <Rows />
        </table>
        <More />
      </div>
    </Left>
    <Done />
    <Foot />
  </main>
);

// 棚卸し（#take）。1 品ごとに、Enter か別の商品へ移ったときに保存する
import {
  Fragment,
  type FocusEvent,
  type InputEvent as ReactInputEvent,
  type KeyboardEvent,
  type MouseEvent,
  type ReactNode,
} from "react";
import { paint } from "../box";
import { kept, type Kept, type Win } from "../confirm";
import { deliveries, saveLine } from "../data/box";
import { all, more } from "../data/goods";
import { lateCut } from "../data/regist";
import { days } from "../data/sales";
import { saveCount, zeroStop } from "../data/take";
import type { Item } from "../data/types";
import {
  Ask,
  Btn,
  Field,
  H2,
  List,
  Pair,
  Pane,
  SearchBox,
  Slim,
  Table,
  Told,
  Words,
  dataOf,
  mark,
  view,
} from "../parts";
import { $, R2, amount, both, digits, dkey, focusIn, have, plain, row, yen } from "../shared";
import { S, type State } from "../state";
import { prefill, rclear, rpaint } from "./regist";
import { openSheet } from "./sheet";
import { lostPaint } from "../data/send";
import { goTo } from "./shell";

/** 一覧の行に出している物。打っている間は、記録と違う。app は行を作ったときの数で、後は showApp が書く */
interface Cell {
  app: number;
  word: ReactNode;
  quiet: boolean;
  blank: boolean;
}
S.tpick = more[1];
S.draft = null;
S.scanned = false;
S.onlyLeft = true;
S.tsaid = "";
S.closing = false;
S.takeDone = false;
S.tzero = false;
S.tset = new Set();
S.tfix = null;
S.tprinted = false;
let rows: Item[] = []; // 一覧に出している商品
let cells: Cell[] = []; // rows と同じ並び。同じ名の商品も、行ごとに持つ
let asked = ""; // 一覧を描いたときの、探す言葉
let wasLeft = true;
/** まとめて在庫なしにした直後だけ、右に出す結果 */
let done: Kept | null = null;
const listView = view();
const paneView = view(); // 右の面と、上下の帯

/** 商品が 1 つも無ければ undefined */
const pick = () => S.tpick as Item | undefined;
const todo = () => all().filter((i) => i.count === null);
const redo = () => all().filter((i) => i.again);
/** 今日もう売れた商品には、それを先に見せる。打つのはいつも、今、棚にある数 */
const soldToday = (i: Item) =>
  days[0].bills.reduce(
    (n, b) => n + b.lines.reduce((a, l) => a + (l.name === i.name && !b.ask ? l.n : 0), 0),
    0,
  ) - i.moves.reduce((n, m) => n + (m.w === "今日 売れた" ? m.n : 0), 0);
/** 翌年に払う仕入れ: 問屋の締めの日より後に届き、もう在庫に入っている分。数えるのは全部で、原価の合計から引く */
const lates = () =>
  deliveries
    .filter((d) => dkey(d.day) > 1200 + lateCut(d.house))
    .flatMap((d) => d.lines.filter((l) => l.put > 0).map((l) => ({ d, l })));
/** 行の金額（1/100円）。小数の掛け算は端数を誤るので、数も原価も 100 倍の整数で掛ける（SPEC-UNIT-D6） */
const centi = (n: number, cost: number) =>
  Math.round((Math.round(n * 100) * Math.round(cost * 100)) / 100);
export const amt = (n: number, cost: number) => centi(n, cost) / 100;
/** 円の合計。1/100円の整数のまま足してから、1 回だけ丸める */
export const total = (v: { n: number; cost: number }[]) =>
  Math.round(v.reduce((n, x) => n + centi(x.n, x.cost), 0) / 100);
export function tdata(): NonNullable<State["tfix"]> {
  const off = new Map<Item, number>();
  const v = lates().filter((x) => !x.l.inYear);
  for (const { l } of v) off.set(l.i, R2((off.get(l.i) ?? 0) + l.put));
  const left = all().map((i) => ({
    name: i.name,
    no: i.no,
    maker: i.supplier,
    unit: i.unit,
    price: i.price,
    cost: i.cost,
    n: Math.max(0, R2(have(i) - (off.get(i) ?? 0))),
  }));
  return {
    rows: left.filter((x) => x.n > 0),
    sum: total(left),
    gross: total(all().map((i) => ({ n: have(i), cost: i.cost }))),
    late: v.map(({ d, l }) => ({
      house: d.house,
      day: d.day,
      name: l.i.name,
      n: l.put,
      unit: l.i.unit,
    })),
  };
}
export const takeNow = (): string => {
  if (!all().length) return "まだ商品がありません。";
  const a = todo().length;
  const b = redo().length;
  return a || b
    ? `${a ? `あと${a}品です。` : ""}${b ? `数え直す商品が${b}つあります。` : ""}`
    : "全部数えました。まだ終えていません。";
};
// 差は、この棚卸しで数える前のアプリの数と比べる。数え直しても比べる相手は変えず、間の出入りだけ足す
const seen = (i: Item) => (i.count === null ? have(i) : (i.app ?? 0));
const before = (i: Item) => (i.count === null ? have(i) : R2(seen(i) + have(i) - i.count));
const differ = (n: number | null, a: number, unit: string) =>
  n === null || n === a ? "" : `${R2(Math.abs(n - a))}${unit}${n > a ? "多かった" : "少なかった"}`;
const wordOf = (i: Item) => ({
  word: i.again ? mark("数え直す") : differ(i.count, seen(i), i.unit),
  quiet: !i.again,
});
const cellOf = (i: Item): Cell => ({
  app: seen(i),
  blank: i.count === null || !!i.again,
  ...wordOf(i),
});
const finder = (q: string) => {
  const words = plain(q).split(/\s+/).filter(Boolean);
  return (i: Item) => words.every((x) => plain(`${i.name} ${i.no}`).includes(x));
};

// ---- 描く
export function tfind(): void {
  const fits = finder($("tq").value);
  const maker = $("tmaker").value;
  rows = all()
    .filter(
      (i) =>
        fits(i) &&
        (!maker || i.supplier === maker) &&
        (!(S.onlyLeft || S.tzero) || i.count === null || i.again),
    )
    .sort(
      (a, b) =>
        a.supplier.localeCompare(b.supplier, "ja") ||
        a.group.localeCompare(b.group, "ja") ||
        a.size.localeCompare(b.size, "ja", { numeric: true }) ||
        a.color.localeCompare(b.color, "ja", { numeric: true }),
    );
}
/** 行を作り直す（欄の中身も入れ直す） */
function draw() {
  const now = $("tmaker").value;
  asked = $("tq").value.trim();
  cells = rows.map(cellOf);
  listView.redraw();
  $("tmaker").value = all().some((i) => i.supplier === now) ? now : "";
}
const find = () => {
  tfind();
  draw();
};
/** 探す・絞るを変えたとき。前の結果は外す */
const seek = () => {
  const had = done;
  done = null;
  find();
  if (had) paneView.redraw();
};
export const tpaint = (): void => {
  draw();
  paneView.redraw();
};
/** 行の「アプリ」の数を書き替える。下絵と同じく、数のまま入れる。
 *  検査の happy-dom だけは 0 を空にするので、JSX で描くと、browser では同じでも検査でずれる */
function showApp(i: Item, n: number) {
  const r = row(i);
  if (r) r.children[r.children.length - 3].textContent = n as unknown as string;
}
/** 商品の行に出している物。下絵と同じく、名の合う初めの行 */
const cellAt = (i: Item): Cell | undefined => cells[rows.findIndex((x) => x.name === i.name)];
const input = (i?: Item) => row(i)?.querySelector("input");
function select(i: Item) {
  S.tpick = i;
  S.draft = done = null;
  S.closing = false;
  listView.patch();
  paneView.redraw();
}
function save(v: number): boolean {
  if (S.failNext) {
    S.failNext = false;
    S.lostBy = () => {
      if (save(S.draft ?? v)) onward();
    };
    lostPaint();
    return false;
  }
  if (S.lostBy) {
    S.lostBy = S.leaving = null;
    lostPaint();
  }
  const i = S.tpick;
  saveCount(i, v, before(i));
  S.draft = null;
  S.back = null;
  S.tsaid = `${i.name}を${v}${i.unit}で保存しました。`;
  const c = cellAt(i);
  if (c) Object.assign(c, { blank: false, ...wordOf(i) });
  listView.patch();
  showApp(i, seen(i));
  const box = input(i);
  if (box) box.value = String(v);
  paneView.redraw();
  paint();
  return true;
}
/** 番号を読んで選んだときは検索欄へ戻り、一覧で打ったときは下の商品へ進む */
function onward() {
  if (S.scanned) {
    S.scanned = false;
    S.onlyLeft = wasLeft;
    $("tq").value = "";
    find();
    $("tq").focus();
    return;
  }
  const at = rows.indexOf(S.tpick);
  const later = [...rows.slice(at + 1), ...rows.slice(0, at)].find(
    (i) => i.count === null || i.again,
  );
  (input(later) ?? ($("tgo").hidden ? $("tq") : $("tgo"))).focus();
}

/** この画面へ移ってきたとき */
export const arrive: (t: HTMLElement) => void = () => {
  S.tpick = pick() ?? all()[0];
  S.tzero = false;
  S.tset = new Set();
  S.closing = false;
  S.draft = done = null;
  S.scanned = false;
  S.onlyLeft = !S.takeDone;
  $("tq").value = $("tmaker").value = "";
  tfind();
  tpaint();
  if (!S.takeDone) (input(S.tpick) ?? $("tq")).focus();
};

// ---- 一覧
function Row({ i, k }: { i: Item; k: number }) {
  const c = cells.at(k) ?? cellOf(i);
  const on = S.tset.has(i);
  const zero = on && have(i) > 0 ? `アプリでは${have(i)}${i.unit}` : "";
  return (
    <tr
      data-name={i.name}
      className={!done && !S.closing && i.name === pick()?.name ? "end cur" : "end"}
    >
      <td>{i.group}</td>
      <td>
        <Words t={i.size} />
      </td>
      <td>
        {i.color}
        {i.gone && <span className="gone">廃番</span>}
      </td>
      <td className="num ordered opt">{i.prev ?? "—"}</td>
      <td className="num ordered">{c.app}</td>
      <td className="num arrived">
        {S.tzero ? (
          <button
            type="button"
            className="chk"
            aria-pressed={on}
            aria-label={`${i.name}は在庫なし`}
          >
            {on ? "✓" : ""}
          </button>
        ) : (
          <Field
            inputMode="numeric"
            autoComplete="off"
            readOnly={S.takeDone}
            first={i.count ?? ""}
            cls={c.blank ? "blank" : ""}
            aria-label={`${i.name}を数えた数`}
          />
        )}
      </td>
      <td className={S.tzero || c.quiet ? "word quiet" : "word"}>{S.tzero ? zero : c.word}</td>
    </tr>
  );
}
function None() {
  if (!all().length) return "まだ商品がありません。";
  if (!asked) return "ここは全部数えました。";
  if (all().some(finder(asked))) return "もう数えた商品です。「全部」で出ます。";
  return (
    <>
      見つかりません。
      <button type="button" className="go" data-treg="1" style={{ marginLeft: 14 }}>
        ＋ 新しい商品
      </button>
    </>
  );
}
const trOf = (e: { target: EventTarget }) => (e.target as HTMLElement).closest("tr");
const itemAt = (e: { target: EventTarget }) => {
  const name = dataOf(e, "tr")?.name;
  return rows.find((i) => i.name === name);
};
function entered(e: FocusEvent) {
  const i = itemAt(e);
  if (!i || (i === S.tpick && !S.closing)) return;
  if (S.lostBy && S.draft !== null) input(S.tpick)?.focus();
  else select(i);
}
function typed(e: ReactInputEvent) {
  const i = S.tpick;
  const { n: v } = amount((e.target as HTMLInputElement).value, i.unit);
  const big = v !== null && v >= 1e4;
  S.draft = big ? null : v;
  const c = cellAt(i);
  if (c) Object.assign(c, wordOf(i));
  if (c && S.draft !== null)
    Object.assign(c, { word: differ(S.draft, before(i), i.unit), quiet: true });
  if (c && big)
    Object.assign(c, {
      word: (
        <span className="ng" role="alert">
          数が大きすぎる
        </span>
      ),
      quiet: false,
    });
  listView.patch();
  showApp(i, S.draft === null ? seen(i) : before(i));
  paneView.redraw();
}
function left(e: FocusEvent) {
  const box = e.target as HTMLInputElement;
  if (box.tagName !== "INPUT" || S.takeDone) return;
  if (S.draft !== null) {
    if (!S.lostBy) save(S.draft);
    return;
  }
  const i = itemAt(e);
  const k = [...$("tlist").children].findIndex((r) => r === trOf(e));
  if (!i || k < 0) return;
  box.value = String(i.count ?? "");
  Object.assign(cells[k], wordOf(i));
  listView.patch();
}
function listKey(e: KeyboardEvent) {
  if (e.key !== "Enter" || e.nativeEvent.isComposing) return;
  e.preventDefault();
  if (S.draft !== null && save(S.draft)) onward();
}
/** 棚にあるのに登録がない商品は、ここから登録して戻れる */
function register() {
  const v = $("tq").value.trim();
  const jan = digits(v);
  const b = document.createElement("button");
  b.dataset.go = "regist";
  rclear(false);
  goTo(b, "in");
  prefill(/^\d{8,13}$/.test(jan) ? { rjan: jan } : { rname: v });
  rpaint();
  $("tq").value = "";
}
function listClick(e: MouseEvent) {
  const i = itemAt(e);
  trOf(e)?.querySelector("input")?.focus();
  $("tpane").scrollTop = 0; // 押した行の名と前回は、いちばん上に出る
  if (S.tzero && i) {
    if (!S.tset.delete(i)) S.tset.add(i);
    tpaint();
    row(i)?.querySelector<HTMLElement>(".chk")?.focus();
  }
  if (dataOf(e)?.treg) register();
}
function Rows() {
  const n = listView.useKey();
  return (
    <List
      id="tlist"
      onFocus={entered}
      onBlur={left}
      onInput={typed}
      onKeyDown={listKey}
      onClick={listClick}
    >
      <Fragment key={n}>
        {rows.map((i, k) => (
          <Row i={i} k={k} key={k} />
        ))}
        {n > 0 && !rows.length && (
          <tr className={pick() ? undefined : "cur"}>
            <td colSpan={7} style={{ fontWeight: 400 }}>
              <None />
            </td>
          </tr>
        )}
      </Fragment>
    </List>
  );
}

// ---- 上の帯と、探す欄
function flipZero() {
  S.tzero = !S.tzero;
  S.tset = new Set();
  if (S.tzero) {
    S.draft = done = null;
    S.closing = false;
    S.onlyLeft = true;
  }
  tfind();
  tpaint();
  if (S.tzero) focusIn("tpane", "h2");
}
function Head() {
  const on = paneView.useKey() > 0;
  const [, a, n, b] = /^(\D*)(\d*)(.*)$/.exec(S.takeDone ? "終わりました。" : takeNow()) ?? [];
  return (
    <header className="hrow">
      <p className="now" id="tnow" role="status">
        {on && (
          <>
            {a}
            {n && <em>{n}</em>}
            {b}
          </>
        )}
      </p>
      <button
        type="button"
        id="tzerob"
        className={S.tzero ? "tlink2 drop" : "tlink2"}
        hidden={on && (S.takeDone || (!todo().length && !redo().length && !S.tzero))}
        onClick={flipZero}
      >
        {S.tzero ? "やめる" : "在庫なしをまとめて選ぶ"}
      </button>
    </header>
  );
}
function findKey(e: KeyboardEvent) {
  if (e.key !== "Enter" || e.nativeEvent.isComposing) return;
  e.preventDefault();
  if (S.tzero) return;
  const no = digits($("tq").value);
  if (/^\d{8,13}$/.test(no)) {
    wasLeft = S.onlyLeft;
    S.onlyLeft = false;
    $("tmaker").value = "";
  }
  seek();
  const hit = rows.find((i) => i.no === no) ?? (rows.length === 1 ? rows[0] : undefined);
  if (hit) {
    select(hit);
    input(hit)?.focus();
    input(hit)?.select();
    S.scanned = true;
  }
}
/** メーカーの欄に、あといくつ残っているかを出す。3,000 商品でも、1 つずつ片づけられる */
function Makers() {
  const on = listView.useKey() > 0;
  const m = new Map<string, number>();
  for (const i of all())
    m.set(i.supplier, (m.get(i.supplier) ?? 0) + (i.count === null || i.again ? 1 : 0));
  return (
    <select
      id="tmaker"
      aria-label="メーカーで絞る"
      onChange={() => {
        seek();
        focusIn("tlist", "input");
      }}
    >
      {on && (
        <>
          <option value="">すべてのメーカー</option>
          {[...m].map(([name, n]) => (
            <option value={name} key={name}>
              {`${name || "メーカーなし"}　${n ? `あと${n}` : "済み"}`}
            </option>
          ))}
        </>
      )}
    </select>
  );
}
function Left({ id, left, children }: { id: string; left: boolean; children: ReactNode }) {
  listView.useKey();
  return (
    <button
      id={id}
      aria-pressed={S.onlyLeft === left}
      onClick={() => {
        S.onlyLeft = left;
        seek();
      }}
    >
      {children}
    </button>
  );
}

// ---- 右の面
const prevRow = (i: Item): [string, string] => [
  "前回",
  i.prev === null ? "なし" : `${i.prev}${i.unit}`,
];
/** 1 商品の面が出ない間も、押した行の前回を読めるようにする。狭い窓では、一覧の前回の列を隠すため */
const Prev = ({ i }: { i: Item }) => (
  <div style={{ marginBottom: 22 }}>
    <h3 style={{ marginTop: 0 }}>{i.name}</h3>
    <Slim rows={[prevRow(i)]} />
  </div>
);
/** アプリに数が残っている商品を先に見せる */
function Zero() {
  const v = [...S.tset].sort((a, b) => have(b) - have(a));
  return (
    <>
      <H2>在庫なしを選ぶ</H2>
      <p style={{ marginTop: 8 }}>
        棚にない商品に、チェックを入れます。入れなかった商品は、まだのまま残ります。
      </p>
      {v.length > 0 && (
        <>
          <h3>{`チェックした${v.length}商品`}</h3>
          <Slim
            rows={v
              .slice(0, 12)
              .map((i) => [i.name, have(i) > 0 ? `アプリでは${have(i)}${i.unit}` : "—"])}
          />
        </>
      )}
      {v.length > 12 && <p className="quiet">{`ほか${v.length - 12}商品`}</p>}
    </>
  );
}
const PAY = [
  ["late", "翌年"],
  ["inyear", "年内"],
];
function Lates({ v }: { v: ReturnType<typeof lates> }) {
  return (
    <>
      <h3>締め日の後に届いた仕入れ</h3>
      {v.map(({ d, l }, k) => (
        <div className="ny" key={k}>
          <span>
            {l.i.name}
            <small>{`${l.put}${l.i.unit}　${d.house} ${d.day}`}</small>
          </span>
          <span className="seg">
            {PAY.map(([act, t]) => (
              <button
                type="button"
                data-act={act}
                data-k={k}
                aria-pressed={!!l.inYear === (act === "inyear")}
                aria-label={`${l.i.name}は${t}に払う`}
                key={act}
              >
                {t}
              </button>
            ))}
          </span>
        </div>
      ))}
    </>
  );
}
function Sum() {
  const prev = total(all().map((x) => ({ n: x.prev ?? 0, cost: x.cost })));
  const t = S.tfix ?? tdata();
  const v = S.takeDone ? [] : lates();
  return (
    <>
      <H2>原価の合計</H2>
      <p className="big" style={{ fontSize: "calc(52px * var(--k))" }}>
        {yen(t.sum)}
      </p>
      <p className="quiet">{`前回は${yen(prev)}でした。`}</p>
      {(t.late.length > 0 || v.length > 0) && (
        <Slim
          rows={[
            ["数えた分", yen(t.gross)],
            ["翌年に払う分", t.gross > t.sum ? `−${yen(t.gross - t.sum)}` : "0円"],
          ]}
        />
      )}
      {v.length > 0 && <Lates v={v} />}
      {S.takeDone ? (
        <>
          <Told text="この額で終えました。" />
          <div className="ask">
            <Btn act="tpaper" cls="main">
              {S.tprinted ? "一覧の紙をもう一度見る" : "一覧の紙を見る"}
            </Btn>
          </div>
        </>
      ) : (
        <Ask title="この額で終えますか">
          <p>終えると、数えた数は後から直せません。</p>
          <Btn act="stay">まだ終えない</Btn>
        </Ask>
      )}
    </>
  );
}
function One({ i }: { i: Item }) {
  const late = R2(lates().reduce((n, { l }) => n + (l.i === i && !l.inYear ? l.put : 0), 0));
  const sold = soldToday(i);
  return (
    <>
      <H2>{i.name}</H2>
      <p className="label">アプリの数</p>
      <p className="big">
        {S.draft === null || S.draft === have(i) ? (
          have(i)
        ) : (
          <Pair a={have(i)} b={S.draft} before="アプリの数" after="数えた数" />
        )}
        <small>{i.unit}</small>
      </p>
      <Slim
        rows={[
          [i.unit === "m" ? "1mの売価" : "売価", `${i.price}円`],
          ["原価", `${i.cost}円`],
          prevRow(i),
          ["メーカー", i.supplier || "なし"],
          ...(late ? [["翌年に払う分", `${late}${i.unit}`] as [string, string]] : []),
        ]}
      />
      {S.draft !== null ? (
        <Told text={`${S.draft}${i.unit}で保存します。`} />
      ) : i.again ? (
        <Ask title="もう一度数える">
          <p>{i.again}</p>
        </Ask>
      ) : i.count === null ? (
        <>
          <Told
            text={`${sold > 0 ? `今日、${sold}${i.unit}売れました。` : ""}${late ? "箱のままの分も合わせた数を打ってください。" : "今、棚にある数を打ってください。"}`}
          />
          <div className="ask">
            <Btn act="zero">在庫なし（0にする）</Btn>
          </div>
        </>
      ) : (
        <Told text={`${i.day}、${i.count}${i.unit}と数えました。`} />
      )}
    </>
  );
}
function press(e: MouseEvent) {
  const { act, k = "" } = dataOf(e) ?? {};
  if (act === "zero" && save(0)) onward();
  if (act === "tpaper") openSheet("take");
  if (act === "late" || act === "inyear") {
    saveLine(lates()[+k].l, { inYear: act === "inyear" });
    paneView.redraw();
    focusIn("tpane", `[data-act=${act}][data-k="${k}"]`);
  }
  if (act === "stay") {
    S.closing = false;
    tpaint();
    focusIn("tpane", "h2");
  }
}
function Shown() {
  const i = pick();
  if (S.tzero)
    return (
      <>
        {i && <Prev i={i} />}
        <Zero />
      </>
    );
  if (done)
    return (
      <>
        <H2>{`${done.rows.length}商品を在庫なしにしました`}</H2>
        <p className="label">「全部」から直せます。</p>
        <Table {...done} />
      </>
    );
  if (!i)
    return (
      <>
        <H2>まだ商品がありません</H2>
        <p style={{ marginTop: 8 }}>商品を登録すると、ここで数えられます。</p>
      </>
    );
  return S.closing || S.takeDone ? (
    <>
      {S.takeDone && <Prev i={i} />}
      <Sum />
    </>
  ) : (
    <One i={i} />
  );
}
function Detail() {
  const n = paneView.useKey();
  return (
    <Pane id="tpane" aria-label="選んでいる商品" onClick={press}>
      {n > 0 && <Shown key={n} />}
    </Pane>
  );
}

// ---- 下の帯
/** 「在庫なし」をまとめて 0 にするとき。1 商品ずつの保存と、棚卸しを終えるときは出さない */
export function zeroWin(): Win | null {
  if (!S.tzero) return null;
  const v = [...S.tset];
  const some = v.filter((i) => have(i) > 0);
  const lose = (i: Item) => total([{ n: have(i), cost: i.cost }]);
  return {
    list: v.map((i) => ({ who: i, no: i.no, was: { n: have(i) }, to: { n: 0 } })),
    title: "この商品を、在庫なしにしますか",
    from: "2026年の棚卸し",
    go: "在庫なしにする",
    sums: [
      ["商品", `${v.length}商品`],
      [
        "減る在庫",
        some.length
          ? both(
              some.map((i) => [have(i), i.unit]),
              "点",
            )
          : "なし",
      ],
      ["減る金額（原価）", yen(some.reduce((n, i) => n + lose(i), 0))],
    ],
    heads: [
      ["商品"],
      ["今の在庫", 100, "num was"],
      ["数えた後", 100, "num aft"],
      ["減る金額", 158, "num"],
    ],
    rows: v.map((i) => ({
      who: i,
      no: i.no,
      name: i.name,
      stop: zeroStop(i),
      c: [[have(i), i.unit], 0, have(i) > 0 ? yen(lose(i)) : "—"],
    })),
  };
}
function finish(e: MouseEvent) {
  if (e.detail > 1) return; // 続けて2回押しても、終える確認を飛ばさない
  if (S.tzero) {
    const v = [...S.tset];
    const w = zeroWin();
    S.tzero = false;
    S.tset = new Set();
    find();
    // ponytail: 1 商品ごとに一覧を描き直す。見本の数なら足りる。本物のデータにつなぐとき、まとめて保存して 1 回で描く
    for (const i of v) {
      S.tpick = i;
      save(0);
    }
    done = w && kept(w, "今の在庫", "数えた後");
    S.tsaid = "";
    tfind();
    tpaint();
    focusIn("tpane", "h2");
    return;
  }
  if (S.draft !== null) {
    if (save(S.draft)) onward();
    return;
  }
  done = null;
  if (!S.closing) S.closing = true;
  else {
    S.closing = false;
    S.tfix = tdata();
    S.takeDone = true;
    S.tsaid = "";
    S.onlyLeft = false;
    tfind();
  }
  tpaint();
  paint();
  focusIn("tpane", "h2");
}
function Will() {
  if (S.tzero) return S.tset.size ? <b>{S.tset.size}商品</b> : "まだ選んでいません。";
  if (S.draft !== null) return `${S.tpick.name} ${S.draft}${S.tpick.unit}`;
  return S.tsaid || `${all().length}品のうち${all().length - todo().length}品を数えました。`;
}
function goText() {
  if (S.tzero) return "在庫なしにする";
  if (S.draft !== null) return "保存して次へ";
  return S.closing ? "この額で終える" : "棚卸しを終える";
}
function Foot() {
  const on = paneView.useKey() > 0;
  const rest = todo().length + redo().length;
  const off = S.tzero
    ? !S.tset.size
    : S.takeDone || !all().length || (S.draft === null && rest > 0);
  return (
    <footer>
      <p id="twill">{on && <Will />}</p>
      <button
        id="tgo"
        hidden={on && off}
        onMouseDown={(e) => {
          e.preventDefault();
        }}
        onClick={finish}
      >
        {on && goText()}
      </button>
      <button id="tbye" data-go="home" hidden={on && !S.takeDone}>
        ホームへ戻る
      </button>
    </footer>
  );
}
export const Take = () => (
  <main id="take" className="split" hidden>
    <div className="left">
      <Head />
      <div className="find">
        <SearchBox
          id="tq"
          autoComplete="off"
          placeholder="読む、名前か番号を打つ"
          aria-label="数える商品を探す"
          onInput={seek}
          onKeyDown={findKey}
        />
        <Makers />
        <div className="seg">
          <Left id="tleft" left>
            まだの商品
          </Left>
          <Left id="tall" left={false}>
            全部
          </Left>
        </div>
      </div>
      <div className="sheet">
        <table>
          <colgroup>
            <col className="t1" />
            <col className="t2" />
            <col className="t3" />
            <col className="t6 opt" />
            <col className="t4" />
            <col className="t5" />
            <col />
          </colgroup>
          <thead>
            <tr>
              <th>商品</th>
              <th>大きさ</th>
              <th>色・柄</th>
              <th className="num opt">前回</th>
              <th className="num">アプリ</th>
              <th className="num">数えた数</th>
              <th className="word quiet">状態</th>
            </tr>
          </thead>
          <Rows />
        </table>
      </div>
    </div>
    <Detail />
    <Foot />
  </main>
);

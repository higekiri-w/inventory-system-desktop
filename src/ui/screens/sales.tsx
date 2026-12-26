// 売上（#sales）。1 日の会計を確かめ、日報を刷るまで。月と年の合計と、商品ごとの数も見る
import { Fragment, type HTMLAttributes, type MouseEvent, type ReactNode } from "react";
import { DEPTS, reg } from "../data/config";
import { all, depts, prod } from "../data/goods";
import {
  bills,
  days,
  monthPrinted,
  saveMonthPrinted,
  savePrinted,
  settle,
  shelve,
  sneed,
  spoil,
  today,
  unspoil,
} from "../data/sales";
import type { Bill, Day, Item, SaleLine } from "../data/types";
import { paint } from "../box";
import {
  Btn,
  Err,
  Field,
  H2,
  List,
  Pane,
  SearchBox,
  Slim,
  Stepper,
  Undo,
  dataOf,
  heard,
  useMark,
  view,
} from "../parts";
import {
  $,
  BNAME,
  JANS,
  NAV,
  clock,
  digits,
  dname,
  focusIn,
  have,
  lword,
  neg,
  plain,
  sign,
  withZero,
  yen,
  ymd,
} from "../shared";
import { S } from "../state";
import { rateAt, taxOf } from "./config";
import { choose, showGone } from "./goods";
import { summary } from "./home";
import { goTo, regTry } from "./shell";

type Bills = Pick<Day, "bills">;

let per: "day" | "month" | "year" = "day";
let day0 = today; // 開いている日
let cy = 2026; // 開いている年と月
let cm = 12;
let step: 1 | 2 | 3 | 4 = 1; // 閉店の流れ: 1 会計を確かめる、2 紙を見る、3 刷る、4 刷った
let draftAt = ""; // 紙を開いた時刻
let bpick = bills.at(0); // 選んでいる会計
let inside = false; // 右の面に、その日の内訳を出している
let byGoods = false; // 商品ごとに見る
let gpick = ""; // 選んでいる商品
let everywhere = false; // 全部の日から探す
let q = ""; // 探す欄の言葉
const sorts = { time: "t", goods: "n" };

const frameView = view(); // 閉店の流れ、上の帯、下の帯と、どこを隠すか
const listView = view();
const calView = view();
const paneView = view();
const shelfView = view();
const hitsView = view();
const paperView = view();

// ---- 数える
const sday = (x: Day) => (x.y === 2026 ? `${x.m}月${x.d}日` : `${x.y}/${x.m}/${x.d}`);
const dayOf = (b: Bill) => b.day ?? today; // 見本を作るときに、必ず入る
const monthOf = (y: number, m: number) => days.filter((x) => x.y === y && x.m === m);
const yearOf = (y: number) => days.filter((x) => x.y === y);
const join = (v: Day[]): Bills => ({ bills: v.flatMap((x) => x.bills) });
const byen = (b: Bill) => b.lines.reduce((n, l) => n + l.yen, 0);
export const stotal = (x: Bills = day0): number => x.bills.reduce((n, b) => n + byen(b), 0);
const monthSum = (y: number, m: number) => stotal(join(monthOf(y, m)));
const nameless = (b: Bill) =>
  b.answer === "order" ? "取り寄せの商品" : b.answer === "other" ? "在庫にない商品" : "";
const bname = (b: Bill) => b.item?.name ?? (b.lines[0].name || nameless(b) || "金額だけ");
const dept = (b: Bill, l: SaleLine) =>
  b.answer === "order"
    ? "取り寄せ"
    : (depts[(b.item?.name ?? l.name).split(" ")[0]] ??
      (b.answer === "other" ? "そのほか" : "分からない"));
const pay = (b: Bill) => b.pay;
/** 登録しかけの商品は除く */
const named = (name?: string): Item | undefined => all().find((i) => i.name === name);
const unitOf = (name: string) =>
  !name
    ? ""
    : (named(name)?.unit ?? (name.startsWith("ウール") ? "玉" : name === "はぎれ" ? "枚" : "本"));
const each = (l: { yen: number; n: number }) => yen(Math.round(l.yen / l.n));
/** 右の枠の商品の名と、1 つでなければ、その下に「750円 × 10玉」。金額だけの会計は、一覧と同じに名だけ */
const counted = (b: Bill, l: SaleLine, name: string) =>
  Math.abs(l.n) === 1 || !(l.name || b.item)
    ? name
    : `${name}\n${each(l)} × ${Math.abs(l.n)}${unitOf(b.item?.name ?? l.name)}`;

interface Sold {
  name: string;
  no: string;
  unit: string;
  n: number;
  yen: number;
  dept: string;
}
/** 商品別: 同じ商品はまとめる。商品が不明の会計は、時刻をつけて 1 行で残す */
function goodsSold(x: Bills) {
  const m = new Map<string, Sold>();
  for (const b of x.bills)
    for (const l of b.lines) {
      const name = b.item?.name ?? l.name;
      const i = named(name);
      const key = name || nameless(b) || `商品が不明の会計（${b.when}）`;
      const r = m.get(key) ?? {
        name: key,
        no: i?.no ?? JANS[name.split(" ")[0]] ?? "",
        unit: unitOf(name),
        n: 0,
        yen: 0,
        dept: dept(b, l),
      };
      r.n += l.n;
      r.yen += l.yen;
      m.set(key, r);
    }
  return [...m.values()]
    .filter((r) => r.n || r.yen)
    .sort((a, b) => a.dept.localeCompare(b.dept, "ja") || b.yen - a.yen);
}
function sums(key: (b: Bill, l: SaleLine) => string, x: Bills) {
  const m = new Map<string, number>();
  for (const b of x.bills)
    for (const l of b.lines) m.set(key(b, l), (m.get(key(b, l)) ?? 0) + l.yen);
  return [...m].filter((r) => r[1]).sort((a, b) => b[1] - a[1]);
}
const paperBody = (x: Day) => JSON.stringify([sums(pay, x), sums(dept, x), goodsSold(x)]);
/** 刷った後に、売上が変わった */
export const stale = (x: Day = day0): boolean =>
  !!x.printed && x.printed.body !== null && x.printed.body !== paperBody(x);
const printed = () => (per === "day" ? day0.printed : (monthPrinted[`${cy}-${cm}`] ?? null));

// ---- 探す
const words = (t = q) => plain(t).split(/\s+/).filter(Boolean);
const finding = () => !byGoods && q.trim() !== "";
/** 全部の日から探している */
const wide = () => finding() && everywhere;
const calendar = () => per !== "day" && !byGoods && !finding();
function found(allDays = everywhere) {
  const w = words();
  const v = allDays ? days : per === "day" ? [day0] : per === "year" ? yearOf(cy) : monthOf(cy, cm);
  return join(v).bills.filter((b) => {
    const names = b.lines.map((l) => l.name).join(" ");
    const text = plain(
      `${sday(dayOf(b))} ${b.when} ${b.no} ${b.pay} ${byen(b)} ${names} ${bname(b)} ${BNAME[b.kind ?? ""] ?? ""}`,
    );
    return w.every((x) => text.includes(x));
  });
}
/** 今見ている期間と、くらべる 1 つ前（月なら前の月、年なら前の年） */
function span(): { now: Bills; was: Bills | null; label: string } {
  if (per === "day") return { now: day0, was: null, label: "" };
  if (per === "year") return { now: join(yearOf(cy)), was: join(yearOf(cy - 1)), label: "前の年" };
  const p = new Date(cy, cm - 2, 1);
  return {
    now: join(monthOf(cy, cm)),
    was: join(monthOf(p.getFullYear(), p.getMonth() + 1)),
    label: "前の月",
  };
}
function goodsRows() {
  const { now, was } = span();
  const old = new Map(was && goodsSold(was).map((x) => [x.name, x.n]));
  const k = sorts.goods;
  return goodsSold(now)
    .map((x) => ({ ...x, was: old.get(x.name) ?? 0 }))
    .filter((x) => words().every((w) => plain(`${x.name} ${x.no} ${x.dept}`).includes(w)))
    .sort((a, b) =>
      k === "name"
        ? a.name.localeCompare(b.name, "ja", { numeric: true })
        : (k === "n" ? b.n - a.n : 0) || b.yen - a.yen,
    );
}

// ---- 描く
let rows: ReturnType<typeof goodsRows> = []; // 商品ごとの一覧の行
let bad = ""; // 棚の数の下に出すエラー
let hitq = ""; // 売れた商品を探す言葉
export function spaint(): void {
  q = $("sq").value;
  bad = hitq = "";
  if (byGoods) {
    rows = goodsRows();
    if (!rows.some((x) => x.name === gpick)) gpick = rows.at(0)?.name ?? "";
  }
  if (calendar()) calView.redraw();
  else listView.redraw();
  paneView.redraw();
  frameView.redraw();
  $("ssort").value = sorts[byGoods ? "goods" : "time"];
  $("cyear").value = String(cy);
  $("cmonth").value = String(cm);
  if (step > 1) paperView.redraw();
}
const toPane = () => {
  focusIn("spane", "h2");
};
/** 探した結果から選び直す。月と年は、見つからなければ外して、集計を出す */
function repick() {
  const f = found();
  if (!(bpick && f.includes(bpick)) && (f.length || per !== "day")) bpick = f.at(0);
}
/** 探す所（年・月・全部の日）を替えた後 */
function turned() {
  if (finding()) repick();
  spaint();
}
const firstOf = (x: Day) => x.bills.find(sneed) ?? x.bills.at(0);
/** その日の会計を、確かめるものから選んで開く */
function turnTo(x: Day) {
  everywhere = inside = false;
  day0 = x;
  per = "day";
  step = 1;
  bpick = firstOf(x);
}
export const openDay = (x: Day): void => {
  turnTo(x);
  byGoods = false;
  $("sq").value = "";
  spaint();
};
export const bchoose = (b: Bill): void => {
  if (!finding()) day0 = dayOf(b);
  bpick = b;
  inside = false;
  step = 1;
  spaint();
  toPane();
};
/** 期間を替えても、見方（会計ごと・商品ごと）と並びはそのまま */
function setPer(v: typeof per) {
  if (per === "day" && v !== "day") {
    cy = day0.y;
    cm = day0.m;
  }
  per = v;
  everywhere = inside = false;
  step = 1;
  if (v === "day" && !(bpick && day0.bills.includes(bpick))) bpick = firstOf(day0);
  if (!byGoods) $("sq").value = "";
  spaint();
}

/** この画面へ移ってきたとき */
export function arrive(t: HTMLElement): void {
  openDay(days[Number(t.dataset.day ?? 0)]);
  toPane();
}

const Mk = ({ on = true, children }: { on?: boolean; children: ReactNode }) =>
  on ? <span className="mk">{children}</span> : children;
/** 場面によって隠す所。中身は描き直さない */
function Part({ when, ...props }: HTMLAttributes<HTMLDivElement> & { when: () => boolean }) {
  frameView.useKey();
  return <div {...props} hidden={!when()} />;
}

// ---- 閉店の流れ。どこにいて、次に何が起きるかを、最初から見せる
function Steps() {
  const on = frameView.useKey() > 0;
  return (
    <ol id="steps" aria-label="閉店の流れ" hidden={per !== "day" || wide()}>
      {on &&
        ["会計を確かめる", "紙を見る", "刷る"].map((n, k) => {
          const done = k + 1 < step || step === 4;
          return (
            <li
              className={done ? "done" : ""}
              aria-current={k + 1 === step ? "step" : undefined}
              key={n}
            >
              <b>{done ? "✓" : k + 1}</b>
              {n}
            </li>
          );
        })}
    </ol>
  );
}

// ---- 上の帯
/** ほかの日を開く。見方と、商品ごとの探す言葉はそのまま */
function toDay(x: Day) {
  turnTo(x);
  if (!byGoods) $("sq").value = "";
  spaint();
}
const NOW = { day: "今日", month: "今月", year: "今年" };
/** 今日・今月・今年へ戻る */
function toNow() {
  if (per === "day") toDay(today);
  else {
    [cy, cm] = [2026, 12];
    turned();
  }
  $("sprev").focus();
}
/** 日・月・年を 1 つ動かす。1 で前へ、-1 で次へ */
function move(back: 1 | -1) {
  if (per === "day") {
    toDay(days[days.indexOf(day0) + back]);
    return;
  } else if (per === "year") cy -= back;
  else {
    const t = new Date(cy, cm - 1 - back, 1);
    cy = t.getFullYear();
    cm = t.getMonth() + 1;
  }
  turned();
}
const onYear = heard((v) => {
  cy = Number(v);
  turned();
});
const onMonth = heard((v) => {
  cm = Number(v);
  turned();
});
function Now() {
  const on = frameView.useKey() > 0;
  const n = day0.bills.filter(sneed).length;
  return (
    <p className="now" id="snow" role="status" hidden={per !== "day"}>
      {on &&
        per === "day" &&
        !wide() &&
        (n ? (
          <>
            確かめる会計が<em>{n}</em>つあります。
          </>
        ) : stale() ? (
          "刷った後に、売上が変わりました。"
        ) : day0.printed ? (
          "日報は刷りました。"
        ) : (
          "確かめる会計はありません。"
        ))}
    </p>
  );
}
function Head() {
  const on = frameView.useKey() > 0;
  const at = days.indexOf(day0);
  const pressed = (v: boolean) => (on ? v : undefined);
  const end = (y: number, m: number) => cy === y && (per === "year" || cm === m);
  const last = per === "day" ? at === 0 : end(2026, 12);
  return (
    <header>
      <div className="days">
        <button
          id="sprev"
          hidden={wide()}
          disabled={on && (per === "day" ? at === days.length - 1 : end(2025, 1))}
          onClick={() => {
            move(1);
          }}
        >
          {on && (per === "day" ? "‹ 前の日" : "‹ 前")}
        </button>
        <h2 id="stitle" hidden={per !== "day" && !wide()}>
          {on && (wide() ? "全部の日の会計" : dname(day0))}
        </h2>
        <span id="ym" hidden={on && (per === "day" || wide())}>
          <select id="cyear" aria-label="年" ref={onYear}>
            {[2026, 2025].map((y) => (
              <option value={y} key={y}>{`${y}年`}</option>
            ))}
          </select>
          <select id="cmonth" aria-label="月" hidden={per === "year"} ref={onMonth}>
            {MONTHS.map((m) => (
              <option value={m} key={m}>{`${m}月`}</option>
            ))}
          </select>
        </span>
        <button
          id="snext"
          hidden={wide()}
          disabled={on && last}
          onClick={() => {
            move(-1);
          }}
        >
          {on && (per === "day" ? "次の日 ›" : "次 ›")}
        </button>
        <button id="stoday" hidden={wide()} disabled={on && last} onClick={toNow}>
          {on && NOW[per]}
        </button>
        <button
          id="ssum"
          hidden={per !== "day" || wide() || byGoods}
          aria-pressed={pressed(inside)}
          onClick={() => {
            inside = !inside;
            spaint();
          }}
        >
          内訳
        </button>
        <div className="seg" id="sspan">
          {PERS.map(([id, v, t]) => (
            <button
              id={id}
              aria-pressed={pressed(per === v)}
              onClick={() => {
                setPer(v);
              }}
              key={id}
            >
              {t}
            </button>
          ))}
        </div>
      </div>
      <Now />
    </header>
  );
}
const WEEK = "日月火水木金土";
const MONTHS = Array.from({ length: 12 }, (_, k) => k + 1);
const PERS = [
  ["sday", "day", "日"],
  ["smonth", "month", "月"],
  ["smode", "year", "年"],
] as const;
const SORTS = {
  time: [
    ["t", "新しい順"],
    ["yen", "金額が多い順"],
    ["n", "数が多い順"],
  ],
  goods: [
    ["n", "数が多い順"],
    ["yen", "金額が多い順"],
    ["name", "名前の順"],
  ],
};
function lookBy(goods: boolean) {
  byGoods = goods;
  everywhere = inside = false;
  $("sq").value = "";
  spaint();
}
function typed() {
  q = $("sq").value;
  if (!q.trim()) everywhere = false;
  if (!byGoods) {
    inside = false;
    repick();
  }
  spaint();
}
function Find() {
  const on = frameView.useKey() > 0;
  const kind = byGoods ? "goods" : "time";
  const where =
    everywhere && !byGoods
      ? "全部の日"
      : per === "day"
        ? `${day0.y === 2026 ? "" : `${day0.y}年`}${day0.m}月${day0.d}日`
        : per === "year"
          ? `${cy}年`
          : `${cm}月`;
  return (
    <div className="find">
      <SearchBox
        id="sq"
        autoComplete="off"
        placeholder={on ? `${where}の${byGoods ? "商品" : "会計"}を探す` : "商品、金額、日付、番号"}
        aria-label="売上を探す"
        onInput={typed}
      />
      <div className="seg" id="sview">
        <button
          id="stime"
          aria-pressed={on ? !byGoods : undefined}
          onClick={() => {
            lookBy(false);
          }}
        >
          {on && { day: "会計ごと", month: "日ごと", year: "月ごと" }[per]}
        </button>
        <button
          id="sgoods"
          aria-pressed={on ? byGoods : undefined}
          onClick={() => {
            lookBy(true);
          }}
        >
          商品ごと
        </button>
      </div>
      <select
        id="ssort"
        aria-label="並び"
        hidden={calendar()}
        onChange={(e) => {
          sorts[kind] = e.target.value;
          spaint();
        }}
      >
        {on && (
          <Fragment key={kind}>
            {SORTS[kind].map(([k, t]) => (
              <option value={k} key={k}>
                {t}
              </option>
            ))}
          </Fragment>
        )}
      </select>
    </div>
  );
}

// ---- カレンダー: 金額と、片付いていないことだけを出す。片付いた日には何も付けない
const todoOf = (x: Day) =>
  x.bills.some(sneed)
    ? "確かめる"
    : stale(x)
      ? "紙と違う"
      : !x.printed && x !== today
        ? "紙がまだ"
        : "";
const plainYen = (n: number) => n.toLocaleString("ja-JP");
function Year() {
  return (
    <div className="grid yr">
      {MONTHS.map((m) => {
        const [v, was] = [monthSum(cy, m), monthSum(cy - 1, m)];
        const n = monthOf(cy, m).filter(todoOf).length;
        return (
          <button
            data-m={m}
            className={m === cm ? "on" : ""}
            disabled={!v}
            onClick={() => {
              cm = m;
              per = "month";
              spaint();
              toPane();
            }}
            key={m}
          >
            <i>{`${m}月`}</i>
            <b>{v ? plainYen(v) : "—"}</b>
            <small>{was ? `前の年 ${plainYen(was)}` : ""}</small>
            {n > 0 && <Mk>{`残り${n}日`}</Mk>}
          </button>
        );
      })}
    </div>
  );
}
function DayCell({ x }: { x: Day }) {
  const todo = todoOf(x);
  return (
    <button
      data-d={x.d}
      className={x === day0 ? "on" : ""}
      aria-label={`${dname(x)} ${yen(stotal(x))} ${todo}`}
      onClick={() => {
        day0 = x;
        bpick = firstOf(x);
        spaint();
        focusIn("cal", ".on");
      }}
      onDoubleClick={() => {
        openDay(day0);
      }}
    >
      <i>{`${x.d}${x === today ? " 今日" : ""}`}</i>
      <b>{plainYen(stotal(x))}</b>
      {todo && <Mk>{todo}</Mk>}
    </button>
  );
}
function Month() {
  const first = new Date(cy, cm - 1, 1).getDay();
  const last = new Date(cy, cm, 0).getDate();
  const open = new Map(monthOf(cy, cm).map((x) => [x.d, x]));
  const weeks = Array.from({ length: Math.ceil((first + last) / 7) }, (_, w) =>
    Array.from({ length: 7 }, (_, k) => w * 7 + k + 1 - first),
  );
  return (
    <>
      <div className="wk">
        {Array.from(WEEK, (w) => (
          <span key={w}>{w}</span>
        ))}
        <span>週の計</span>
      </div>
      <div className="grid">
        {weeks.map((week, w) => {
          const sum = week.reduce((n, d) => n + stotal(open.get(d) ?? { bills: [] }), 0);
          return (
            <Fragment key={w}>
              {week.map((d) => {
                const x = open.get(d);
                return x ? (
                  <DayCell x={x} key={d} />
                ) : (
                  <span className="off" key={d}>
                    {d > 0 && d <= last && d}
                  </span>
                );
              })}
              <span className="sum">{sum ? plainYen(sum) : ""}</span>
            </Fragment>
          );
        })}
      </div>
    </>
  );
}
function Calendar() {
  const n = calView.useKey();
  return n > 0 && (per === "year" ? <Year key={n} /> : <Month key={n} />);
}

// ---- 一覧
const NAMED = { fontSize: 18 };
const COUNT = { fontSize: 20 };
const PAY = { paddingLeft: 10 };
const Empty = ({ children }: { children: string }) => (
  <tr>
    <td colSpan={5}>{children}</td>
  </tr>
);
function GoodsLines({ label }: { label: string }) {
  if (!rows.length)
    return <Empty>{q.trim() ? "見つかりません。" : "売れた商品はありません。"}</Empty>;
  return rows.map((x) => (
    <tr data-g={x.name} className={x.name === gpick ? "end cur" : "end"} key={x.name}>
      <td className="item">
        <button className="pick" style={NAMED}>
          {x.name}
        </button>
      </td>
      <td className="opt jan" style={{ fontSize: 16 }}>
        {x.no || "—"}
      </td>
      <td className="num">{x.n ? each(x) : "—"}</td>
      <td className="num">
        <b style={COUNT}>{neg(x.n)}</b>
      </td>
      {label && <td className="num quiet">{x.was || "—"}</td>}
      <td className="num">{yen(x.yen)}</td>
    </tr>
  ));
}
/** 会計の 1 行。先頭の行にだけ、時刻と状態を出す */
function Line({ b, k, dated }: { b: Bill; k: number; dated: boolean }) {
  const l = b.lines[k];
  const known = l.name || b.item;
  const need = k ? "" : sneed(b);
  return (
    <tr
      data-no={b.no}
      className={`${k === b.lines.length - 1 ? "end" : ""} ${b === bpick && !inside ? "cur" : ""}`}
    >
      <td>{k ? "" : dated ? sday(dayOf(b)) : b.when}</td>
      <td className="item">
        <button className="pick" style={NAMED}>
          {k ? l.name : bname(b)}
        </button>
      </td>
      <td className="num opt">{known ? each(l) : "—"}</td>
      <td className="num">
        <b style={COUNT}>{known ? neg(l.n) : "—"}</b>
      </td>
      <td className="opt3" style={PAY}>
        {k ? "" : b.pay}
      </td>
      <td className="num">{yen(l.yen)}</td>
      <td className={need ? "word" : "word quiet"}>
        {b.kind ? (
          `${k ? "" : `${BNAME[b.kind]}　`}${lword(b, l)}`
        ) : need ? (
          <Mk>{need}</Mk>
        ) : (
          !k && b.answer === "order" && "取り寄せ"
        )}
      </td>
    </tr>
  );
}
function BillLines({ dated }: { dated: boolean }) {
  const count = (b: Bill) => b.lines.reduce((n, l) => n + l.n, 0);
  const list = (finding() ? found() : [...day0.bills])
    .sort((a, b) =>
      sorts.time === "yen" ? byen(b) - byen(a) : sorts.time === "n" ? count(b) - count(a) : 0,
    )
    .slice(0, 60);
  const more = finding() && !everywhere ? found(true).length - found().length : 0;
  return (
    <>
      {list.map((b, n) =>
        b.lines.map((_, k) => <Line b={b} k={k} dated={dated} key={`${n}-${k}`} />),
      )}
      {!list.length && <Empty>{finding() ? "見つかりません。" : "会計はまだありません。"}</Empty>}
      {more > 0 && (
        <tr>
          <td colSpan={5}>
            {`ほかの日に${more}件あります。`}
            <button type="button" className="tlink2" data-sall="1" style={{ marginLeft: 14 }}>
              全部の日から探す
            </button>
          </td>
        </tr>
      )}
    </>
  );
}
function listClick(e: MouseEvent) {
  if (dataOf(e)?.sall) {
    everywhere = true;
    turned();
    $("sq").focus();
    return;
  }
  const { g, no } = dataOf(e, "tr") ?? {};
  if (g !== undefined) {
    gpick = g;
    spaint();
    toPane();
    return;
  }
  const b = no && join(days).bills.find((x) => x.no === Number(no));
  if (b) bchoose(b);
}
const GoodsCols = ({ label }: { label: string }) => (
  <>
    <col />
    <col className="j2 opt" />
    <col className="j3" />
    <col className="j4" />
    {label && <col className="j5" />}
    <col className="j6" />
  </>
);
const BillCols = () => (
  <>
    <col className="q1" />
    <col />
    <col className="q3 opt" />
    <col className="q4" />
    <col className="q5 opt3" />
    <col className="q6" />
    <col className="q7" />
  </>
);
const GoodsHead = ({ label }: { label: string }) => (
  <>
    <th>商品</th>
    <th className="opt">JAN</th>
    <th className="num">単価</th>
    <th className="num">数</th>
    {label && <th className="num">{label}</th>}
    <th className="num">金額</th>
  </>
);
const BillHead = ({ dated }: { dated: boolean }) => (
  <>
    <th>{dated ? "日" : "時刻"}</th>
    <th>商品</th>
    <th className="num opt">単価</th>
    <th className="num">数</th>
    <th className="opt3" style={PAY}>
      支払い
    </th>
    <th className="num">金額</th>
    <th className="word quiet">状態</th>
  </>
);
function Table() {
  const n = listView.useKey();
  const on = n > 0;
  const { label } = span();
  const dated = finding() && (everywhere || per !== "day");
  const cls = on ? (byGoods ? "gs" : "") : undefined;
  return (
    <table>
      <colgroup id="scols">{on && (byGoods ? <GoodsCols label={label} /> : <BillCols />)}</colgroup>
      <thead>
        <tr id="shead" className={cls}>
          {on && (byGoods ? <GoodsHead label={label} /> : <BillHead dated={dated} />)}
        </tr>
      </thead>
      <List id="slist" className={cls} onClick={listClick}>
        {on &&
          (byGoods ? <GoodsLines label={label} key={n} /> : <BillLines dated={dated} key={n} />)}
      </List>
    </table>
  );
}

// ---- 右の面
const Big = ({ px = 52, children }: { px?: number; children: ReactNode }) => (
  <p className="big" style={{ fontSize: `calc(${px}px * var(--k))` }}>
    {children}
  </p>
);
const Money = ({ rows: v }: { rows: [string, number][] }) => (
  <Slim rows={v.map(([a, b]) => [a, yen(b)])} />
);
/** 選んだ商品: 傾向が分かるよう、この 6 か月の数を並べる */
function OneGoods() {
  const x = rows.find((y) => y.name === gpick);
  if (!x) return <H2>商品がありません</H2>;
  const i = prod(x.name);
  const [y0, m0] =
    per === "month" ? [cy, cm] : per === "year" ? [cy, 12] : ([day0.y, day0.m] as const);
  const six = Array.from({ length: 6 }, (_, k) => new Date(y0, m0 - 1 - k, 1))
    .filter((t) => t.getFullYear() >= 2025)
    .map((t): [string, string] => {
      const [y, m] = [t.getFullYear(), t.getMonth() + 1];
      const n = join(monthOf(y, m))
        .bills.flatMap((b) => b.lines.filter((l) => (b.item?.name ?? l.name) === x.name))
        .reduce((sum, l) => sum + l.n, 0);
      return [`${y === y0 ? "" : `${y}年`}${m}月`, `${n}${x.unit}`];
    });
  return (
    <>
      <H2>{x.name}</H2>
      <p className="quiet">{i || !x.no ? x.dept : `${x.dept}、JAN ${x.no}`}</p>
      <p className="big">
        {x.n}
        <small>{x.unit}</small>
      </p>
      <p className="quiet">{`${yen(x.yen)}${i ? `、店の在庫 ${have(i)}${i.unit}` : ""}`}</p>
      <h3>月ごとの数</h3>
      <Slim rows={six} />
      {i && (
        <div className="ask">
          <Btn act="sgsee" cls="sub2">
            この商品を見る
          </Btn>
        </div>
      )}
    </>
  );
}
function OneYear() {
  const v = MONTHS.map((m): [number, number] => [m, monthSum(cy, m)]);
  const [m, most] = v.sort((a, b) => b[1] - a[1])[0];
  const was = stotal(join(yearOf(cy - 1)));
  return (
    <>
      <H2>{`${cy}年の売上`}</H2>
      <Big px={48}>{yen(stotal(join(yearOf(cy))))}</Big>
      <Money
        rows={[
          ...(was ? [[`${cy - 1}年`, was] satisfies [string, number]] : []),
          [`いちばん多い月（${m}月）`, most],
        ]}
      />
      <div className="ask">
        <p>月を押すと、その月が開きます。</p>
      </div>
    </>
  );
}
function OneMonth() {
  const x = day0;
  const n = x.bills.filter(sneed).length;
  if (x.y !== cy || x.m !== cm)
    return (
      <>
        <H2>{`${cy}年${cm}月`}</H2>
        <div className="ask">
          <p>日を押すと、その日の売上が出ます。</p>
        </div>
      </>
    );
  return (
    <>
      <H2>{dname(x)}</H2>
      <Split top={4} />
      <div className="ask">
        <p>
          {n
            ? `確かめる会計が${n}つあります。`
            : stale(x)
              ? "刷った後に、売上が変わりました。"
              : x.printed
                ? `日報は${x.printed.at}に刷りました。`
                : "日報は、まだ刷っていません。"}
        </p>
        <Btn act="openday" cls="main">
          この日の会計を見る
        </Btn>
      </div>
    </>
  );
}
/** その日の内訳。top は、出す部門の数 */
const Split = ({ top }: { top?: number }) => (
  <>
    <Big>{yen(stotal())}</Big>
    <h3>支払い別</h3>
    <Money rows={sums(pay, day0)} />
    <h3>部門別</h3>
    <Money rows={sums(dept, day0).slice(0, top)} />
  </>
);
const BillTop = ({ b }: { b: Bill }) => (
  <>
    <H2>
      {`${dayOf(b) !== day0 ? `${sday(dayOf(b))} ` : ""}${b.when}の${BNAME[b.kind ?? ""] ?? "会計"}`}
    </H2>
    <p className="quiet">{`${b.pay}、番号 ${b.no}`}</p>
    <Big>{yen(byen(b))}</Big>
  </>
);
/** 返品と交換: 在庫はレジの会計どおりに直っている。どう動いたかを見せ、店主に打ち直させない */
function Returned({ b }: { b: Bill }) {
  const moved = b.lines.flatMap((l) => {
    const i = prod(l.name);
    return i ? [{ i, l }] : [];
  });
  return (
    <>
      <BillTop b={b} />
      <Slim
        rows={[
          ...b.lines.map((l): [string, string] => [
            counted(b, l, `${lword(b, l)}　${l.name}`),
            yen(l.yen),
          ]),
          ["元の会計", b.from],
        ]}
      />
      <h3>在庫（直してあります）</h3>
      <Slim rows={moved.map(({ i, l }) => [l.name, `${sign(-l.n)}${i.unit}`])} />
      {moved.some(({ l }) => l.n < 0) && (
        <div className="ask">
          {b.spoil?.i.moves.includes(b.spoil.m) ? (
            <>
              <p>戻った商品を、廃棄にしました。</p>
              <Undo act="unspoil" />
            </>
          ) : (
            <Btn act="spoil" cls="sub2">
              売り物にできないので廃棄する
            </Btn>
          )}
        </div>
      )}
    </>
  );
}
const Opts = ({ b, v }: { b: Bill; v: [string, string][] }) =>
  v.map(([a, t]) => (
    <button type="button" data-act={a} aria-pressed={b.answer === a} key={a}>
      {t}
    </button>
  ));
/** 金額が同じ商品を先に出す。金額だけで決めず、店主に選んでもらう */
function Hits({ b }: { b: Bill }) {
  hitsView.useKey();
  const w = words(hitq);
  const y = byen(b);
  const f =
    b.item && !w.length
      ? [b.item]
      : all()
          .filter((i) => w.every((x) => plain(`${i.name} ${i.no}`).includes(x)))
          .sort((p, r) => Number(r.price === y) - Number(p.price === y))
          .slice(0, 3);
  return (
    <div id="hits">
      {f.map((i) => (
        <button
          type="button"
          data-act="hit"
          data-name={i.name}
          aria-pressed={b.item === i}
          key={i.name}
        >
          {`${i.name}（${i.price}円）`}
        </button>
      ))}
      {!f.length && <p>見つかりません。</p>}
    </div>
  );
}
function shelfErr(text: string) {
  bad = text;
  shelfView.patch();
}
function Shelf({ b }: { b: Bill }) {
  shelfView.useKey();
  return (
    <>
      <p style={{ marginTop: 14 }}>
        <Mk on={b.shelf === undefined}>棚に今ある数</Mk>
      </p>
      <div className="two" style={{ marginTop: 8 }}>
        <Stepper>
          <Field
            cls={useMark(!!bad, "bad")}
            data-shelf=""
            inputMode="numeric"
            first={b.shelf}
            aria-label="棚に今ある数"
            onInput={() => {
              shelfErr("");
            }}
            onKeyDown={(e) => {
              if (e.key !== "Enter" || e.nativeEvent.isComposing) return;
              e.preventDefault();
              countShelf(b);
            }}
          />
        </Stepper>
        <Btn act="shelf">合わせる</Btn>
      </div>
      {bad && <Err>{bad}</Err>}
    </>
  );
}
function OneBill({ b }: { b: Bill }) {
  const need = !!sneed(b);
  const next = !need && per === "day" && day0.bills.some(sneed) && (
    <Btn act="snext" cls="main">
      次の会計へ
    </Btn>
  );
  const i = b.moved?.i ?? (b.ask === "short" ? named(b.lines[0].name) : undefined);
  return (
    <>
      <BillTop b={b} />
      <Slim
        rows={[
          ...b.lines.map((l, k): [string, string] => [
            counted(b, l, k ? l.name : bname(b)),
            yen(l.yen),
          ]),
          ...(i ? [["店の在庫", `${have(i)}${i.unit}`] satisfies [string, string]] : []),
        ]}
      />
      {b.ask === "unknown" && (
        <div className="ask">
          <strong>
            <Mk on={need}>何が売れましたか</Mk>
          </strong>
          <div className="two three">
            <Opts
              b={b}
              v={[
                ["item", "店の商品"],
                ["order", "取り寄せ"],
                ["other", "在庫にない"],
              ]}
            />
          </div>
          {b.answer === "item" && (
            <div style={{ marginTop: 12 }}>
              <input
                className="text"
                data-item=""
                placeholder="商品を探す"
                aria-label="売れた商品を探す"
                onInput={(e) => {
                  hitq = e.currentTarget.value;
                  hitsView.patch();
                }}
              />
              <Hits b={b} />
            </div>
          )}
          {next}
        </div>
      )}
      {b.ask === "short" && (
        <div className="ask">
          <strong>
            <Mk on={b.answer === null}>在庫の数と合わない</Mk>
          </strong>
          <div className="two">
            <Opts
              b={b}
              v={[
                ["order", "取り寄せの商品"],
                ["shop", "店の商品"],
              ]}
            />
          </div>
          {b.answer === "shop" && <Shelf b={b} />}
          {next}
        </div>
      )}
    </>
  );
}
function Body() {
  if (byGoods) return <OneGoods />;
  if (per !== "day" && !(finding() && bpick)) return per === "year" ? <OneYear /> : <OneMonth />;
  if (inside)
    return (
      <>
        <H2>{`${dname(day0)}の内訳`}</H2>
        <Split />
      </>
    );
  if (!bpick)
    return (
      <>
        <H2>会計はまだありません</H2>
        <p style={{ marginTop: 8 }}>レジで会計すると、ここに出ます。</p>
      </>
    );
  return bpick.kind ? <Returned b={bpick} /> : <OneBill b={bpick} />;
}
/** 答えた後は、次の会計、打つ欄、見出しの順に焦点を置く */
const toNext = (...css: string[]) => {
  const at = ["[data-act=snext]", ...css].find((x) => $("spane").querySelector(x));
  focusIn("spane", at ?? "h2");
};
function countShelf(b: Bill) {
  const box = $("spane").querySelector<HTMLInputElement>("[data-shelf]");
  const v = digits(box?.value ?? "");
  if (!v || v.length > 4) {
    shelfErr(v ? "数が大きすぎる" : "数を打つ");
    box?.focus();
    return;
  }
  shelve(b, Number(v));
  spaint();
  paint();
  toNext();
}
function press(act: string, name?: string) {
  if (act === "sgsee") {
    const i = prod(gpick);
    if (!i) return;
    goTo(NAV("goods"), "in");
    if (i.gone) showGone();
    choose(i);
    return;
  }
  if (act === "openday") {
    openDay(day0);
    toPane();
    return;
  }
  const b = act === "snext" ? day0.bills.find(sneed) : bpick;
  if (!b) return;
  if (act === "snext") bchoose(b);
  else if (act === "shelf") countShelf(b);
  else if (act === "spoil" || act === "unspoil") {
    const l = b.lines.find((x) => x.n < 0);
    const i = l && prod(l.name);
    if (act === "unspoil") unspoil(b);
    else if (i) spoil(b, i, l.n);
    S.back = null;
    spaint();
    paint();
    toPane();
  } else {
    if (act === "hit") settle(b, "item", named(name));
    else settle(b, act);
    spaint();
    paint();
    toNext("[data-item], [data-shelf]");
  }
}
function PaneBody() {
  const n = paneView.useKey();
  return n > 0 && <Body key={n} />;
}
function Detail({ children }: { children: ReactNode }) {
  frameView.useKey();
  return (
    <Pane
      id="spane"
      aria-label="選んでいる会計"
      hidden={step > 1}
      onClick={(e) => {
        const { act, name } = dataOf(e) ?? {};
        if (act) press(act, name);
      }}
    >
      {children}
    </Pane>
  );
}

// ---- 日報の紙と、月の紙
/** 税の内訳: 売った日の率で分ける */
function taxRows(x: Bills): [string, number][] {
  const day = per === "day" ? ymd(day0.y, day0.m, day0.d) : ymd(cy, cm, 28);
  const m = new Map([[rateAt(day), 0]]);
  for (const b of x.bills)
    for (const l of b.lines) {
      const at = dayOf(b);
      const r = taxOf(ymd(at.y, at.m, at.d));
      m.set(r, (m.get(r) ?? 0) + l.yen);
    }
  return [...m]
    .sort((a, b) => b[0] - a[0])
    .flatMap(([r, v]): [string, number][] => [
      [`${r}%の売上`, v],
      ["　うち消費税", Math.floor((v * r) / (100 + r))],
    ]);
}
const Sums = ({ title, rows: v }: { title: string; rows: [string, number][] }) => (
  <div>
    <h2>{title}</h2>
    <table>
      <tbody>
        {v.map(([a, b], k) => (
          <tr className={b ? "" : "zero"} key={k}>
            <td>{a}</td>
            <td className="num">{yen(b)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  </div>
);
const ByDay = () => (
  <>
    <h2>日ごとの売上</h2>
    <ul className="depts">
      {monthOf(cy, cm)
        .reverse()
        .map((x) => (
          <li key={x.d}>
            <span>{`${x.d}日（${WEEK[new Date(x.y, x.m - 1, x.d).getDay()]}）`}</span>
            <span>{yen(stotal(x))}</span>
          </li>
        ))}
    </ul>
  </>
);
const ByGoods = () => (
  <>
    <h2>商品別</h2>
    <table>
      <thead>
        <tr>
          <th>商品</th>
          <th>番号</th>
          <th>部門</th>
          <th className="num">数量</th>
          <th className="num">金額</th>
        </tr>
      </thead>
      <tbody>
        {goodsSold(day0).map((r) => (
          <tr key={r.name}>
            <td>{r.name}</td>
            <td className="jan">{r.no}</td>
            <td>{r.dept}</td>
            <td className="num">{r.unit ? neg(r.n) + r.unit : ""}</td>
            <td className="num">{yen(r.yen)}</td>
          </tr>
        ))}
      </tbody>
      <tfoot>
        <tr>
          <td colSpan={4}>合計</td>
          <td className="num">{yen(stotal())}</td>
        </tr>
      </tfoot>
    </table>
  </>
);
function Backs() {
  const v = day0.bills.filter((b) => b.kind);
  if (!v.length) return;
  return (
    <>
      <h2>返品・交換（上の数と金額に入っています）</h2>
      <table>
        <thead>
          <tr>
            <th>時刻</th>
            <th />
            <th>商品</th>
            <th className="num">数量</th>
            <th className="num">金額</th>
          </tr>
        </thead>
        <tbody>
          {v.map((b, n) =>
            b.lines.map((l, k) => (
              <tr key={`${n}-${k}`}>
                <td>{k ? "" : b.when}</td>
                <td>{`${BNAME[b.kind ?? ""]}で${lword(b, l)}`}</td>
                <td>{l.name}</td>
                <td className="num">{`${neg(l.n)}${prod(l.name)?.unit ?? ""}`}</td>
                <td className="num">{yen(l.yen)}</td>
              </tr>
            )),
          )}
        </tbody>
      </table>
    </>
  );
}
function Sheet() {
  const day = per === "day";
  const x = day ? day0 : join(monthOf(cy, cm));
  const was = printed();
  return (
    <>
      <div className="top">
        <h1>
          {day
            ? `売上日報　${day0.y === 2026 ? "2026年" : ""}${dname(day0)}`
            : `月の売上　${cy}年${cm}月`}
        </h1>
        <p>
          {`${draftAt}現在`}
          {day && day0 === today && !reg.ok && (
            <>
              <br />
              {`レジの売上は${reg.at}まで`}
            </>
          )}
        </p>
      </div>
      {was && <p className="again">{`2回目以降の紙です。${was.at}の紙と差し替えてください。`}</p>}
      <p className="sum">
        {yen(stotal(x))}
        <small>{`会計 ${x.bills.length}件`}</small>
      </p>
      <div className="cols">
        <Sums title="支払い別" rows={withZero(["現金", "PayPay", "商品券"], sums(pay, x))} />
        <Sums title="消費税（合計に含む）" rows={taxRows(x)} />
        <Sums
          title="引いてある分"
          rows={[
            ["値引き", 0],
            ["返金", x.bills.reduce((n, b) => n + Math.max(0, -byen(b)), 0)],
          ]}
        />
      </div>
      <h2>部門別</h2>
      <ul className="depts">
        {withZero(DEPTS, sums(dept, x)).map(([a, b]) => (
          <li className={b ? "" : "zero"} key={a}>
            <span>{a}</span>
            <span>{yen(b)}</span>
          </li>
        ))}
      </ul>
      {day ? (
        <>
          <ByGoods />
          <Backs />
        </>
      ) : (
        <ByDay />
      )}
    </>
  );
}
function Paper() {
  const n = paperView.useKey();
  return (
    <article id="paper" aria-label="日報の紙">
      {n > 0 && <Sheet key={n} />}
    </article>
  );
}

// ---- 下の帯
function Will() {
  const was = printed();
  if (finding() && !everywhere) return `${found().length}件`;
  if (step === 4 && was) return `${was.at}に印刷へ送りました。`;
  if (per === "year")
    return (
      <>
        <b>{yen(stotal(join(yearOf(cy))))}</b>
        {`${cy}年の合計`}
      </>
    );
  if (per === "month")
    return (
      <>
        <b>{yen(monthSum(cy, cm))}</b>
        {`${cm}月の合計`}
      </>
    );
  if (wide()) {
    const n = found().length;
    return `${n}件${n > 60 ? "（新しい60件を出しています）" : ""}`;
  }
  return (
    <>
      <b>{yen(stotal())}</b>
      {`会計 ${day0.bills.length}件`}
      {day0 === today && reg.state !== "new" && `、${reg.at}まで`}
      {step > 1 && day0.bills.some(sneed) && "、不明の分も載ります"}
    </>
  );
}
function printOut() {
  step = 3;
  frameView.patch();
  try {
    window.print();
  } catch {
    /* 見本の置き場所によっては印刷の画面を開けない */
  }
  if (per === "day") savePrinted(draftAt, day0, paperBody(day0));
  else saveMonthPrinted(draftAt, `${cy}-${cm}`);
  step = 4;
  frameView.patch();
  summary();
  $("sgo").focus();
}
function go(e: MouseEvent) {
  if (e.detail > 1) return;
  if (step === 1) {
    if (per === "day" && day0 === today) regTry();
    step = 2;
    draftAt = clock();
    spaint();
    $("desk").scrollTop = 0;
    $("desk").focus();
  } else if (step < 4) printOut();
  else if (per === "day") goTo(NAV("home"), "nav");
  else {
    step = 1;
    spaint();
  }
}
function Foot() {
  const on = frameView.useKey() > 0;
  const day = per === "day";
  return (
    <footer>
      <p id="swill">{on && <Will />}</p>
      <button
        id="sback"
        className="back"
        hidden={on && step === 1}
        onClick={() => {
          step = 1;
          spaint();
          toPane();
        }}
      >
        {day ? "会計へ戻る" : "カレンダーへ戻る"}
      </button>
      <button id="sgo" hidden={per === "year" || wide()} onClick={go}>
        {on &&
          (step === 1
            ? day
              ? "紙を見る"
              : "月の紙を見る"
            : step === 4
              ? day
                ? "ホームへ戻る"
                : "カレンダーへ戻る"
              : printed()
                ? "もう一度刷る"
                : "刷る")}
      </button>
    </footer>
  );
}

export const Sales = () => (
  <main id="sales" className="split" hidden>
    <Steps />
    <Part className="left" id="sleft" when={() => step === 1}>
      <Head />
      <Find />
      <Part id="cal" when={calendar}>
        <Calendar />
      </Part>
      <Part className="sheet" id="stable" when={() => !calendar()}>
        <Table />
      </Part>
    </Part>
    <Detail>
      <PaneBody />
    </Detail>
    <Part id="desk" className="desk" tabIndex={-1} when={() => step > 1}>
      <Paper />
    </Part>
    <Foot />
  </main>
);

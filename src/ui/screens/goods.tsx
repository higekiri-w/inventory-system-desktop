// 商品（#goods）。左の一覧と、選んだ商品の数・値段・知らせる数を直す右の面
import {
  Fragment,
  type InputHTMLAttributes,
  type KeyboardEvent,
  type MouseEvent,
  type ReactNode,
  type UIEvent,
} from "react";
import { paint } from "../box";
import { ask, askRecord, kept, type Kept, type Win } from "../confirm";
import { now } from "../data/box";
import { reg } from "../data/config";
import {
  MAX_SELLING_PRICE,
  all,
  askAfter,
  askCount,
  askGone,
  askLoss,
  askNow,
  askPrice,
  askUncount,
  askUnloss,
  lookUncount,
  refuse,
  unlossJob,
  deptName,
  finds,
  items,
  idsOf,
  key,
  mates,
  moveStock,
  nameOf,
  onceReset,
  partsOf,
  prod,
  same,
  saveItem,
  serKey,
  serName,
  unmove,
  type Wrote,
} from "../data/goods";
import { counted, dayOf, reader, toRow, undoable } from "../data/hist";
import { allReach, flush, onceDue, sends, sentText, settleClash, unsent } from "../data/price";
import { DIRECT, dealer, houseKey, houseOf } from "../data/regist";
import { pace } from "../data/sales";
import { type Reply, send } from "../data/send";
import type { Happened, Item, Move } from "../data/types";
import {
  Ask,
  Btn,
  Err,
  Field,
  H2,
  ICON,
  List,
  Missing,
  Pair,
  Pane,
  SearchBox,
  Slim,
  Stepper,
  Svg,
  Table,
  Words,
  dataOf,
  heard,
  mark,
  noHit,
  useMark,
  view,
} from "../parts";
import {
  $,
  R2,
  byText,
  digits,
  focusIn,
  noOf,
  have,
  inst,
  into,
  plain,
  sign,
  soon,
  stock,
  yenOr,
  pickAll,
  touched,
  typedIn,
} from "../shared";
import { S, on, type State } from "../state";
import { UNDO } from "../words";
import { coming, few, lowLine, ruleText } from "./config";
import { summary } from "./home";
import { openEdit, rpaint } from "./regist";
import { Add, crumbs } from "./shell";

S.adding = false;
S.pick = items[0];
S.job = null;
S.split = null;
S.said = "";
S.back = null;
S.nshow = false;
S.ser = null;
let lowEdit = false;
let noteEdit = false;
/** 全部の値札を替えた直後だけ、右に出す結果 */
let done: { res: Kept; sent: string } | null = null;

// ---- 直した行に残す、前の値（D-217）
type At = "price" | "stock";
/** a と b は、前と後の、画面に出す字。was は、売価を取り消すときに送る額 */
interface Did {
  i: Item;
  at: At;
  a: string;
  b: string;
  was: number;
}
const TEXT: Record<At, (i: Item) => string> = {
  price: (i) => `${i.price}円`,
  stock: (i) => `${stock(i)}${i.unit}`,
};
/** 新しい順 */
let dids: Did[] = [];
/** 直した商品。探し直すか、絞り直すか、画面に入り直すまで、絞り込みに合わなくなっても一覧に残す */
const stay = new Set<Item>();
/** 書いた値が、今もそのままの間だけ */
const didOf = (i: Item, at: At) =>
  dids.find((r) => r.i === i && r.at === at && TEXT[at](i) === r.b);
/** 前の値を消す。履歴で取り消したときも呼ぶ。在庫が同じ数のままだと、値の比べでは消えない（UI-HIST-D6） */
export const forget = (i: Item, at: At) => {
  dids = dids.filter((r) => r.i !== i || r.at !== at);
};
/** 前の値 a を残す。商品ごとに売価と在庫を 1 つずつ、新しい 5 商品 */
const note = (i: Item, at: At, a: string, was = 0) => {
  forget(i, at);
  dids.unshift({ i, at, a, b: TEXT[at](i), was });
  const last = [...new Set(dids.map((r) => r.i))].slice(0, 5);
  dids = dids.filter((r) => last.includes(r.i));
};
/** 右の面が、右の面の押しか返事で替わった時。素早い 2 回目を、替わった中身で受けない（UI-WRITE-D1） */
let turned = 0;
/** 右の面を替えた後に呼ぶ。ほかの画面から、右の面の押しか返事で移ってきたときも */
export const turn = () => {
  turned = Date.now();
};
/** 押すと、取り消すかを聞く行。ボタンは値と「›」だけで、押せる範囲は CSS が行の全部へ広げる。
 *  of は、押した所を右の面の click へ渡す。売価なら price、最近の動きなら上から何行目か */
const RowBtn = ({
  of,
  what,
  children,
}: {
  of: "price" | number;
  what: string;
  children: ReactNode;
}) => (
  <button
    type="button"
    className="rowb"
    data-un={of}
    aria-haspopup="dialog"
    aria-label={`${what}を取り消す`}
  >
    <span>{children}</span>
    {NEXT}
  </button>
);

const narrowView = view(); // 絞り込みと、その印
const listView = view();
const paneView = view(); // redraw は右の面を作り直す。patch は打つたびに、大きい数とエラーだけを描く
const footView = view();

// ---- 1 つの数を直す仕事と、ばらす仕事
/** 在庫と廃棄の欄が受ける、いちばん大きい数（UI-WRITE-D7） */
export const MAX_COUNT = 9999;
interface Job {
  ask: string;
  go: string;
  after: string;
  to: (i: Item, v: number) => number;
  ok: (i: Item, v: number) => boolean;
  bad: (v: number) => string;
}
const jobs: Record<string, Job> = {
  loss: {
    ask: "廃棄・破損数",
    go: "在庫から引く",
    after: "引いた後",
    to: (i, v) => R2(have(i) - v),
    ok: (i, v) => v > 0 && v <= (i.range?.[1] ?? have(i)),
    bad: (v) => (v ? "在庫より多い" : "数を打つ"),
  },
  count: {
    ask: "棚で数えた数",
    go: "在庫数を直す",
    after: "直した後",
    to: (_, v) => v,
    ok: (i, v) => v !== have(i) || !!i.range,
    bad: () => "今の数と同じ",
  },
  price: {
    ask: "新しい売価",
    go: "売価を変える",
    after: "新しい売価",
    to: (_, v) => v,
    ok: (i, v) => v > 0 && v !== i.price,
    bad: () => "今と同じか0円",
  },
};
/** 打った数で進めるときだけ、仕事と数 */
function ready() {
  const v = S.job?.v ?? null;
  if (!S.job || v === null) return null;
  const { type } = S.job;
  return jobs[type].ok(S.pick, v) ? { ...jobs[type], ...S.job, v } : null;
}

type Split = NonNullable<State["split"]>;
type Part = Split["to"][number];
const got = (t: Part) => (t.n ?? 0) > 0;
/** 相手が何種類かあるときは、増えた分だけ打つ。空の欄は増やさない */
const splitOk = (s: Split): s is Split & { n: number } =>
  s.n !== null &&
  s.n > 0 &&
  s.n <= have(S.pick) &&
  s.to.some(got) &&
  s.to.every((t) => !t.bad && (t.n ?? 0) < 1e4);
/** 前にばらしたときの割合で、増える数を入れる */
function scale(t: Part, v: number | null) {
  const n = R2((v ?? 0) * (t.per ?? 0));
  t.n = n > 0 && (t.i.unit === "m" || Number.isInteger(n)) ? n : null;
}
/** 前にばらしたときの数を先に入れておく */
function cutstart(i: Item): Split {
  const m = i.moves.find((x) => x.n < 0 && x.ms?.[0][0] === i);
  const n = m && -m.n <= have(i) ? -m.n : 1;
  return {
    n,
    to: partsOf(i).map((x) => {
      const y = m?.ms?.find(([z]) => z === x)?.[1];
      const t: Part = { i: x, n: null };
      if (m && y) {
        t.per = y.n / -m.n;
        scale(t, n);
      }
      return t;
    }),
  };
}
function cutrun(s: Split) {
  const i = S.pick;
  const ms: [Item, Move][] = [];
  const go = (x: Item, n: number) => {
    const m = { w: "今日 ばらした", n, ms };
    ms.push([x, m]);
    moveStock(x, m);
  };
  go(i, -(s.n ?? 0));
  for (const t of s.to.filter(got)) go(t.i, t.n ?? 0);
  S.said = `${i.name}を${s.n}${i.unit}ばらしました。`;
  forget(i, "stock");
  S.split = null;
  S.back = {
    item: i,
    run: () => {
      unmove(ms);
    },
  };
}

// ---- 探す・絞る・並べる
/** 絞り込みの欄と、印の頭に付ける言葉 */
const NARROW = {
  nhouse: "問屋：",
  nmaker: "メーカー：",
  ndept: "部門：",
  nstock: "在庫：",
  nsold: "売れ方：",
  ngone: "",
  ntag: "",
  nsale: "",
  nmin: "",
  nmax: "",
};
const FIELDS = Object.keys(NARROW) as (keyof typeof NARROW)[];
const typedWords = () => plain($("q").value).split(/\s+/).filter(Boolean);
/** 打った番号と全部が同じ商品。絞り込みに関わらず、店の全部から見る */
const read = () => same(noOf($("q").value));
const goneOk = (i: Item, g: string) => g === "all" || !!i.gone === (g === "only");
const orderTo = (i: Item) =>
  houseOf(i.supplier) || (i.supplier ? `${i.supplier}（${DIRECT}）` : "仕入れ先なし");
/** 在庫なし。範囲で出す商品は、多いほうも 0 のときだけ */
const soldOut = (i: Item) => (i.range?.[1] ?? have(i)) <= 0;
function found() {
  return all()
    .filter(finds($("q").value))
    .sort((a, b) => byText(a.group, b.group) || byText(a.size, b.size) || byText(a.color, b.color));
}
/** keep は、絞り込みに合わなくても残す商品 */
export function shown(g = $("ngone").value, keep = new Set<Item>()): Item[] {
  const [house, maker, dept, stock, sold, , tag, sale, min, max] = FIELDS.map((id) =>
    $(id).value.trim(),
  );
  const f = found().filter(
    (i) =>
      keep.has(i) ||
      (goneOk(i, g) &&
        (!house || houseKey(i.supplier) === house) &&
        (!maker || plain(i.supplier).includes(plain(maker))) &&
        (!dept || deptName(i) === dept) &&
        (!stock || (stock === "low" ? few(i) : soldOut(i))) &&
        (!sold || pace(i) === 0) &&
        (!tag || i.tagWait) &&
        (!sale || !!i.sale === (sale === "only")) &&
        (!digits(min) || (i.price ?? 0) >= +digits(min)) &&
        (!digits(max) || (i.price ?? 0) <= +digits(max))),
  );
  const sort = $("gsort").value;
  const less = (a: Item, b: Item) => have(a) - have(b) || pace(b) - pace(a);
  if (sort === "house")
    return f.sort(
      (a, b) =>
        Number(!houseOf(a.supplier)) - Number(!houseOf(b.supplier)) ||
        orderTo(a).localeCompare(orderTo(b), "ja") ||
        less(a, b),
    );
  return sort === "low" ? f.sort(less) : f;
}
const hidden = () => ($("ngone").value ? 0 : shown("only").length);

/** 絞り込みの選択肢。まだ描いていない間は null */
let lists: { house: string[]; dept: string[]; maker: string[] } | null = null;
let chips: { id: string; t: string }[] = [];
let sorted = ""; // 名前の順でないときの、並びの名
const chosen = (id: string) => {
  const s = document.getElementById(id) as HTMLSelectElement;
  return s.options[s.selectedIndex].text;
};
function chip(id: keyof typeof NARROW) {
  const v = $(id).value.trim();
  if (id === "nmin") return `${+digits(v)}円から`;
  if (id === "nmax") return `${+digits(v)}円まで`;
  return id === "nmaker" ? v.replace(/[<&"]/g, "") : chosen(id);
}
export function narrow(): void {
  const one = (v: string[]) => [...new Set(v)].filter(Boolean);
  const [house, dept] = [$("nhouse").value, $("ndept").value];
  lists = {
    house: one(all().map((i) => houseKey(i.supplier))),
    dept: one(all().map(deptName)),
    maker: one(all().map((i) => i.supplier)),
  };
  narrowView.patch();
  $("nhouse").value = lists.house.includes(house) ? house : "";
  $("ndept").value = lists.dept.includes(dept) ? dept : "";
  chips = FIELDS.filter((id) => $(id).value.trim()).map((id) => ({
    id,
    t: `${NARROW[id]}${chip(id)}`,
  }));
  sorted = $("gsort").value === "name" ? "" : chosen("gsort");
  narrowView.redraw();
}
const unfilter = () => {
  for (const id of FIELDS) $(id).value = "";
};
export const wide = (): void => {
  unfilter();
  $("q").value = "";
};
/** 廃番も一覧に出す */
export const showGone = (): void => {
  $("ngone").value = "all";
};
/** 探す言葉を入れ替える */
export const setFind = (v: string): void => {
  $("q").value = v;
};

// ---- 描く
let rows: Item[] = [];
/** 問屋ごとの見出しの件数。絞り込みに合わなくなって残した商品は数えない（UI-WRITE-D8） */
const perHouse = new Map<string, number>();
let folds: Item[][] | null = null; // 色違いをまとめた一覧
let sort = "";
let words: string[] = [];
let goneCount = 0; // 見つからないときに出す、廃番の数
/** 描いてある行の数。何千行も描くと、1 字打つたびに待つ。終わりの近くまで動かすと、続きを足す */
const PART = 200;
let drawn = PART;
function further(e: UIEvent) {
  const { scrollHeight, scrollTop, clientHeight } = e.currentTarget;
  if (scrollHeight - scrollTop - clientHeight > 1000 || drawn >= rows.length) return;
  drawn += PART;
  listView.patch();
}
function glist() {
  narrow();
  const was = rows;
  rows = shown(undefined, stay);
  sort = $("gsort").value;
  words = typedWords();
  goneCount = rows.length ? 0 : hidden();
  perHouse.clear();
  if (sort === "house")
    for (const i of shown()) perHouse.set(orderTo(i), (perHouse.get(orderTo(i)) ?? 0) + 1);
  folds = null;
  if (sort === "fold" && !$("q").value.trim()) {
    const g = new Map<string, Item[]>();
    for (const i of rows) g.set(serKey(i), [...(g.get(serKey(i)) ?? []), i]);
    folds = [...g.values()];
  }
  // 並ぶ商品が同じなら、行を作り直さずに描く。下まで動かした後は何千行も在り、押すたびに待つため。
  // PART までの短い一覧は待たないので、下絵と同じに作り直す（比べる検査は、押した行が外れることも見る）
  if (rows.length > PART && rows.length === was.length && rows.every((i, k) => i === was[k]))
    listView.patch();
  else listView.redraw();
}
let series: Item[] = []; // 選んでいるまとまりの商品
let errs: Partial<Record<string, string>> = {}; // 欄ごとのエラー。ばらす欄は data-cut、ほかは "" で引く
/** 打ちかけの数が在る */
const begun = () => {
  const box = $("gpane").querySelector<HTMLInputElement>("[data-job]");
  return !!S.job && !!box && touched.has(box);
};
/** keep なら、欄と訳を作り直さない。打ちかけの数は、絞り込みを開いても絞り直しても残す。打っていない欄は、今の在庫で開き直す */
function gpane(keep = begun()) {
  if (!keep) {
    errs = {};
    if (S.job) S.job.v = null;
  }
  turned = 0;
  const g = $("ngone").value;
  series = all()
    .filter((i) => serKey(i) === S.ser && goneOk(i, g))
    .sort((a, b) => byText(a.size, b.size) || byText(a.color, b.color));
  recent = null;
  if (keep) paneView.patch();
  else paneView.redraw();
  readMoves();
}
/** 新しい 2 件。lost は読めなかった、null はまだ */
let recent: Happened[] | "lost" | null = null;
const recents = reader();
/** 右の面に出す動きを読む。前の商品と、書く前の返事は出さない（UI-HIST-D7） */
function readMoves() {
  recents.stop();
  const i = S.pick as Item | undefined;
  if (!i || done || S.ser || S.adding || busy()) return;
  const q = { product_codes: [key(i)], group: null, date_from: null, per_page: 2 };
  recents.ask(q, (a) => {
    recent = "why" in a ? "lost" : a.items.map(toRow);
    paneView.patch();
  });
}
/** 画面を離れるとき。読みかけの返事と、直した結果の文を捨てる。直した行の前の値と、打ちかけの数は残る */
export function leave(): void {
  recents.stop();
  S.said = "";
}
/** 数は、打った日の物（SPEC-STK-CNT-D5）。日が替わっていたら、打ってある数を捨て、次に打つ数を今日の物にする */
function nextDay(job: NonNullable<State["job"]>) {
  if (job.type !== "count" || job.date === now()) return false;
  Object.assign(job, { v: null, date: now() });
  return true;
}
/** 右の面で、数や字を打っている */
const busy = () => !!S.job || !!S.split || noteEdit || lowEdit;
/** 下の帯が「全部の値札を替えた」を出している。1 商品の操作を開いている間は、打った値で決められなくても出さない */
const tagging = () =>
  !S.split && !S.job && $("ntag").value === "yet" && !S.nshow && !S.adding && shown().length > 0;
let foot: { hidden: boolean; go: string; will: ReactNode } = { hidden: false, go: "", will: "" };
export function gfoot(): void {
  const { pick } = S;
  // 絞り込みを開いている間は、打った数が見えないので、決めさせない
  const off = S.nshow || !listed();
  const split = off ? null : S.split;
  const r = off ? null : ready();
  if (split) {
    const ok = splitOk(split);
    foot = {
      hidden: !ok,
      go: "この数でばらす",
      will: ok && (
        <>
          <b>{`−${split.n}${pick.unit}`}</b>
          {split.to
            .filter(got)
            .map((t) => `${t.i.name} ＋${t.n}${t.i.unit}`)
            .join("、")}
        </>
      ),
    };
  } else if (r) {
    const price = r.type === "price";
    const d = R2(r.to(pick, r.v) - (price ? (pick.price ?? 0) : have(pick)));
    const unit = price ? "円" : pick.unit === "m" ? "m" : "点";
    foot = {
      hidden: false,
      go: r.go,
      will: (
        <>
          {!(r.type === "count" && pick.range) && (
            <b>{`${d > 0 ? "＋" : "−"}${Math.abs(d)}${unit}`}</b>
          )}
          {pick.name}
        </>
      ),
    };
  } else {
    const n = shown().length;
    const gone = hidden();
    foot = tagging()
      ? {
          hidden: false,
          go: "全部の値札を替えた",
          will: (
            <>
              <b>{n}商品</b>の値札
            </>
          ),
        }
      : {
          hidden: true,
          go: foot.go,
          will: S.said || `${n}商品${gone ? `、ほかに廃番${gone}` : ""}`,
        };
  }
  footView.patch();
}
export const gpaint = (keep?: boolean): void => {
  flush();
  glist();
  gpane(keep);
  gfoot();
  crumbs();
};
/** keep なら、商品が替わらない限り、打ちかけを残す */
export const choose = (i: Item, keep = false): void => {
  done = null;
  if (i !== S.pick) S.back = null;
  if (i !== S.pick || !keep) {
    S.job = S.split = null;
    lowEdit = noteEdit = false;
  }
  S.pick = i;
  S.ser = null;
  S.adding = false;
  gpaint();
};
/** 選んでいない印。S.pick の型には出していない */
const none = undefined as unknown as Item;
/** 打った番号の商品が、店の全部に無い */
const unknown = () => read()?.length === 0;
/** 打った番号の商品のうち、絞り込みで一覧に出ていない物 */
const missed = () => {
  const f = shown();
  return (read() ?? []).filter((i) => !f.includes(i));
};
/** 一覧から選ぶ商品。番号なら、一部だけ合う商品は選ばない。全部が合う商品が 2 つあれば、押すまで選ばない */
function aim(f: Item[]) {
  const m = read();
  if (m) return m.length === 1 && f.includes(m[0]) ? m[0] : none;
  return f.includes(S.pick) ? S.pick : (f.at(0) ?? none);
}
/** keep なら、選んだ商品が一覧に残る限り、そのまま */
function relist(keep: boolean) {
  done = null;
  stay.clear();
  S.ser = null;
  S.said = "";
  drawn = PART;
  const f = shown();
  const i = keep && f.includes(S.pick) ? S.pick : aim(f);
  if (i !== S.pick) choose(i);
  else gpaint();
}
/** 探す字が変わったとき */
export const refind = (): void => {
  relist(false);
};
/** 並べ替え・絞り込みを変えたとき */
const resift = () => {
  relist(true);
};
/** Enter。読んだ番号の商品が絞り込みで外れていれば、絞り込みを外して出す（この if を消せば、外さない形に戻る） */
export function lookUp(): void {
  const m = read();
  const keep = listed() && (!m || m.includes(S.pick)); // 言葉か、番号の全部が合う商品を、もう選んである
  let f = shown();
  if (!keep && m?.some((i) => !f.includes(i))) {
    unfilter();
    if (m.some((i) => i.gone)) showGone();
    S.said = "";
    f = shown();
  }
  S.nshow = false;
  choose(keep ? S.pick : aim(f), true);
  $("q").select(); // 次に読む番号で置き換わる
}
/** 絞り込みで外れた商品を押す。Enter と同じ */
function unhide(i: Item) {
  lookUp();
  if (S.pick !== i) choose(i);
  $("q").focus();
}
const nset = (on: boolean) => {
  S.nshow = on;
  gpaint();
  focusIn(on ? "npane" : "gpane", "h2");
};
/** 探す欄の右の「＋ 新しい商品」 */
export function addNew() {
  done = null;
  S.adding = true;
  S.nshow = false;
  narrow();
  crumbs();
  S.job = S.split = null;
  gpane();
  gfoot();
  focusIn("gpane", "button");
}
/** この画面へ移ってきたとき */
export function arrive(t: HTMLElement): void {
  const low = t.id === "lowall";
  drawn = PART;
  done = null;
  stay.clear();
  wide();
  if (low) $("nstock").value = "low";
  $("gsort").value = low ? "house" : "name";
  S.said = "";
  S.nshow = false;
  if (t.dataset.tags) $("ntag").value = t.dataset.tags;
  const n = t.dataset.name;
  if (n && prod(n)?.gone) showGone();
  const i = n && all().find((x) => x.name === n);
  if (i) choose(i);
  else {
    S.adding = !!t.dataset.add;
    S.job = S.split = null;
    S.ser = null;
    const f = shown();
    if (!f.includes(S.pick)) S.pick = f[0];
    gpaint();
  }
  if (S.adding) focusIn("gpane", "button");
  else $("q").focus();
}

// ---- 探す欄と、絞り込みの印
const STEP: Partial<Record<string, number>> = { ArrowDown: 1, ArrowUp: -1 };
/** 上下の矢印で、一覧に見えている隣の行を選ぶ。色違いをまとめた一覧では、まとまりの行を 1 つと数える。端では、今の行のまま */
function walk(e: KeyboardEvent) {
  const step = STEP[e.key];
  // 右の面に打つ欄が見えている間と、打ちかけの数が絞り込みの裏に残っている間は、動かさない。動くと、その字が消える
  const typing = document.querySelector("#gpane:not([hidden]) input") ?? begun();
  if (!step || e.nativeEvent.isComposing || typing) return false;
  const all = folds ?? rows.map((i) => [i]);
  const k = all.findIndex((v) => (S.ser ? serKey(v[0]) === S.ser : v.includes(S.pick)));
  const to = k + step in all ? k + step : k;
  if (!(to in all)) return false;
  e.preventDefault();
  drawn = Math.max(drawn, to + PART); // 選ぶ行まで描く
  const v = all[to];
  // 移る先が無ければ、その行を見せるだけ。選び直すと、打ちかけのばらす数が消える
  if (to === k) listView.patch();
  else {
    choose(v[0]);
    if (v.length > 1) {
      S.ser = serKey(v[0]);
      gpaint();
    }
  }
  document.querySelector("#list .cur")?.scrollIntoView({ block: "nearest" });
  return true;
}
function findKey(e: KeyboardEvent) {
  if (e.nativeEvent.isComposing) return;
  walk(e);
  if (e.key === "Enter") {
    e.preventDefault();
    lookUp();
  }
}
function Open() {
  narrowView.useKey();
  return (
    <button
      id="nopen"
      type="button"
      aria-pressed={S.nshow}
      aria-controls="npane"
      onClick={() => {
        nset(!S.nshow);
      }}
    >
      絞り込み・並び
    </button>
  );
}
/** 絞り込みをやめる */
function off(ids: string[]) {
  for (const id of ids) $(id).value = "";
  resift();
  $("q").focus();
}
function Chips() {
  const n = narrowView.useKey();
  return (
    <div id="nchips" hidden={n > 0 && !chips.length && !sorted}>
      <Fragment key={n}>
        {chips.map(({ id, t }) => (
          <button
            type="button"
            data-off={id}
            aria-label={`${t}をやめる`}
            onClick={() => {
              off([id]);
            }}
            key={id}
          >
            {t}　×
          </button>
        ))}
        {chips.length > 1 && (
          <button
            type="button"
            className="undo drop"
            data-off="all"
            onClick={() => {
              off(FIELDS);
            }}
          >
            全部やめる
          </button>
        )}
        {sorted && <span>並び：{sorted}</span>}
      </Fragment>
    </div>
  );
}

// ---- 一覧
const PICK = { fontSize: 20 };
function stateTag(i: Item) {
  if (unsent(i)) return "レジにまだ";
  if (i.gone) return "廃番";
  if (coming(i) && (have(i) <= 0 || few(i))) return "仕入れの途中";
  if (soldOut(i)) return <span className="out">在庫なし</span>;
  if (i.sale) return "処分価格";
  return few(i) ? "少ない" : "";
}
/** 備考の字で見つかったときだけ、備考を出す */
const NoteHit = ({ i }: { i: Item }) =>
  i.note &&
  words.some((x) => !plain(`${i.name} ${i.no} ${i.code ?? ""}`).includes(x)) && (
    <small className="hit">備考　{i.note}</small>
  );
function Row({ i, k }: { i: Item; k: number }) {
  const [price, base] = [didOf(i, "price"), didOf(i, "stock")];
  const now1 = (r?: Did) => (r ? " now1" : "");
  const old = (r?: Did) => r && <span className="ex">{r.a}→</span>;
  const byHouse = sort === "house";
  const whole = !on("list"); // 大きさと色に分けるまでは、品名を 3 列に渡して出す
  const flat = whole || byHouse || sort === "low";
  const first = flat || !k || rows[k - 1].group !== i.group;
  const last = flat || rows.at(k + 1)?.group !== i.group;
  const bySize = i.size || !i.color;
  const pick = (t?: ReactNode) => <button className="pick">{t}</button>;
  const unit = <small className="u">{i.unit}</small>;
  const range = whole && i.range; // 列に入らなければ、「〜」の後でだけ折る
  return (
    <>
      {byHouse && (!k || orderTo(rows[k - 1]) !== orderTo(i)) && (
        <tr className="part">
          <td colSpan={6}>{`${orderTo(i)}　${perHouse.get(orderTo(i)) ?? 0}商品`}</td>
          <td className="wide" />
          <td className="wide" />
        </tr>
      )}
      <tr
        data-name={i.name}
        className={`${last ? "end" : ""} ${!done && i === S.pick ? "cur" : ""}`}
      >
        {whole ? (
          <td className="kind" colSpan={3} style={PICK}>
            {pick(i.name)}
          </td>
        ) : (
          <>
            {first && (
              <th
                scope="rowgroup"
                rowSpan={flat ? 1 : rows.filter((x) => x.group === i.group).length}
              >
                {i.group}
                {byHouse && i.code && <small className="hit">{i.code}</small>}
              </th>
            )}
            <td className="kind">{bySize && pick(i.size ? <Words t={i.size} /> : "—")}</td>
            <td style={PICK}>
              {bySize ? i.color : pick(i.color)}
              <NoteHit i={i} />
            </td>
          </>
        )}
        <td className="wide">{i.supplier}</td>
        <td className="wide jan" style={{ fontSize: 16 }}>
          {inst(i.no) ? "—" : i.no}
        </td>
        <td
          className={`num stock${now1(base)}`}
          style={range ? { whiteSpace: "normal" } : undefined}
        >
          {old(base)}
          {range ? (
            <>
              <span className="nw">{`${range[0]}〜`}</span>
              <wbr />
              <span className="nw">
                {range[1]}
                {unit}
              </span>
            </>
          ) : (
            <>
              {stock(i)}
              {unit}
            </>
          )}
        </td>
        <td className={`num${now1(price)}`}>
          {old(price)}
          {`${i.price}円`}
        </td>
        <td className={i.tagWait ? "word" : "word quiet"}>
          {i.tagWait ? mark("値札がまだ") : i.clash ? mark("レジと違う") : stateTag(i)}
        </td>
      </tr>
    </>
  );
}
/** 色違いをまとめた 1 行 */
function Fold({ v }: { v: Item[] }) {
  const i = v[0];
  const one = v.length === 1;
  const low = v.filter(few).length;
  const p = v.map((x) => x.price ?? 0);
  const max = Math.max(...p);
  const tags = v.some((x) => x.tagWait);
  const cur = S.ser ? serKey(i) === S.ser : !done && v.includes(S.pick);
  return (
    <tr
      className={cur ? "end cur" : "end"}
      data-name={one ? i.name : undefined}
      data-ser={one ? undefined : serKey(i)}
    >
      <td className="kind" style={{ fontWeight: 700 }}>
        <button className="pick" style={{ fontWeight: 700 }}>
          {i.group}
        </button>
      </td>
      <td style={PICK}>{i.color || one ? i.size : `${v.length}つ`}</td>
      <td style={PICK}>{one ? i.color : i.color && `${v.length}色`}</td>
      <td className="wide">{i.supplier}</td>
      <td className="wide" />
      <td className="num stock">
        {R2(v.reduce((n, x) => n + have(x), 0))}
        <small className="u">{i.unit}</small>
      </td>
      <td className="num">{`${Math.min(...p) === max ? "" : "〜"}${max}円`}</td>
      <td className={tags ? "word" : "word quiet"}>
        {tags ? mark("値札がまだ") : low > 0 && (one ? "少ない" : `${low}つ少ない`)}
      </td>
    </tr>
  );
}
/** 選んだ商品が、今の一覧に在る。無い間は、右の面から書かせない。同じ名の別の商品だけが一覧に見えていると、取り違えるため（UI-WRITE-D8） */
const listed = () => rows.includes(S.pick);
function listClick(e: MouseEvent) {
  if (dataOf(e)?.seegone) {
    showGone();
    resift();
    return;
  }
  S.nshow = false;
  const { ser } = dataOf(e, "tr") ?? {};
  if (ser) {
    done = null;
    S.ser = ser;
    S.adding = lowEdit = false;
    S.job = S.split = null;
    gpaint();
    focusIn("gpane", "h2");
    return;
  }
  const t = e.target as HTMLElement;
  const tr = t.closest<HTMLElement>("tr[data-name]");
  if (!tr || t.closest("th")) return;
  // 同じ名の商品があるので、名でなく、行の順で引く
  const k = [...$("list").querySelectorAll("tr:not(.part)")].indexOf(tr);
  choose(folds ? folds[k][0] : rows[k]);
  focusIn("gpane", "h2");
}
function Rows() {
  const n = listView.useKey();
  return (
    <List id="list" onClick={listClick}>
      <Fragment key={n}>
        {folds
          ? folds.map((v) => <Fold v={v} key={serKey(v[0])} />)
          : rows.slice(0, drawn).map((i, k) => <Row i={i} k={k} key={k} />)}
        {n > 0 && !folds && !rows.length && (
          <tr>
            <td colSpan={6} style={{ overflowWrap: "anywhere" }}>
              {!all().length
                ? "まだ商品がありません。"
                : missed().length
                  ? "この番号の商品は、絞り込みで外れています。"
                  : unknown()
                    ? "この番号の商品はありません。"
                    : noHit("q", "商品")}
              {goneCount > 0 && (
                <button
                  type="button"
                  className="backl"
                  data-seegone="1"
                  style={{ display: "inline", padding: "0 12px" }}
                >
                  廃番の{goneCount}商品を見る
                </button>
              )}
            </td>
          </tr>
        )}
      </Fragment>
    </List>
  );
}

// ---- 右の面
const Tile = ({ act, icon, children }: { act: string; icon: ReactNode; children: string }) => (
  <button type="button" data-act={act}>
    {icon}
    <span>{children}</span>
  </button>
);
const NEXT = (
  <Svg>
    <path d="M9 5l7 7-7 7" />
  </Svg>
);
const More = ({ act, children }: { act: string; children: string }) => (
  <button type="button" data-act={act}>
    {children}
    {NEXT}
  </button>
);
const Switch = ({ act, on, children }: { act: string; on?: boolean; children: string }) => (
  <button type="button" role="switch" aria-checked={!!on} data-act={act}>
    {children}
    <span className="sw" />
  </button>
);
const Ways = () =>
  on("regist") ? (
    <>
      <H2>商品を登録</H2>
      <div className="ways">
        <button className="big1" data-go="regist">
          <Svg>{ICON.tag}</Svg>
          <span>
            1つずつ登録<small>ふだんはこちら</small>
          </span>
        </button>
        <button className="mid" data-go="bulk">
          <Svg>
            <path d="M3 5h18v14H3zM3 10h18M3 14.5h18M9 5v14" />
          </Svg>
          <span>
            まとめて登録<small>表に打つ、貼り付ける</small>
          </span>
        </button>
        <button className="link to" data-go="file">
          CSVから取り込む
        </button>
      </div>
    </>
  ) : (
    <>
      <H2>商品を登録</H2>
      <p>まだ使えません。作っている途中です。</p>
    </>
  );
const Series = ({ i }: { i: Item }) => (
  <>
    <H2>{serName(i)}</H2>
    <p className="quiet">{`${i.supplier}、${series.length}${i.color ? "色" : "つの大きさ"}`}</p>
    <p className="label">店の在庫の合計</p>
    <p className="big">
      {series.reduce((n, x) => n + have(x), 0)}
      <small>{i.unit}</small>
    </p>
    <div className="mates">
      {series.map((x, k) => (
        <button type="button" data-act="mate" data-name={x.name} key={k}>
          <span>{x.color || x.size}</span>
          <b>{have(x)}</b>
        </button>
      ))}
    </div>
  </>
);
const bare = (t: string) => t.replace(/[^0-9.]+$/, "");
/** 売価を打っている間のほかは、店の在庫。進める数を打つと、前と後の 2 つを出す */
function Big({ i }: { i: Item }) {
  const price = S.job?.type === "price";
  const now = price ? `${i.price}` : stock(i);
  // 範囲の在庫から捨てた後の数は、裏側が決めるまで分からない
  const r = S.job?.type === "loss" && i.range ? null : ready();
  const cut = S.split && splitOk(S.split) ? S.split : null;
  return (
    <p className={price ? "big yen" : "big"}>
      {cut ? (
        <Pair a={now} b={R2(have(i) - cut.n)} before="今の在庫" after="ばらした後" />
      ) : r ? (
        <Pair a={now} b={r.to(i, r.v)} before={price ? "今の売価" : "今の在庫"} after={r.after} />
      ) : (
        now
      )}
      <small>{price ? "円" : i.unit}</small>
    </p>
  );
}
interface CutProps {
  k: number | "n";
  n: number | null;
  i: Item;
  label: string;
  children: string;
}
const Cut = ({ k, n, i, label, children }: CutProps) => {
  const bad = errs[k];
  return (
    <div className="cutrow">
      <Stepper>
        <Field
          {...pickAll}
          cls={useMark(!!bad, "bad")}
          data-cut={k}
          data-u={i.unit}
          data-max={MAX_COUNT}
          inputMode="decimal"
          first={n ?? ""}
          aria-label={label}
        />
      </Stepper>
      {bad && <Err>{bad}</Err>}
      <span>
        {i.unit}
        {children}
      </span>
    </div>
  );
};
const Cuts = ({ i, s }: { i: Item; s: Split }) => (
  <div className="ask cuts">
    <Cut k="n" n={s.n} i={i} label="ばらす数">
      をばらして
    </Cut>
    {s.to.map((t, k) => (
      <Fragment key={t.i.name}>
        <p className="got">
          <span>
            <b>{t.i.name}</b>を
          </span>
        </p>
        <Cut k={k} n={t.n} i={t.i} label={`${t.i.name}の増える数`}>
          増やす
        </Cut>
      </Fragment>
    ))}
    <Btn act="cutedit" cls="undo to">
      増える商品を変える
    </Btn>
    <Btn act="cutstop" cls="undo drop">
      やめる
    </Btn>
  </div>
);
function JobAsk({ i, type }: { i: Item; type: string }) {
  const { ask } = jobs[type];
  const bad = errs[""];
  const cls = useMark(!!bad, "bad");
  return (
    <Ask title={ask}>
      <div>
        {type === "price" ? (
          // label で囲まない。「円」は欄の名ではないので、押しても欄に入らない
          <span>
            <input
              className={cls}
              {...pickAll}
              data-job=""
              data-max={MAX_SELLING_PRICE}
              inputMode="numeric"
              aria-label={ask}
            />{" "}
            円
          </span>
        ) : (
          <Stepper>
            <Field
              {...pickAll}
              cls={cls}
              data-job=""
              data-u={i.unit}
              data-max={MAX_COUNT}
              inputMode="decimal"
              first={type === "count" && !i.range && have(i) >= 0 ? have(i) : ""}
              aria-label={ask}
            />
          </Stepper>
        )}
        {bad && <Err>{bad}</Err>}
      </div>
      <Btn act="stop" cls="undo drop">
        やめる
      </Btn>
    </Ask>
  );
}
const Note = ({ i }: { i: Item }) => (
  <div className="ask">
    <strong style={{ fontSize: 20 }}>備考</strong>
    <Field cls="text" data-note="" first={i.note ?? ""} autoComplete="off" aria-label="備考" />
    <Btn act="noteok" cls="main">
      この備考にする
    </Btn>
    <Btn act="noteno" cls="undo drop">
      やめる
    </Btn>
  </div>
);
function Low({ i }: { i: Item }) {
  const bad = errs[""];
  const n = mates(i).length;
  return (
    <div className="ask">
      <strong style={{ fontSize: 20 }}>在庫がこの数以下で知らせる</strong>
      <Stepper>
        <Field
          {...pickAll}
          cls={useMark(!!bad, "bad")}
          data-lown=""
          inputMode="numeric"
          first={Math.max(0, lowLine(i))}
          aria-label="この数以下で知らせる"
        />
      </Stepper>
      {bad && <Err>{bad}</Err>}
      <Btn act="lowone" cls="main">
        この数で知らせる
      </Btn>
      {n > 1 && <Btn act="lowname" cls="sub2">{`仲間の${n}商品も同じに`}</Btn>}
      <div className="two">
        <Btn act="lowauto" cls="sub2">
          おまかせ
        </Btn>
        <Btn act="lowoff" cls="sub2">
          知らせない
        </Btn>
      </div>
      <p className="quiet" style={{ marginTop: 10 }}>
        おまかせは、この3か月に売れた{pace(i)}
        {i.unit}から見積もります。
      </p>
      <Btn act="lowstop" cls="undo drop">
        やめる
      </Btn>
    </div>
  );
}
/** 最近の動きから取り消せる行。今日の分だけ。描く時と押した時の両方で見る（UI-HIST-D7） */
const own = (e: Happened) => e.date === now() && undoable(e);
/** 新しい 2 件だけを出す。続きは履歴で見る */
function Recent({ i }: { i: Item }) {
  return (
    <>
      <div className="mv">
        <h3>最近の動き</h3>
        <button type="button" className="tlink2 to" data-go="hist" data-name={i.name}>
          在庫の履歴を見る
        </button>
      </div>
      {recent === "lost" ? (
        <p className="quiet">最近の動きを読み込めませんでした</p>
      ) : (
        <dl className="slim mv2">
          {recent?.map((e, k) => {
            const n = e.n === null ? counted(e) : [sign(e.n)];
            // 入らなければ、「（」の前でだけ折る
            const text = n.map((t, x) => (
              <Fragment key={x}>
                {x > 0 && <wbr />}
                <span className="nw">{t}</span>
              </Fragment>
            ));
            return (
              <div key={k}>
                <dt>
                  <span>{dayOf(e)}</span> <span>{e.what}</span>
                </dt>
                <dd className="act">
                  {listed() && own(e) ? (
                    <RowBtn of={k} what={`今日の「${e.what} ${n.join("")}」`}>
                      {text}
                    </RowBtn>
                  ) : (
                    <span>{text}</span>
                  )}
                </dd>
              </div>
            );
          })}
        </dl>
      )}
    </>
  );
}
function regPrice(i: Item) {
  if (!i.reg) return <span className="ng">まだない</span>;
  if (i.reg === i.price) return `${i.reg}円`;
  return unsent(i) ? <span className="ng">{i.reg}円のまま</span> : `${i.reg}円のまま`;
}
/** JAN か店内コードと、品番。履歴の右の面も使う */
export const numbers = (i: Item) =>
  idsOf(i).map(([k, v]): [string, ReactNode] => [
    k,
    k === "品番" ? v : <span className="jan">{v}</span>,
  ]);
function Facts({ i }: { i: Item }) {
  const r = listed() && didOf(i, "price");
  const price = r ? (
    <span className="act">
      <RowBtn of="price" what={`売価の変更（${r.a}から${r.b}）`}>
        {`${bare(r.a)} → ${r.b}`}
      </RowBtn>
    </span>
  ) : (
    `${i.price}円`
  );
  const v: [string, ReactNode][] = [[i.unit === "m" ? "1mの売価" : "売価", price]];
  if (!i.clash && on("link")) v.push(["レジの売価", regPrice(i)]);
  v.push(["原価（税抜）", `${i.cost}円${i.once ? "（今回だけ）" : ""}`]);
  if (i.once) v.push(["元の原価", `${i.once.cost}円`]);
  if (!i.gone && !i.sale && on("list")) v.push(["知らせる数", ruleText(i)]);
  if (coming(i)) v.push(["次の入荷", "仕入れの途中"]);
  if (i.supplier) v.push(["問屋", dealer(i.supplier)]);
  v.push(...numbers(i));
  if (i.note) v.push(["備考", i.note]);
  return <Slim rows={v} />;
}
/** 店主が決めることと、直前の変更の取り消し */
const Asks = ({ i }: { i: Item }) => (
  <>
    {i.tagWait && (
      <div className="ask">
        <strong>
          値札を <span style={{ marginLeft: 6 }}>{mark(`${i.price}円に替える`)}</span>
        </strong>
        <Btn act="tagged" cls="main">
          替えた
        </Btn>
      </div>
    )}
    {onceDue(i) && (
      <Ask title="原価を戻しますか">
        <Btn act="oncego" cls="main">{`元の${i.once?.cost}円に戻す`}</Btn>
        <Btn act="oncekeep" cls="sub2">{`${i.cost}円のままにする`}</Btn>
      </Ask>
    )}
    {i.clash && (
      <Ask title="レジと値段が違う">
        <Btn act="useapp">{`アプリの${i.price}円にする`}</Btn>
        <Btn act="usereg">{`レジの${i.clash}円にする`}</Btn>
      </Ask>
    )}
    {S.back?.item === i && (
      <p className="ask bare">
        <Btn act="back" cls="undo drop">
          今の変更を取り消す
        </Btn>
      </p>
    )}
  </>
);
function Menus({ i }: { i: Item }) {
  const parts = partsOf(i);
  return (
    <>
      <div className="tiles">
        <Tile act="price" icon={<Svg>{ICON.tag}</Svg>}>
          売価を変える
        </Tile>
        <Tile
          act="count"
          icon={
            <Svg>
              <path d="M4 20h4L19 9l-4-4L4 16zM13 7l4 4" />
            </Svg>
          }
        >
          在庫数を直す
        </Tile>
        <Tile
          act="loss"
          icon={
            <Svg>
              <path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v5M14 11v5" />
            </Svg>
          }
        >
          廃棄・破損
        </Tile>
      </div>
      <div className="menu">
        {have(i) > 0 && parts.length > 0 && (
          <More act="cut">{`ばらして${parts.length > 1 ? "別の商品" : parts[0].name}にする`}</More>
        )}
        {on("regist") && <More act="edit">登録の内容を直す</More>}
        {on("goodsEdit") && !i.gone && !i.sale && <More act="lowedit">知らせる数を変える</More>}
        {on("goodsEdit") && <More act="noteedit">{i.note ? "備考を直す" : "備考を書く"}</More>}
      </div>
      <div className="menu">
        {on("goodsEdit") && (
          <Switch act="sale" on={i.sale}>
            処分価格
          </Switch>
        )}
        <Switch act="gone" on={i.gone}>
          廃番
        </Switch>
      </div>
    </>
  );
}
function Work({ i }: { i: Item }) {
  if (S.split) return <Cuts i={i} s={S.split} />;
  if (S.job) return <JobAsk i={i} type={S.job.type} />;
  if (noteEdit) return <Note i={i} />;
  if (lowEdit) return <Low i={i} />;
  return (
    <>
      <Facts i={i} />
      {listed() && (
        <>
          <Asks i={i} />
          <Menus i={i} />
        </>
      )}
      <Recent i={i} />
    </>
  );
}
const One = ({ i }: { i: Item }) => (
  <>
    <H2>
      {i.name}
      {i.gone && <span className="gone">廃番</span>}
      {i.sale && <span className="gone">処分価格</span>}
    </H2>
    {i.supplier && <p className="quiet">{i.supplier}</p>}
    <p className="label">{S.job?.type === "price" ? "売価" : "店の在庫"}</p>
    <Big i={i} />
    {errs.act && <Err>{errs.act}</Err>}
    <Work i={i} />
  </>
);
function Body() {
  const n = paneView.useKey();
  const i = S.pick as Item | undefined;
  if (!n) return null;
  if (done)
    return (
      <Fragment key={n}>
        <H2>{`${done.res.rows.length}商品の値札を替えました`}</H2>
        {done.sent && <p className="label">{done.sent}</p>}
        <Table {...done.res} />
      </Fragment>
    );
  if (S.ser && !S.adding) return <Series i={series[0]} key={n} />;
  if (S.adding || !all().length) return <Ways key={n} />; // 使い始めの日は、商品が 1 つも無い
  if (i) return <One i={i} key={n} />;
  const out = missed();
  if (out.length)
    return (
      <Fragment key={n}>
        <H2>絞り込みで外れています</H2>
        {out.map((i, k) => (
          <button type="button" className="pick2 miss" data-act="unhide" data-k={k} key={k}>
            <span>
              {i.name}
              {i.gone && <span className="gone">廃番</span>}
            </span>
            <b>{yenOr(i.price)}</b>
          </button>
        ))}
      </Fragment>
    );
  if (unknown()) return <Missing id="q" title="この番号の商品は、登録されていません" key={n} />;
  return rows.length ? null : <Missing id="q" title="合う商品はありません" key={n} />;
}

// ---- 右の面の操作
function err(box: HTMLInputElement, text: string) {
  errs[box.dataset.cut ?? ""] = text;
  paneView.patch();
  if (text) box.focus(); // 打っている途中なら、もう居るので選び直さない
}
/** ばらす数を変えると、まだ直していない数は同じ割合で動く */
function cutTyped(box: HTMLInputElement, s: Split) {
  const k = box.dataset.cut;
  const { n, why } = typedIn(box);
  const v = why ? null : n;
  if (k === "n") {
    s.n = v;
    s.to.forEach((t, at) => {
      if (!t.per) return;
      scale(t, v);
      const to = $("gpane").querySelector<HTMLInputElement>(`[data-cut="${at}"]`);
      if (to) to.value = String(t.n ?? "");
    });
  } else {
    const t = s.to[Number(k)];
    t.n = v;
    delete t.per;
    t.bad = !!why;
  }
  err(box, k === "n" && (v ?? 0) > have(S.pick) ? "在庫より多い" : why);
  gfoot();
}
function typed(box: HTMLInputElement) {
  const { job, split } = S;
  if (split) cutTyped(box, split);
  else if (job) {
    nextDay(job);
    const { n, whole, why } = typedIn(box);
    Object.assign(job, { v: why ? null : n, whole });
    err(box, why || (job.v !== null && !ready() ? jobs[job.type].bad(job.v) : ""));
    gfoot();
  } else err(box, "");
}
function paneKey(e: KeyboardEvent) {
  const box = e.target as HTMLInputElement;
  // 行を押した後は、題に焦点が在る。描き直すと焦点が外れるので、続けて押せるよう戻す
  if (box.tagName === "H2" && !S.adding && !done && walk(e)) focusIn("gpane", "h2");
  if (e.key !== "Enter" || e.nativeEvent.isComposing || box.tagName !== "INPUT") return;
  e.preventDefault();
  const empty = () =>
    [...$("gpane").querySelectorAll<HTMLInputElement>("[data-cut]")].find((b) => !b.value);
  if (S.split && splitOk(S.split)) $("ggo").focus();
  else if (S.split) into(empty() ?? box);
  else if (noteEdit && !S.job) focusIn("gpane", "[data-act=noteok]");
  else if (lowEdit && !S.job) focusIn("gpane", "[data-act=lowone]");
  else if (ready()) $("ggo").focus();
  else if (S.job?.v === null && !box.value.trim()) err(box, "数を打つ");
}
// ---- 書いて、直した行に前の値を残す（D-217）
/** 送って、裏側の値に替える。keep は、書けた後に、前の値を残すか消す。look は、返事を失った時に、書けたかを見る */
function write(
  i: Item,
  ask: () => Promise<Reply<Wrote<unknown>>>,
  said: () => string,
  keep?: () => void,
  look?: () => Promise<Reply<Wrote<unknown> | null>>,
) {
  send<Wrote<unknown>>({
    ...{ what: i.name, ask, look },
    done: ({ now }) => {
      saveItem(i, now);
      keep?.();
      S.job = S.back = done = null;
      stay.add(i);
      S.said = `${said()}${i.range ? "棚の数を「在庫数を直す」で打ってください。" : ""}`;
      shownAgain();
    },
    refused: refusedFor(i),
  });
}
/** 断られた時。取り消す前に在庫を読んで断られた時も同じ */
const refusedFor = (i: Item) => (why: string) => {
  const mine = !!S.job;
  if (S.job && !nextDay(S.job)) {
    shownAgain(why, true);
    return;
  }
  // もう取り消してあるときも断られる。今の値にすれば、前の値も、動きの行も消える。
  // 日が替わって数を断られた時も読む。返事を失った前の日の数が、書けていることがある
  send<Partial<Item>>({
    read: true,
    ask: () => askNow(i),
    done: (now) => {
      saveItem(i, now);
      stay.add(i); // 読み直した値が絞り込みに合わなくても、続けて直せる（UI-WRITE-D8）
      S.said = "";
      shownAgain(why, mine);
    },
    refused: () => undefined,
  });
};
/** 返事の後は、書けても、断られても（why が訳）、ここで描き直す。mine は、打った数を断られたとき。打った字を残す */
function shownAgain(why = "", mine = false) {
  delete errs.act;
  gpaint(mine);
  paint();
  if (why) {
    errs[mine ? "" : "act"] = why;
    paneView.patch();
  }
  if (mine) into($("gpane").querySelector("input"));
  else focusIn("gpane", "h2");
  turned = Date.now();
}
const setPrice = (i: Item, price: number) => {
  const [a, was] = [TEXT.price(i), i.price ?? 0];
  write(
    i,
    () => askPrice(i, price),
    () => `${nameOf(i)}を${i.price}円にしました。${i.tagWait ? "値札がまだです。" : ""}`,
    () => {
      note(i, "price", a, was);
    },
  );
};
const setGone = (i: Item, gone = !i.gone) => {
  write(
    i,
    () => askGone(i, gone),
    () => (i.gone ? `${nameOf(i)}を廃番にしました。` : `${nameOf(i)}の廃番をやめました。`),
  );
};
/** 廃棄か、数え直し */
const setStock = (i: Item, loss: boolean, whole: number, date: string) => {
  const a = TEXT.stock(i);
  write(
    i,
    loss ? askLoss(i, { whole }) : askCount(i, whole, date),
    () => `${nameOf(i)}は、${TEXT.stock(i)}になりました。`,
    () => {
      note(i, "stock", a);
    },
  );
};
const unprice = (i: Item, r: Did) => {
  write(
    i,
    () => askPrice(i, r.was),
    () => `${nameOf(i)}を${i.price}円に戻しました。`,
    () => {
      forget(i, "price");
    },
  );
};
/** 日が替わっていれば、裏側へ送らずに断る。取り消す前の読取りも、「もう一度保存」も、送るたびに見る（UI-HIST-D7） */
const sameDay =
  <T,>(e: Happened, ask: () => Promise<Reply<T>>) =>
  (): Promise<Reply<T>> =>
    own(e)
      ? ask()
      : Promise.resolve(
          refuse(
            "日付が変わったため、取り消しませんでした。「在庫の履歴を見る」から取り消してください。",
          ),
        );
/** 前の数を書くのでなく、その行の記録を取り消す */
const unrecord = (i: Item, e: Happened) => {
  const id = e.record ?? 0;
  const loss = e.group === "disposed";
  write(
    i,
    sameDay<Wrote<unknown>>(e, () => (loss ? askUnloss(i, id) : askUncount(i, id))),
    () => `${nameOf(i)}の記録を取り消しました。今の在庫は${TEXT.stock(i)}です。`,
    () => {
      forget(i, "stock");
    },
    loss ? unlossJob(i, id).look : () => lookUncount(i, id, e.date),
  );
};
/** 取り消せる行を押した。何がどう戻るかを見せて聞く（UI-WRITE-D12）。相手は、押した時の行で決める */
function askRow(un: string, b: HTMLElement) {
  const i = S.pick;
  if (un === "price") {
    const r = didOf(i, "price");
    if (!r) return;
    ask(b, {
      title: UNDO.repriced,
      rows: [
        [UNDO.item, nameOf(i)],
        [UNDO.what, UNDO.change(bare(r.a), r.b)],
        [UNDO.price, r.b, r.a],
      ],
      go: () => {
        unprice(i, r);
      },
    });
  } else if (Array.isArray(recent)) {
    const e = recent[+un];
    const go = () => {
      unrecord(i, e);
    };
    askRecord(
      b,
      e,
      go,
      refusedFor(i),
      sameDay(e, () => askAfter(e)),
    );
  }
}
/** 打った数で知らせる。数が使えなければ、欄の下に出して false */
function saveLow(who: Item[], name: string): boolean {
  const box = $("gpane").querySelector<HTMLInputElement>("[data-lown]");
  if (!box) return false;
  const v = digits(box.value);
  if (!v || v.length > 4) {
    err(box, v ? "数が大きすぎる" : "数を打つ");
    return false;
  }
  for (const x of who) saveItem(x, { limit: +v });
  S.said = `${name}は、${+v}${S.pick.unit}以下で知らせます。`;
  return true;
}
/** 押した後に、右の面を描き直すだけの操作 */
const ACTS: Partial<Record<string, (i: Item) => void>> = {
  cut: (i) => {
    S.split = cutstart(i);
    S.job = null;
  },
  cutstop: () => {
    S.split = null;
  },
  lowedit: () => {
    lowEdit = true;
  },
  lowauto: (i) => {
    saveItem(i, { limit: "pace" });
    S.said = `${i.name}は、売れ方から見積もって知らせます。`;
  },
  lowoff: (i) => {
    saveItem(i, { limit: null });
    S.said = `${i.name}は、知らせません。`;
  },
  sale: (i) => {
    saveItem(i, { sale: !i.sale });
    S.said = i.sale ? `${i.name}を処分価格にしました。` : `${i.name}の処分価格をやめました。`;
  },
  noteedit: () => {
    noteEdit = true;
  },
  noteno: () => {
    noteEdit = false;
  },
  noteok: (i) => {
    const box = $("gpane").querySelector<HTMLInputElement>("[data-note]");
    saveItem(i, { note: box?.value.trim() });
    noteEdit = false;
    S.said = "備考を直しました。";
  },
  stop: () => {
    S.job = null;
  },
  tagged: (i) => {
    saveItem(i, { tagWait: false });
    S.said = `${i.name}の値札を替えました。${sentText([i], i)}`;
    forget(i, "price");
  },
  oncego: (i) => {
    const was = onceReset(i);
    S.back = {
      item: i,
      run: () => {
        saveItem(i, was);
      },
    };
    S.said = `${i.name}の原価を${i.cost}円に戻しました。`;
  },
  oncekeep: (i) => {
    saveItem(i, { once: null });
    S.said = `${i.name}の原価は、${i.cost}円のままです。`;
  },
  useapp: (i) => {
    settleClash(i, false);
    S.said = sentText([i], i);
  },
  usereg: (i) => {
    settleClash(i, true);
    S.said = `${i.name}を${i.price}円にしました。`;
  },
  back: () => {
    S.back?.run();
    S.back = null;
    S.said = "取り消しました。";
  },
};
function press(act: string) {
  const i = S.pick;
  if (act === "gone") {
    setGone(i);
    return;
  }
  if (act === "cutedit") {
    S.split = null;
    openEdit(i);
    S.rparton = true;
    rpaint();
    focusIn("rpane", "[data-pf]");
    return;
  }
  if (act === "edit") {
    openEdit(i);
    return;
  }
  if (act === "lowone" && !saveLow([i], i.name)) return;
  if (act === "lowname" && !saveLow(mates(i), serName(i))) return;
  if (act in jobs) S.job = { type: act, v: null, whole: 0, date: now() };
  ACTS[act]?.(i);
  if (act.startsWith("low") && act !== "lowedit") lowEdit = false;
  gpaint();
  paint();
  const field = "[data-job], [data-note], [data-cut]";
  if (act === "sale" && i.sale && listed()) focusIn("gpane", "[data-act=price]");
  else focusIn("gpane", $("gpane").querySelector(field) ? field : "h2");
}
/** 絞り込んだ商品の値札を、まとめて替えたとき */
export function tagWin(): Win | null {
  if (!tagging()) return null;
  const v = shown();
  return {
    list: v.map((i) => ({ who: i, no: i.no, was: { price: i.reg }, to: { price: i.price } })),
    title: "この値札を、全部替えましたか",
    go: "全部替えた",
    sums: [["商品", `${v.length}商品`]],
    told: allReach(v, { tagWait: false })
      ? `レジの売価も、${reg.ok ? "" : "つながると"}新しい値札と同じになります。`
      : "",
    heads: [
      ["商品"],
      ["店の在庫", 100, "num"],
      ["今のレジ", 122, "num was"],
      ["新しい値札", 122, "num"],
      ["新しいレジ", 122, "num aft"],
    ],
    rows: v.map((i) => ({
      who: i,
      no: i.no,
      name: i.name,
      c: [
        [have(i), i.unit],
        yenOr(i.reg),
        yenOr(i.price),
        yenOr(sends(i, { tagWait: false }) ? i.price : i.reg),
      ],
    })),
  };
}
/** 下の帯のボタン */
function go() {
  const i = S.pick;
  const r = ready();
  if (S.split) cutrun(S.split);
  else if (r) {
    if (r.type === "price") setPrice(i, r.v);
    else setStock(i, r.type === "loss", r.whole, r.date);
    return;
  } else {
    const w = tagWin();
    if (!w) return;
    const res = kept(w, "今のレジ", "新しい値札", "新しいレジ");
    const v = shown();
    for (const x of v) saveItem(x, { tagWait: false });
    const sent = sentText(v); // 描き直すと、レジへ送ってしまう
    $("ntag").value = "";
    resift();
    done = { res, sent };
    gpaint();
    summary();
    focusIn("gpane", "h2");
    return;
  }
  gpaint();
  paint();
  focusIn("gpane", "h2");
}
/** 絞り込みを開くと隠れる。中身は children で受け、絞り込みを描いても描き直さない */
function Detail({ children }: { children: ReactNode }) {
  narrowView.useKey();
  return (
    <Pane
      id="gpane"
      aria-label="選んでいる商品"
      hidden={S.nshow}
      onInput={(e) => {
        typed(e.target as HTMLInputElement);
      }}
      onKeyDown={paneKey}
      onClick={(e) => {
        if (soon(e, turned)) return;
        const { act, un, k } = dataOf(e) ?? {};
        if (un) {
          askRow(un, e.target as HTMLElement); // 面は、まだ替わらない
          return;
        }
        if (act === "unhide") unhide(missed()[Number(k)]);
        else if (act === "mate") {
          const v = [...$("gpane").querySelectorAll("[data-act=mate]")];
          choose(series[v.indexOf((e.target as HTMLElement).closest("button") as Element)]);
          focusIn("gpane", "h2");
        } else if (act) press(act);
        else return;
        turned = Date.now();
      }}
    >
      {children}
    </Pane>
  );
}

// ---- 絞り込みの面
const useOn = (id: string) => {
  narrowView.useKey();
  return useMark(
    chips.some((x) => x.id === id),
    "on",
  );
};
const onNarrow = heard(resift);
const Sel = ({
  id,
  label,
  off,
  children,
}: {
  id: string;
  label: string;
  /** まだ絞れない欄。値を読む所があるので、隠すだけにする */
  off?: boolean;
  children: ReactNode;
}) => (
  <label hidden={off}>
    {label}
    <select id={id} className={useOn(id)} ref={onNarrow}>
      {children}
    </select>
  </label>
);
/** 選択肢が、今ある商品で決まる欄 */
function Names({ id, label, of }: { id: string; label: string; of: "house" | "dept" }) {
  narrowView.useKey();
  return (
    <Sel id={id} label={label}>
      {lists && <option value="">すべて</option>}
      {lists?.[of].map((n) => (
        <option key={n} value={n}>
          {of === "dept" ? n : n === "-" ? DIRECT : n.slice(1)}
        </option>
      ))}
    </Sel>
  );
}
const Typed = ({
  id,
  label,
  ...props
}: { id: string; label: string } & InputHTMLAttributes<HTMLInputElement>) => (
  <label>
    {label}
    <input {...props} id={id} className={useOn(id)} autoComplete="off" onInput={resift} />
  </label>
);
function Makers() {
  narrowView.useKey();
  return (
    <datalist id="nmakers">
      {lists?.maker.map((n) => (
        <option value={n} key={n} />
      ))}
    </datalist>
  );
}
function Narrow({ children }: { children: ReactNode }) {
  narrowView.useKey();
  return (
    <Pane id="npane" aria-label="絞り込みと並び" hidden={!S.nshow}>
      {children}
    </Pane>
  );
}
function Foot() {
  footView.useKey();
  return (
    <footer>
      <p id="gwill">{foot.will}</p>
      <button id="ggo" hidden={foot.hidden} onClick={go}>
        {foot.go}
      </button>
    </footer>
  );
}
/** 大きさと色に分けるまでの幅。在庫は「1998.75m」（127px）と、折った「100.25〜」（113px）、状態は「仕入れの途中」（132px）が入り、残りが品名。状態の言葉の全部は widths.mjs が見る */
const room = (width: number) => (on("list") ? undefined : { width });
export const Goods = () => (
  <main id="goods" className="split" hidden>
    <div className="left">
      <div className="find">
        <SearchBox
          id="q"
          autoComplete="off"
          placeholder={`名前、色、番号${on("list") ? "、備考" : ""}で探す`}
          aria-label="商品を探す"
          onInput={refind}
          onKeyDown={findKey}
        />
        <Open />
        <Add
          id="more"
          when={(at) => at.go === "goods" && !S.adding && on("regist")}
          onClick={addNew}
        >
          ＋ 新しい商品
        </Add>
        <Chips />
      </div>
      <div className="sheet" onScroll={further}>
        <table>
          <colgroup>
            {on("list") ? (
              <>
                <col className="g1" />
                <col className="g2" />
                <col className="g5" />
              </>
            ) : (
              <col span={3} />
            )}
            <col className="g6 wide" />
            <col className="g7 wide" />
            <col className="g3" style={room(140)} />
            <col className="g4" />
            <col style={room(132)} />
          </colgroup>
          <thead>
            <tr>
              <th colSpan={on("list") ? undefined : 3}>商品</th>
              {on("list") && <th className="kind">大きさ</th>}
              {on("list") && <th>色・柄</th>}
              <th className="wide">メーカー</th>
              <th className="wide">JAN</th>
              <th className="num">店の在庫</th>
              <th className="num">売価</th>
              <th className="word quiet">状態</th>
            </tr>
          </thead>
          <Rows />
        </table>
      </div>
    </div>
    <Detail>
      <Body />
    </Detail>
    <Narrow>
      <H2>絞り込みと並び</H2>
      <Names id="nhouse" label="問屋" of="house" />
      <Typed id="nmaker" label="メーカー" list="nmakers" placeholder="名前を打つ" />
      <Makers />
      <Names id="ndept" label="部門" of="dept" />
      <Sel id="nstock" label="在庫">
        <option value="">すべて</option>
        {on("sales") && <option value="low">少ない</option>}
        <option value="zero">0</option>
      </Sel>
      <div className="duo">
        <Typed id="nmin" label="売価" inputMode="numeric" placeholder="いくらから" />
        <Typed
          id="nmax"
          label="　"
          inputMode="numeric"
          placeholder="いくらまで"
          aria-label="売価、いくらまで"
        />
      </div>
      <Sel id="nsold" label="売れ方" off={!on("sales")}>
        <option value="">すべて</option>
        <option value="no">3か月売れていない</option>
      </Sel>
      <Sel id="ngone" label="廃番">
        <option value="">廃番は出さない</option>
        <option value="all">廃番も出す</option>
        <option value="only">廃番だけ</option>
      </Sel>
      <Sel id="nsale" label="処分価格" off={!on("list")}>
        <option value="">すべて</option>
        <option value="only">処分価格だけ</option>
        <option value="no">処分価格は出さない</option>
      </Sel>
      <Sel id="ntag" label="値札" off={!on("list")}>
        <option value="">すべて</option>
        <option value="yet">値札がまだ</option>
      </Sel>
      <div className="sort">
        <Sel id="gsort" label="並び">
          <option value="name">名前の順</option>
          <option value="low">在庫が少ない順</option>
          <option value="house">問屋ごと</option>
          {on("list") && <option value="fold">色違いをまとめる</option>}
        </Sel>
      </div>
      <div className="ask">
        <button
          type="button"
          id="nclose"
          className="main"
          onClick={() => {
            nset(false);
            turned = Date.now();
          }}
        >
          閉じる
        </button>
      </div>
    </Narrow>
    <Foot />
  </main>
);

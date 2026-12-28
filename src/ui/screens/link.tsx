// レジの商品と合わせる（#link）。名前も JAN も同じなら自動で結び、違うものと、売価の食い違いだけを聞く
import { Fragment, type ReactNode } from "react";
import { kept, type Kept, type Win } from "../confirm";
import { all, clashes, saveItem } from "../data/goods";
import { matched, priceStop, sends, sentText, settleClash } from "../data/price";
import { findLinks, saveLink } from "../data/reprice";
import type { Item, Link as Pair } from "../data/types";
import { Ask, Btn, H2, List, Pane, Slim, Table, Told, Undo, dataOf, mark, view } from "../parts";
import { NAV, focusIn, yen, yenOr } from "../shared";
import { S } from "../state";
import { summary } from "./home";
import { prefill, rclear, rpaint } from "./regist";
import { goTo } from "./shell";

S.links = [];
S.lpick = 0;
S.lback = null;
let said = "";
/** 全部合わせた直後だけ、右に出す結果 */
let did: { res: Kept; sent: string } | null = null;
const linkView = view();

export function makeLinks() {
  S.links = findLinks();
  said = all().length
    ? `${all().length - S.links.filter((x) => x.i).length}商品は、名前とJANが同じなので結びました。`
    : "";
}
/** 1 行。x が無ければ、売価の食い違いだけの商品 */
type Row = { x: Pair; i: Item | null } | { x?: undefined; i: Item };
const ldone = (x: Pair) => x.done || (!x.i && all().some((i) => i.no === x.q.no) ? "登録した" : "");
export const lrows = (): Row[] => [
  ...S.links.map((x) => ({ x, i: x.i })),
  ...clashes().map((i) => ({ i })),
];
const isOpen = (y: Row) => !y.x || !ldone(y.x);
export const lrest = () => lrows().filter(isOpen).length;
export function lpaint() {
  if (S.lpick >= lrows().length) S.lpick = 0;
  linkView.redraw();
}
const show = () => {
  lpaint();
  focusIn("lpane", "h2");
};
const next = () => {
  const k = lrows().findIndex(isOpen);
  if (k >= 0) S.lpick = k;
  summary();
  show();
};

/** この画面へ移ってきたとき */
export const arrive: (t: HTMLElement) => void = () => {
  S.lpick = 0;
  S.lback = did = null;
  next();
};

function Now() {
  const k = linkView.useKey();
  const n = lrest();
  return (
    <p className="now" id="lnow" role="status">
      {k > 0 &&
        (n ? (
          <Fragment key={k}>
            決める商品が<em>{n}</em>つあります。
          </Fragment>
        ) : (
          matched() && "全部合いました。"
        ))}
    </p>
  );
}
function Rows() {
  const n = linkView.useKey();
  const v = n ? lrows() : [];
  return (
    <List
      id="llist"
      onClick={(e) => {
        const k = dataOf(e, "tr")?.k;
        if (k === undefined) return;
        S.lpick = +k;
        said = "";
        S.lback = did = null;
        show();
      }}
    >
      <Fragment key={n}>
        {v.map(({ x, i }, k) => (
          <tr data-k={k} className={!did && k === S.lpick ? "end cur" : "end"} key={k}>
            <td style={{ paddingLeft: 10 }}>
              <button className="pick">{x ? x.q.name : i.name}</button>
            </td>
            <td>{i ? i.name : "—"}</td>
            <td className="num">{yen(x ? x.q.price : (i.clash ?? 0))}</td>
            <td className="num">{i ? yen(i.price ?? 0) : "—"}</td>
            <td className={x && ldone(x) ? "word quiet" : "word"}>
              {x ? ldone(x) || mark(i ? "同じ商品ですか" : "店にまだ") : mark("値段が違う")}
            </td>
          </tr>
        ))}
        {n > 0 && !v.length && (
          <tr>
            <td colSpan={5}>合わせる商品はありません。</td>
          </tr>
        )}
      </Fragment>
    </List>
  );
}
function Versus({ x: { q, i } }: { x: Pair }) {
  const row = (t: string, a: ReactNode, b: ReactNode, cls = "") => (
    <tr className={b !== undefined && a !== b ? "diff" : ""}>
      <th scope="row">{t}</th>
      <td className={cls}>{a}</td>
      {i && <td className={cls}>{b}</td>}
    </tr>
  );
  return (
    <table className="vs">
      <colgroup>
        <col />
        <col />
        {i && <col />}
      </colgroup>
      <thead>
        <tr>
          <th />
          <th>レジ</th>
          {i && <th>店の商品</th>}
        </tr>
      </thead>
      <tbody>
        {row("商品名", q.name, i?.name)}
        {row("売価", yen(q.price), i && yen(i.price ?? 0))}
        {row("JAN", q.no, i?.no, "jan")}
      </tbody>
    </table>
  );
}
function One({ y }: { y: Row | undefined }) {
  if (did)
    return (
      <>
        <H2>アプリの売価を選びました</H2>
        {did.sent && <p className="label">{did.sent}</p>}
        <div className="ask">
          {lrest() ? (
            <Btn act="lnext" cls="main">
              次の商品へ
            </Btn>
          ) : (
            <Btn act="lend" cls="main">
              ホームへ
            </Btn>
          )}
          <Btn act="lundo" cls="undo drop">
            取り消す
          </Btn>
        </div>
        <Table {...did.res} />
      </>
    );
  if (!y)
    return (
      <>
        <H2>{matched() ? "全部合いました" : "合わせる商品はありません"}</H2>
        <div className="ask">
          <Btn act="lend" cls="main">
            ホームへ
          </Btn>
        </div>
      </>
    );
  const { x, i } = y;
  if (!x)
    return (
      <>
        <H2>{i.name}</H2>
        <Slim
          rows={[
            ["アプリの売価", `${i.price}円`],
            ["レジの売価", `${i.clash}円`],
          ]}
        />
        <Ask title="値段が違う">
          <Btn act="useapp">{`アプリの${i.price}円にする`}</Btn>
          <Btn act="usereg">{`レジの${i.clash}円にする`}</Btn>
        </Ask>
      </>
    );
  const done = ldone(x);
  return (
    <>
      <H2>{x.q.name}</H2>
      <Versus x={x} />
      {done ? (
        <Told text={`${done}商品です。`}>{x.done && <Undo act="lredo" />}</Told>
      ) : i ? (
        <Ask title="同じ商品ですか">
          <Btn act="lsame">同じ商品</Btn>
          <Btn act="lother">別の商品</Btn>
        </Ask>
      ) : (
        <Ask title="店にまだない商品です">
          <Btn act="lreg">店の商品として登録</Btn>
          <Btn act="lskip">レジだけに置く</Btn>
        </Ask>
      )}
    </>
  );
}
/** 1 つ決める。次へ進まずに同じ商品を見せるときは false */
function decide(act: string, { x, i }: Row): boolean {
  if (!x) {
    settleClash(i, act === "usereg");
    said = act === "usereg" ? `${i.name}を${i.price}円にしました。` : sentText([i], i);
    return true;
  }
  const { q } = x;
  if (act === "lsame") {
    saveLink(x, { done: "結んだ" });
    if (i && q.price !== i.price) saveItem(i, { clash: q.price, reg: q.price });
  } // 結ぶだけでは、どちらの値段も変えない
  if (act === "lskip") saveLink(x, { done: "レジだけの" });
  if (act === "lother") {
    saveLink(x, { was: i, i: null });
    return false;
  }
  if (act === "lredo") {
    if (i?.clash) saveItem(i, { clash: null });
    saveLink(x, { done: "", i: i ?? x.was ?? null });
    return false;
  }
  return true;
}
function press(act: string | undefined) {
  if (!act) return;
  if (act === "lundo") S.lback?.();
  said = "";
  S.lback = did = null;
  if (act === "lundo" || act === "lnext") {
    next();
    return;
  }
  if (act === "lend") {
    goTo(NAV("home"), "nav");
    return;
  }
  const y = lrows()[S.lpick];
  if (act === "lreg" && y.x) {
    const b = document.createElement("button");
    b.dataset.go = "regist";
    rclear(false);
    goTo(b, "in");
    prefill({ rjan: y.x.q.no, rname: y.x.q.name, rprice: y.x.q.price });
    rpaint();
    return;
  }
  if (decide(act, y)) next();
  else show();
}
function Detail() {
  const n = linkView.useKey();
  return (
    <Pane
      id="lpane"
      aria-label="選んでいる商品"
      onClick={(e) => {
        press(dataOf(e)?.act);
      }}
    >
      {n > 0 && <One y={lrows().at(S.lpick)} key={n} />}
    </Pane>
  );
}
export function regWin(): Win {
  const v = clashes();
  const next = (i: Item) => (sends(i, { clash: null }) ? i.price : i.clash);
  return {
    list: v.map((i) => ({
      who: i,
      no: i.no,
      was: { price: i.clash },
      to: { price: i.price, reg: next(i) },
    })),
    title: "レジの売価を、アプリに合わせますか",
    go: "これで合わせる",
    sums: [["商品", `${v.length}商品`]],
    heads: [
      ["商品"],
      ["今のレジ", 122, "num was"],
      ["アプリの売価", 122, "num"],
      ["新しいレジ", 122, "num aft"],
    ],
    rows: v.map((i) => ({
      who: i,
      no: i.no,
      name: i.name,
      stop: priceStop(i.clash, i.price, i.cost),
      c: [yenOr(i.clash), yenOr(i.price), yenOr(next(i))],
    })),
  };
}
function allToApp() {
  const v = clashes().map((i) => ({ i, was: i.clash }));
  const res = kept(regWin(), "今のレジ", "アプリの売価", "新しいレジ");
  for (const { i } of v) settleClash(i, false);
  S.lback = () => {
    for (const { i, was } of v) saveItem(i, { clash: was, reg: was });
  };
  const n = v.filter(({ i }) => sends(i)).length;
  did = { res, sent: n ? `レジの${n}商品が変わりました。` : sentText(v.map(({ i }) => i)) };
  said = "";
  next();
}
function Foot() {
  const n = linkView.useKey();
  const c = clashes().length;
  return (
    <footer>
      <p id="lwill">{n > 0 && (said || (c > 3 ? `値段が違う商品が${c}つあります。` : ""))}</p>
      <button id="lgo" hidden={n > 0 && c < 4} onClick={allToApp}>
        全部アプリの売価にする
      </button>
    </footer>
  );
}
export const Link = () => (
  <main id="link" className="split" hidden>
    <div className="left">
      <header>
        <Now />
      </header>
      <div className="sheet">
        <table>
          <colgroup>
            <col />
            <col />
            <col className="h1" />
            <col className="h1" />
            <col className="h2" />
          </colgroup>
          <thead>
            <tr>
              <th>レジの商品</th>
              <th>店の商品</th>
              <th className="num">レジ</th>
              <th className="num">アプリ</th>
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

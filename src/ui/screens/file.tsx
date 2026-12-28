// CSV から取り込む（#file）。JAN が同じなら同じ商品。JAN がなく名前が近い商品だけ、店の商品と並べて聞く
import { Fragment, type KeyboardEvent, type ReactNode } from "react";
import { PRICES, type Win } from "../confirm";
import { file, saveRow } from "../data/bulk";
import { addItem, all, items, newItem, part, removeItem, saveItem } from "../data/goods";
import { priceDown, priceStop } from "../data/price";
import { newNo } from "../data/regist";
import type { Change, FileRow, Item } from "../data/types";
import { Btn, Err, Field, H2, List, Pane, Table, Told, dataOf, useMark, view } from "../parts";
import { $, digits, focusIn, have, inst, yen, yenOr } from "../shared";
import { S } from "../state";
import { summary } from "./home";

S.started = false;
S.iresult = null;
let picked = file[0];
let undo: (() => void) | null = null;
/** 右の面の欄のエラー */
let bad = "";

const listView = view(); // 一覧と、上と下の帯
const paneView = view();
const badView = view(); // 売価を打つ間は、右の面を作り直さずにエラーだけを描く

const isNew = (f: FileRow) => f.type === "new" || (f.type === "ask" && f.choice === "add");
/** 並べて見せる、店の商品 */
function shop(f: FileRow): Item | undefined {
  if (f.same) return f.same;
  if (f.type !== "ask" || f.choice === "add") return undefined;
  if (f.choice === "same") return f.near[f.nearPick ?? 0];
  return f.blankKind ? undefined : f.near[0];
}
const kindOf = (f: FileRow) => f.kind || (f.choice === "same" ? (shop(f)?.kind ?? "") : "");
const nameOf = (f: FileRow) => `${f.group} ${kindOf(f)}`.trim();
/** ファイルの何が足りないか・違うか */
function need(f: FileRow) {
  if (f.done) return "";
  if (f.type === "ask" && f.blankKind && !kindOf(f)) return "大きさがない";
  if (f.type === "ask" && !f.choice) return "店の商品と同じ？";
  if (f.type === "price" && !f.choice) return "売価が違う";
  if (isNew(f) && !((f.price ?? 0) > 0)) return "売価がない";
  return "";
}
export const ineeds = (): FileRow[] => file.filter(need);
export const iready = (): FileRow[] =>
  file.filter(
    (f) => !f.done && !need(f) && (isNew(f) || (f.type === "price" && f.choice === "change")),
  );
export const inowText = (): string =>
  ineeds().length
    ? `決めることが${ineeds().length}つあります。`
    : iready().length
      ? "全部決まりました。まだ取り込んでいません。"
      : "このファイルは終わりました。";

// ---- 描く
export const ipaint = (): void => {
  bad = "";
  listView.redraw();
  paneView.redraw();
  summary();
};
function choose(f: FileRow) {
  picked = f;
  S.iresult = null;
  ipaint();
  focusIn("ipane", "h2");
}
/** 決めることが残っている次の商品へ。無ければ取り込むボタンへ */
function next() {
  const at = file.indexOf(picked);
  const f = [...file.slice(at), ...file.slice(0, at)].find(need);
  if (f) choose(f);
  else {
    ipaint();
    ($("igo").hidden ? $("ibye") : $("igo")).focus();
  }
}
/** この画面へ移ってきたとき */
export const arrive: (t: HTMLElement) => void = () => {
  S.started = true;
  S.iresult = null;
  ipaint();
  next();
};

const Mk = ({ children }: { children: string }) => <span className="mk">{children}</span>;
function Now() {
  const k = listView.useKey();
  const n = ineeds().length;
  return (
    <p className="now" id="inow" role="status">
      {k > 0 &&
        (n ? (
          <>
            決めることが<em>{n}</em>つあります。
          </>
        ) : (
          inowText()
        ))}
    </p>
  );
}

// ---- 一覧
const side = (f: FileRow) => (f.type === "new" ? "新しい商品" : "店にある商品");
function plan(f: FileRow) {
  if (f.done) return isNew(f) ? "登録した" : "変えた";
  if (isNew(f)) return "新しく登録";
  if (f.choice === "change") return "売価を変える";
  return f.choice ? "変えない" : "";
}
function Line({ f, k }: { f: FileRow; k: number }) {
  const same = (x?: FileRow) => x && side(x) === side(f);
  const why = need(f);
  const end = same(file.at(k + 1)) ? "" : "end";
  return (
    <tr data-k={k} className={f === picked && !S.iresult ? `${end} cur` : end}>
      {!(k && same(file[k - 1])) && (
        <th scope="rowgroup" rowSpan={file.filter(same).length}>
          {side(f)}
        </th>
      )}
      <td className="kind">
        <button className="pick">{f.group}</button>
      </td>
      <td className="kind">{kindOf(f) || "—"}</td>
      <td className="num">{f.price ? `${f.price}円` : "—"}</td>
      <td className={why ? "word" : "word quiet"}>{why ? <Mk>{why}</Mk> : plan(f)}</td>
    </tr>
  );
}
function Rows() {
  const n = listView.useKey();
  return (
    <List
      id="ilist"
      onClick={(e) => {
        const k = dataOf(e, "tr")?.k;
        if (k && !(e.target as HTMLElement).closest("th")) choose(file[+k]);
      }}
    >
      <Fragment key={n}>{n > 0 && file.map((f, k) => <Line f={f} k={k} key={k} />)}</Fragment>
    </List>
  );
}

// ---- 右の面
/** ファイルにある項目は、全部ここに出す。店の商品と違う行だけ太くする */
function Versus({ f, i }: { f: FileRow; i?: Item }) {
  const yen = (v: number | null) => (v ? `${v}円` : "なし");
  const row = (t: string, a: string, b?: string, diff = a !== b) => (
    <tr className={i && diff ? "diff" : ""}>
      <th scope="row">{t}</th>
      {(i ? [a, b] : [a]).map((v, k) => (
        <td className={/^\d{13}$/.test(v ?? "") ? "jan" : undefined} key={k}>
          {v}
        </td>
      ))}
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
          <th>ファイル</th>
          {i && <th>店の商品</th>}
        </tr>
      </thead>
      <tbody>
        {row("色など", f.kind || "なし", i?.kind)}
        {row("JAN", f.no && !inst(f.no) ? f.no : "なし", inst(i?.no) ? "なし" : i?.no)}
        {(inst(f.no) || inst(i?.no) || (isNew(f) && !f.no)) &&
          row(
            "店内コード",
            f.no ?? (isNew(f) ? (f.given ?? "自動で付く") : "なし"),
            inst(i?.no) ? i?.no : "なし",
          )}
        {row("メーカー", f.supplier ?? "なし", i?.supplier)}
        {row("品番", f.code ?? "なし", i?.code)}
        {row("売価", yen(f.price), i && yen(i.price))}
        {row("原価", yen(f.cost), i && yen(i.cost))}
        {i && row("在庫", "—", `${have(i)}${i.unit}`, false)}
      </tbody>
    </table>
  );
}
const Q = ({ title, open, children }: { title: string; open: boolean; children: ReactNode }) => (
  <div className="ask">
    <strong>{open ? <Mk>{title}</Mk> : title}</strong>
    {children}
  </div>
);
/** 選んだものは黒く残す。別のほうを押せば、そのまま選び直せる */
const Choice = ({
  act,
  on,
  near = "",
  children,
}: {
  act: string;
  on: boolean;
  near?: number | "";
  children: string;
}) => (
  <button type="button" data-act={act} data-near={near} aria-pressed={on}>
    {children}
  </button>
);
const Wrong = () => {
  badView.useKey();
  return bad && <Err>{bad}</Err>;
};
function PriceBox({ f }: { f: FileRow }) {
  badView.useKey();
  return (
    <Field
      cls={useMark(!!bad, "bad")}
      data-fprice=""
      inputMode="numeric"
      first={f.price ?? ""}
      aria-label={`${nameOf(f)}の売価`}
    />
  );
}
function KindBox({ f }: { f: FileRow }) {
  badView.useKey();
  return <Field cls={bad ? "text bad" : "text"} data-kind="" first={f.kind} aria-label="大きさ" />;
}
function Body({ f }: { f: FileRow }) {
  const why = need(f);
  const more = !why && ineeds().length > 0 && (
    <Btn act="inext" cls="main">
      次の商品へ
    </Btn>
  );
  if (f.done) return <Told text={isNew(f) ? "登録しました。" : "売価を変えました。"} />;
  if (f.type === "have") return <Told text="店の商品と同じです。" />;
  if (f.type === "price") {
    const rest = file.filter((x) => x !== f && need(x) === "売価が違う").length;
    return (
      <Q title="売価が違う" open={!!why}>
        <div className="two">
          <Choice act="change" on={f.choice === "change"}>{`${f.price}円に変える`}</Choice>
          <Choice act="keep" on={f.choice === "keep"}>{`${f.same?.price}円のまま`}</Choice>
        </div>
        {why && rest > 0 && <Btn act="allprice">{`売価が違う${rest + 1}品とも変える`}</Btn>}
        {more}
      </Q>
    );
  }
  if (f.type === "ask" && f.blankKind)
    return (
      <Q title="どの大きさですか" open={!!why}>
        <div className="two">
          {f.near.map((n, k) => (
            <Choice act="same" on={f.choice === "same" && f.nearPick === k} near={k} key={k}>
              {n.kind}
            </Choice>
          ))}
          <Choice act="add" on={f.choice === "add"}>
            ほかの大きさ
          </Choice>
        </div>
        {f.choice === "add" && (
          <>
            <div className="two" style={{ marginTop: 10 }}>
              <KindBox f={f} />
              <Btn act="kindok">決める</Btn>
            </div>
            <Wrong />
          </>
        )}
        {more}
      </Q>
    );
  if (f.type === "ask")
    return (
      <Q title="店の商品と同じですか" open={!!why}>
        <div className="two">
          <Choice act="same" on={f.choice === "same"} near={0}>
            同じ商品
          </Choice>
          <Choice act="add" on={f.choice === "add"}>
            別の商品
          </Choice>
        </div>
        {more}
      </Q>
    );
  return (
    <>
      {(why === "売価がない" || f.typed) && (
        <Q title="売価を決める" open={!!why}>
          <label>
            <PriceBox f={f} />
            {" 円"}
          </label>
          <Wrong />
        </Q>
      )}
      {more && <div className="ask">{more}</div>}
    </>
  );
}
function Detail() {
  const n = paneView.useKey();
  return (
    <Pane
      id="ipane"
      aria-label="選んでいる商品"
      onInput={(e) => {
        typed(e.target as HTMLInputElement);
      }}
      onKeyDown={paneKey}
      onClick={(e) => {
        const { act, near } = dataOf(e) ?? {};
        if (act) press(act, near);
      }}
    >
      {n > 0 && (
        <Fragment key={n}>
          {S.iresult ? (
            <>
              <H2>取り込みました</H2>
              <Table
                heads={["売価", "前", "新しい"]}
                rows={S.iresult.map(([name, ...v]) => [name, ...v])}
              />
              {undo && (
                <p className="bare">
                  <Btn act="iundo" cls="undo drop">
                    取り込みを取り消す
                  </Btn>
                </p>
              )}
            </>
          ) : (
            <>
              <H2>{nameOf(picked)}</H2>
              <Versus f={picked} i={shop(picked)} />
              <Body f={picked} />
            </>
          )}
        </Fragment>
      )}
    </Pane>
  );
}

// ---- 操作
function fail(text: string) {
  bad = text;
  badView.patch();
  focusIn("ipane", "input");
}
function typed(box: HTMLInputElement) {
  bad = "";
  badView.patch();
  if (!("fprice" in box.dataset)) return;
  const v = digits(box.value);
  saveRow(picked, { price: v ? +v : null, typed: true });
  listView.redraw();
  summary();
}
function paneKey(e: KeyboardEvent) {
  const box = e.target as HTMLElement;
  if (e.key !== "Enter" || e.nativeEvent.isComposing || box.tagName !== "INPUT") return;
  e.preventDefault();
  if ("kind" in box.dataset) press("kindok");
  else if ((picked.price ?? 0) > 0) next();
  else fail("売価を打つ");
}
/** 打った大きさにする。空か、もう店にあれば、欄の下に出して false */
function setKind(f: FileRow): boolean {
  const box = $("ipane").querySelector<HTMLInputElement>("[data-kind]");
  const v = box?.value.normalize("NFKC").trim() ?? "";
  if (!v || all().some((i) => i.group === f.group && i.kind === v)) {
    fail(v ? "もう店にあります" : "大きさを打つ");
    return false;
  }
  saveRow(f, { kind: v });
  return true;
}
function press(act: string, near = "") {
  const f = picked;
  if (act === "inext") {
    next();
    return;
  }
  if (act === "allprice") {
    for (const x of file) if (need(x) === "売価が違う") saveRow(x, { choice: "change" });
  } else if (act === "kindok") {
    if (!setKind(f)) return;
  } else if (act === "iundo") {
    undo?.();
    undo = null;
    S.iresult = null;
  } else {
    saveRow(f, { choice: act });
    if (act === "same") saveRow(f, { nearPick: +near });
    if (f.blankKind) saveRow(f, { kind: "" });
  }
  ipaint();
  const css = ["[data-act=inext]", "[data-kind]", "h2"];
  focusIn("ipane", css.find((x) => $("ipane").querySelector(x)) ?? "h2");
}
/** 取り込む商品 */
const taken = () =>
  iready().map((f) => {
    const from = isNew(f) ? undefined : f.same;
    const name = from?.name ?? nameOf(f);
    const was = { price: from?.price, cost: from?.cost };
    const { group, kind, unit, price, cost, supplier = "", code = "" } = f;
    const to = { group, kind, ...part(kind), name, unit, price, cost, supplier, code };
    return { who: f, no: from?.no ?? f.no ?? "", was, to }; // 店にある商品は、店の商品の番号で見分ける
  }) satisfies Change<FileRow>[];
export function fileWin(): Win {
  const list = taken();
  const add = list.filter((x) => isNew(x.who)).length;
  const rest = ineeds().length;
  return {
    list,
    title: "この内容で取り込みますか",
    from: "商品一覧.csv",
    go: "これで取り込む",
    note: rest ? `決めていない${rest}商品は、取り込まずに残します。` : "",
    sums: [
      ["新しい商品", `${add}商品`],
      ["売価を変える商品", `${list.length - add}商品`],
    ],
    heads: PRICES,
    rows: list.map(({ who, no, was, to }) => ({
      who,
      no,
      name: to.name,
      part: isNew(who) ? "新しい商品" : "売価を変える商品",
      stop: priceStop(was.price, to.price, to.cost),
      why: priceDown(was.price, to.price, to.cost),
      c: [yenOr(was.price), yenOr(to.price), yenOr(was.cost), yen(to.cost)],
    })),
  };
}
function go() {
  const r = taken();
  const added: Item[] = [];
  const was: [Item, Partial<Item>][] = [];
  S.iresult = r.map(({ who: f, no, to }) => {
    saveRow(f, { done: true });
    if (f.same) {
      const { price, cost, tagWait } = f.same;
      was.push([f.same, { price, cost, tagWait }]);
      saveItem(f.same, { price: to.price, cost: to.cost, tagWait: true });
      return [to.name, yenOr(price), yenOr(to.price)];
    }
    if (!no) saveRow(f, { given: newNo(file.indexOf(f)) });
    const i = newItem({ ...to, base: 0, no: no || (f.given ?? "") });
    addItem(i);
    added.push(i);
    return [i.name, "新しい商品"];
  });
  undo = () => {
    added.forEach(removeItem);
    for (const [i, v] of was) saveItem(i, v);
    for (const { who } of r) saveRow(who, { done: false, given: undefined });
    if (added.includes(S.pick)) S.pick = items[0];
    if (added.includes(S.tpick)) S.tpick = items[0];
  };
  S.back = null;
  ipaint();
  focusIn("ipane", "h2");
}
function Will() {
  const r = iready();
  const add = r.filter(isNew).length;
  const change = r.length - add;
  if (!r.length) return ineeds().length > 0 && "残りはホームに出しておきます。";
  if (!add)
    return (
      <>
        <b>{change}品</b>の売価を変えます
      </>
    );
  return (
    <>
      <b>＋{add}品</b>
      {change > 0 && `売価も${change}品変えます`}
    </>
  );
}
function Foot() {
  const n = listView.useKey();
  const done = !iready().length;
  return (
    <footer>
      <p id="iwill">{n > 0 && <Will key={n} />}</p>
      <button id="igo" hidden={n > 0 && done} onClick={go}>
        この内容で取り込む
      </button>
      <button id="ibye" data-go="goods" hidden={n > 0 && !(done && !ineeds().length)}>
        商品へ戻る
      </button>
    </footer>
  );
}
export const File = () => (
  <main id="file" className="split" hidden>
    <div className="left">
      <header>
        <Now />
      </header>
      <div className="sheet">
        <table>
          <colgroup>
            <col className="f1" />
            <col className="f2" />
            <col className="f3" />
            <col className="f4" />
            <col />
          </colgroup>
          <thead>
            <tr>
              <th />
              <th>商品</th>
              <th className="kind">大きさ・色</th>
              <th className="num">売価</th>
              <th className="word quiet">どうする</th>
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

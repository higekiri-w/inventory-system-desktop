// 1 つずつ登録（#regist）。左で打ち、右に登録する商品を出す。登録した内容を直すときも、ここを使う
import {
  Fragment,
  type HTMLAttributes,
  type InputHTMLAttributes,
  type KeyboardEvent,
  type ReactNode,
  type SyntheticEvent,
} from "react";
import { DEPTS } from "../data/config";
import {
  addItem,
  all,
  deptName,
  depts,
  mates,
  newItem,
  partsOf,
  saveDept,
  saveItem,
} from "../data/goods";
import { addBrand, brands, houseOf, houses, newNo } from "../data/regist";
import { paceMemo, renameSold } from "../data/sales";
import type { Item } from "../data/types";
import { taxOf } from "../legacy/config";
import { choose, gfoot, setFind, shown, wide } from "../legacy/goods";
import { summary } from "../legacy/home";
import { enter, goTo } from "../legacy/shell";
import { Btn, Err, H2, Pane, Slim, Stepper, dataOf, useMark, view } from "../parts";
import { $, NAV, UNITS, amount, digits, focusIn, have, inst, plain, rtitle, rval } from "../shared";
import { S } from "../state";

S.redit = null; // 内容を直している商品
S.rdone = null; // 登録した直後の商品
S.rnone = false; // JAN がない
S.rpick = false; // 右でメーカーを選んでいる
S.rparton = false; // 右で、ばらすと増える商品を選んでいる
S.keepForm = false; // 登録した後の、残してある内容
let maker = "";
let parts: Item[] = [];
/** 足しているメーカーの名。問屋を聞いている間だけ持つ */
let adding = "";
let other = false; // 似ていても、別の商品だと答えた
let query = ""; // 右で探している言葉
const errs = new Map<string, string>(); // 欄の下のエラー
const formView = view();
const hitsView = view();
const deptView = view();

/** 打ってある中身 */
const read = () => ({
  jan: digits($("rjan").value),
  name: rval("rname"),
  size: rval("rsize"),
  color: rval("rcolor"),
  title: rtitle(),
  dept: $("rdept").value,
  code: rval("rcode"),
  cost: digits($("rcost").value),
  price: digits($("rprice").value),
  unit: $("runit").value,
  qty: amount(rval("rqty"), $("runit").value),
  low: digits($("rlow").value),
  note: rval("rnote"),
  /** 原価と売価の、どちらかがまだ空 */
  half: !$("rcost").value || !$("rprice").value,
});
type Typed = ReturnType<typeof read>;
let drawn: Typed | null = null; // 描いたときの中身

/** もう店にある、同じ商品 */
function same({ jan, name, title }: Typed) {
  const v = all().filter((i) => i !== S.redit);
  return (
    (jan.length >= 8 ? v.find((i) => i.no === jan) : undefined) ??
    (name ? v.find((i) => i.name === title) : undefined)
  );
}
/** 名の似た商品。同じ名のまとまりからは 1 つだけ */
function alike(name: string) {
  const n = plain(name);
  const v = all().filter((i) => plain(i.group).includes(n));
  return n.length < 2
    ? []
    : v.filter((i, k) => v.findIndex((x) => x.group === i.group) === k).slice(0, 3);
}
/** 足りないところを、欄の順に返す */
function lacks(f: Typed): [id: string, text: string][] {
  const out: [string, string][] = [];
  if (!S.rnone && !f.jan) out.push(["rjan", "JANを読むか「JANがない」"]);
  else if (!S.rnone && f.jan.length !== 8 && f.jan.length !== 13)
    out.push(["rjan", "8桁か13桁です"]);
  if (!f.name) out.push(["rname", "商品名を打つ"]);
  if (!f.dept) out.push(["rdept", "部門を選ぶ"]);
  if (!+f.cost) out.push(["rcost", "原価を打つ"]);
  if (!+f.price) out.push(["rprice", "売価を打つ"]);
  if (!S.redit && f.qty === null) out.push(["rqty", "数を打つ"]);
  if (!S.redit && (f.qty ?? 0) >= 1e4) out.push(["rqty", "数が大きすぎる"]);
  if (f.low.length > 4) out.push(["rlow", "数が大きすぎる"]);
  return out;
}

export function rpaint(): void {
  drawn = read();
  query = "";
  formView.redraw();
  summary();
}
/** 欄に値を入れる。ほかの画面から、分かっている値を入れて開くときにも呼ぶ */
export function prefill(v: Record<string, string | number>): void {
  for (const [id, x] of Object.entries(v)) $(id).value = String(x);
}
/** 欄を空にする。series は色違いを続けるときで、JAN・色・数だけを空にし、ほかは残す */
export function rclear(series: boolean): void {
  const own = ["rjan", "rcolor", "rcode", "rnote"];
  const ids = series ? own : [...own, "rname", "rsize", "rcost", "rprice", "rlow"];
  for (const id of ids) {
    prefill({ [id]: "" });
    errs.delete(id);
  }
  prefill({ rqty: 0 });
  if (!series) {
    prefill({ rdept: "" });
    maker = "";
  }
  S.rnone = S.rnone && series;
  S.rpick = S.rparton = other = false;
  parts = [];
  adding = "";
}
/** 部門の選択肢を入れ直す。設定で部門を変えたときに呼ぶ */
export const deptOptions = (): void => {
  deptView.patch();
};
const limitOf = (i: Item) => (typeof i.limit === "number" ? i.limit : "");
export function openEdit(i: Item): void {
  rclear(false);
  S.redit = i;
  S.rdone = null;
  S.rnone = inst(i.no);
  S.keepForm = false;
  prefill({
    rjan: S.rnone ? "" : i.no,
    rname: i.group,
    rsize: i.size,
    rcolor: i.color,
    rcode: i.code ?? "",
    rcost: i.cost,
    rprice: i.price ?? "",
    rlow: limitOf(i),
    rnote: i.note ?? "",
    rdept: deptName(i),
    runit: i.unit,
  });
  parts = partsOf(i);
  maker = i.supplier;
  enter({ go: "regist" }, "in", NAV("goods"));
  rpaint();
  $("rname").focus();
}
/** この画面へ移ってきたとき */
export const arrive: (t: HTMLElement) => void = () => {
  if (S.redit || S.keepForm) rclear(false);
  S.redit = S.rdone = null;
  S.keepForm = S.rpick = S.rparton = false;
  rpaint();
  $(rval("rjan") || S.rnone ? "rname" : "rjan").focus();
};

// ---- 保存
const named = ({ name, size, color, title }: Typed) => ({
  group: name,
  size,
  color,
  kind: [size, color].filter(Boolean).join(" "),
  name: title,
});
/** 名前を直しても、前の売上と履歴はその商品のまま続く。売価を替えたら、在庫がある分だけ値札がまだになる */
function saveEdit(i: Item, f: Typed) {
  const was = i.name;
  const price = +f.price;
  const cost = +f.cost;
  if (price !== i.price && have(i) > 0) saveItem(i, { tagWait: true });
  if (cost !== i.cost) saveItem(i, { once: null });
  saveItem(i, {
    ...named(f),
    price,
    cost,
    supplier: maker,
    code: f.code,
    note: f.note,
    parts,
    no: S.rnone ? (inst(i.no) ? i.no : newNo()) : f.jan,
  });
  if (f.low) saveItem(i, { limit: +f.low });
  else if (typeof i.limit === "number") saveItem(i, { limit: undefined });
  saveDept(i.group, f.dept);
  renameSold(was, f.title);
  paceMemo.clear();
  S.redit = S.back = null;
  rclear(false);
  enter({ go: "goods" }, "in");
  if (!shown().includes(i)) wide();
  choose(i);
  S.said = `${f.title}を直しました。`;
  gfoot();
  summary();
  focusIn("gpane", "h2");
}
function add(f: Typed) {
  const taken = !f.jan || all().some((x) => x.no === f.jan);
  const i: Item = newItem({
    ...named(f),
    unit: f.unit,
    base: f.qty ?? 0,
    price: +f.price,
    cost: +f.cost,
    supplier: maker,
    code: f.code,
    no: taken ? newNo() : f.jan,
    note: f.note,
    parts,
  });
  if (depts[f.name.split(" ")[0]] === undefined) saveDept(f.name, f.dept);
  saveItem(i, { limit: f.low ? +f.low : mates(i).at(0)?.limit }); // 色違いは、仲間の知らせ方を引き継ぐ
  addItem(i);
  S.rdone = i;
  S.rparton = false;
  S.keepForm = true;
  rpaint();
  focusIn("rpane", "h2");
}
function save() {
  if (S.rdone) return;
  const f = read();
  errs.clear();
  formView.patch();
  const bad = lacks(f);
  if (bad.length) {
    for (const [id, t] of bad) errs.set(id, t);
    formView.patch();
    $(bad[0][0]).focus();
  } else if (!other && same(f)) {
    rpaint();
    focusIn("rpane", "[data-act=rview]");
  } else if (S.redit) saveEdit(S.redit, f);
  else add(f);
}

// ---- 右の面
const Like = ({ act, name, children }: { act: string; name: string; children: ReactNode }) => (
  <button type="button" className="like" data-act={act} data-name={name}>
    {children}
  </button>
);
const pfound = (q: string) => {
  const w = plain(q).split(/\s+/).filter(Boolean);
  return all().filter(
    (i) =>
      w.length > 0 &&
      !i.gone &&
      i !== S.redit &&
      !parts.includes(i) &&
      w.every((x) => plain(`${i.name} ${i.no}`).includes(x)),
  );
};
function PartHits() {
  const n = hitsView.useKey();
  const f = pfound(query);
  return (
    <div id="rphits">
      <Fragment key={n}>
        {f.slice(0, 6).map((i, k) => (
          <Like act="rpadd" name={i.name} key={k}>
            {i.name}
            <small>{`${i.supplier}、店の在庫 ${have(i)}${i.unit}`}</small>
          </Like>
        ))}
        {f.length > 6 && <p className="quiet">ほか{f.length - 6}商品</p>}
        {!f.length && query && (
          <p style={{ marginTop: 10 }}>見つかりません。店にない商品は、先に登録します。</p>
        )}
      </Fragment>
    </div>
  );
}
const Parts = () => (
  <>
    <H2>ばらすと増える商品</H2>
    {parts.map((i, k) => (
      <p className="got" key={k}>
        <b>{i.name}</b>
        <button
          type="button"
          className="tlink2"
          data-act="rpdel"
          data-k={k}
          aria-label={`${i.name}を外す`}
        >
          外す
        </button>
      </p>
    ))}
    <input
      className="search"
      data-pf=""
      autoComplete="off"
      placeholder="読む、名前を打つ"
      aria-label="ばらすと増える商品を探す"
    />
    <PartHits />
    <div className="ask">
      <Btn act="rpdone" cls="main">
        決める
      </Btn>
    </div>
  </>
);
const makers = () => brands.filter((b) => plain(b.name).includes(plain(query))).slice(0, 6);
function MakerHits() {
  const n = hitsView.useKey();
  return (
    <div id="mhits">
      <Fragment key={n}>
        {makers().map((b, k) => (
          <Like act="rbrand" name={b.name} key={k}>
            {b.name}
            <small>
              {b.house ? `問屋 ${b.house}` : "直接"}、商品{" "}
              {all().filter((i) => i.supplier === b.name).length}
            </small>
          </Like>
        ))}
        {query && !brands.some((b) => b.name === query) && (
          <div className="ask">
            <Btn act="rnew" cls="sub2">{`「${query}」を新しく足す`}</Btn>
          </div>
        )}
      </Fragment>
    </div>
  );
}
const Makers = () => (
  <>
    <H2>メーカーを選ぶ</H2>
    <input
      className="search"
      data-mq=""
      autoComplete="off"
      placeholder="名前で探す"
      aria-label="メーカーを探す"
    />
    <MakerHits />
  </>
);
/** 足すメーカーの問屋を聞く */
const Houses = () => (
  <>
    <H2>{adding}</H2>
    <p style={{ marginTop: 8 }}>どの問屋から仕入れますか</p>
    {[...houses.map((h) => h.name), "メーカーから直接"].map((n) => (
      <Like act="rhouse" name={n} key={n}>
        {n}
      </Like>
    ))}
    <p className="bare">
      <Btn act="rnoadd" cls="undo">
        やめる
      </Btn>
    </p>
  </>
);
const Done = ({ i }: { i: Item }) => (
  <>
    <H2>登録しました</H2>
    <Slim
      rows={[
        ["商品", i.name],
        ["売価", `${i.price}円`],
        ["店の在庫", `${have(i)}${i.unit}`],
        [
          inst(i.no) ? "店内コード" : "JAN",
          <span className="jan" key="no">
            {i.no}
          </span>,
        ],
      ]}
    />
    <div className="ask">
      <Btn act="rnext" cls="main">
        色違いを続けて登録
      </Btn>
      <Btn act="ragain" cls="sub2">
        別の商品を登録
      </Btn>
      <Btn act="rview" cls="undo">
        この商品を見る
      </Btn>
    </div>
  </>
);
const Same = ({ i }: { i: Item }) => (
  <div className="ask">
    <strong>
      <span className="mk">もう店にあります</span>
    </strong>
    <Slim
      rows={[
        ["商品", `${i.name}${i.gone ? "（廃番）" : ""}`],
        ["売価", `${i.price}円`],
        ["店の在庫", `${have(i)}${i.unit}`],
      ]}
    />
    <div className="two">
      <Btn act="rview">その商品を見る</Btn>
      <Btn act="rsame">別の商品</Btn>
    </div>
  </div>
);
const Copy = ({ v }: { v: Item[] }) => (
  <div className="ask">
    <strong style={{ fontSize: 20 }}>似た商品から写す</strong>
    {v.map((i) => (
      <Like act="rcopy" name={i.name} key={i.group}>
        {i.group}
        <small>{`売価 ${i.price}円、原価 ${i.cost}円、${i.supplier}`}</small>
      </Like>
    ))}
  </div>
);
/** 打っている商品 */
function Now({ f }: { f: Typed }) {
  const i = S.redit;
  const hit = other ? undefined : same(f);
  const like = hit || i || !f.half ? [] : alike(f.name);
  return (
    <>
      <H2>{f.title || "新しい商品"}</H2>
      <p className="label">売価</p>
      <p className="big" style={{ fontSize: "calc(60px * var(--k))" }}>
        {f.price ? (
          <>
            {(+f.price).toLocaleString("ja-JP")}
            <small>円</small>
          </>
        ) : (
          "—"
        )}
      </p>
      {S.rnone && !(i && inst(i.no)) && (
        <p className="quiet">店内コードは、{i ? "直す" : "登録する"}と付きます。</p>
      )}
      {i && (
        <Slim
          rows={[
            ["店の在庫", `${have(i)}${i.unit}`],
            ...(+f.price !== i.price ? [["前の売価", `${i.price}円`] as [string, string]] : []),
          ]}
        />
      )}
      {f.dept && <p className="quiet">消費税 {taxOf(f.dept)}%</p>}
      {maker && <p className="quiet">問屋 {houseOf(maker) || "なし（直接）"}</p>}
      {hit && <Same i={hit} />}
      {like.length > 0 && <Copy v={like} />}
    </>
  );
}
function Body({ f }: { f: Typed }) {
  if (S.rparton) return <Parts />;
  if (S.rpick) return adding ? <Houses /> : <Makers />;
  return S.rdone ? <Done i={S.rdone} /> : <Now f={f} />;
}

// ---- 右の面の操作
function addPart(i: Item | undefined) {
  if (!i) return;
  parts.push(i);
  rpaint();
  focusIn("rpane", "[data-pf]");
}
/** そのメーカーで多い部門。集めるときに移す（「まとめて登録」と同じ決まり） */
function topDept(name: string) {
  const n = new Map<string, number>();
  for (const i of all()) {
    const d = i.supplier === name && deptName(i);
    if (d) n.set(d, (n.get(d) ?? 0) + 1);
  }
  return [...n].sort((a, b) => b[1] - a[1]).at(0)?.[0] ?? "";
}
/** メーカーを決める。部門が空なら、そのメーカーで多い部門を入れておく */
function setMaker(name: string) {
  maker = name;
  S.rpick = false;
  adding = "";
  const dept = $("rdept").value ? "" : topDept(name);
  if (dept) {
    prefill({ rdept: dept });
    errs.delete("rdept");
  }
  rpaint();
  $("rmk").focus();
}
function copy(i: Item) {
  prefill({
    rname: i.group,
    rcost: i.cost,
    rprice: i.price ?? "",
    rlow: limitOf(i),
    rsize: i.color ? i.size : "",
    runit: i.unit,
    rdept: deptName(i),
  });
  maker = i.supplier;
  for (const id of ["rname", "rdept", "rcost", "rprice"]) errs.delete(id);
  rpaint();
  $(i.color ? "rcolor" : "rsize").focus();
}
function look() {
  const i = S.rdone ?? same(read());
  if (!i) return;
  if (S.rdone) {
    rclear(false);
    S.keepForm = false;
  }
  S.rdone = null;
  setFind("");
  goTo(NAV("goods"), "in");
  choose(i);
}
function press({ act, name = "", k }: DOMStringMap) {
  const i = all().find((x) => x.name === name);
  if (act === "rpadd") addPart(i);
  if (act === "rpdel") {
    parts.splice(Number(k), 1);
    rpaint();
    focusIn("rpane", "[data-pf]");
  }
  if (act === "rpdone") {
    S.rparton = false;
    rpaint();
    $("rparts").focus();
  }
  if (act === "rbrand") setMaker(name);
  if (act === "rnew") {
    adding = query;
    rpaint();
    focusIn("rpane", "h2");
  }
  if (act === "rnoadd") {
    adding = "";
    rpaint();
  }
  if (act === "rhouse") {
    addBrand(adding, houses.some((h) => h.name === name) ? name : "");
    setMaker(adding);
  }
  if (act === "rnext" || act === "ragain") {
    S.rdone = null;
    rclear(act === "rnext");
    rpaint();
    $(S.rnone ? "rcolor" : "rjan").focus();
  }
  if (act === "rcopy" && i) copy(i);
  if (act === "rsame") {
    other = true;
    rpaint();
    $("rname").focus();
  }
  if (act === "rview") look();
}
/** 探す欄の Enter。1 つに決まれば、それを選ぶ */
function paneKey(e: KeyboardEvent) {
  const box = e.target as HTMLInputElement;
  if (e.key !== "Enter" || e.nativeEvent.isComposing || box.tagName !== "INPUT") return;
  e.preventDefault();
  if (S.rparton) {
    const f = pfound(box.value);
    addPart(f.find((i) => i.no === digits(box.value)) ?? (f.length === 1 ? f[0] : undefined));
  } else {
    const f = makers();
    if (f.length === 1) setMaker(f[0].name);
  }
}
function Detail() {
  const n = formView.useKey();
  return (
    <Pane
      id="rpane"
      aria-label="登録する商品"
      onInput={(e) => {
        query = (e.target as HTMLInputElement).value.normalize("NFKC").trim();
        hitsView.redraw();
      }}
      onKeyDown={paneKey}
      onClick={(e) => {
        press(dataOf(e) ?? {});
      }}
    >
      {drawn && <Body f={drawn} key={n} />}
    </Pane>
  );
}

// ---- 左の欄
/** 欄の class と、すぐ下に出すエラー */
function useErr(id: string, cls?: string) {
  formView.useKey();
  const text = errs.get(id);
  const mark = useMark(!!text, "bad");
  return { cls: cls ? `${cls} ${mark ?? ""}` : mark, err: text && <Err>{text}</Err> };
}
function Cell({
  t,
  id,
  wrap,
  cls,
  ...props
}: Omit<InputHTMLAttributes<HTMLInputElement>, "className"> & {
  t: string;
  id: string;
  wrap?: string;
  cls?: string;
}) {
  const bad = useErr(id, cls);
  return (
    <label className={wrap}>
      {t}
      <input {...props} id={id} className={bad.cls} autoComplete="off" />
      {bad.err}
    </label>
  );
}
function Depts() {
  deptView.useKey();
  return (
    <>
      <option value="">選ぶ</option>
      {DEPTS.map((d) => (
        <option key={d}>{d}</option>
      ))}
    </>
  );
}
function Dept() {
  const bad = useErr("rdept");
  return (
    <label>
      部門
      <select id="rdept" className={bad.cls}>
        <Depts />
      </select>
      {bad.err}
    </label>
  );
}
function Jan() {
  formView.useKey();
  return (
    <div className="row">
      <Cell
        t="JAN"
        id="rjan"
        wrap="w2"
        cls="jan"
        inputMode="numeric"
        placeholder="読むか、番号を打つ"
        disabled={S.rnone}
      />
      <button
        type="button"
        id="rnojan"
        aria-pressed={S.rnone}
        onClick={() => {
          S.rnone = !S.rnone;
          other = false;
          if (S.rnone) prefill({ rjan: "" });
          errs.delete("rjan");
          rpaint();
          $(S.rnone ? "rname" : "rjan").focus();
        }}
      >
        JANがない
      </button>
    </div>
  );
}
function Maker() {
  const n = formView.useKey();
  return (
    <div className="cell">
      <span className="cap">メーカー</span>
      <button
        type="button"
        id="rmk"
        className={S.rpick ? "pickbox on" : "pickbox"}
        aria-label={n ? `メーカー ${maker || "まだ選んでいません"}` : "メーカーを選ぶ"}
        onClick={() => {
          S.rparton = false;
          S.rpick = !S.rpick;
          adding = "";
          S.rdone = null;
          rpaint();
          if (S.rpick) focusIn("rpane", "[data-mq]");
          else $("rmk").focus();
        }}
      >
        {maker || "選ぶ"}
      </button>
    </div>
  );
}
function PartBox() {
  const n = formView.useKey();
  const names = parts.map((i) => i.name).join("、") || "なし";
  return (
    <div className="row">
      <div className="cell w2">
        <span className="cap">ばらすと増える商品（あれば）</span>
        <button
          type="button"
          id="rparts"
          className={S.rparton ? "pickbox on" : "pickbox"}
          aria-label={n ? `ばらすと増える商品 ${names}` : undefined}
          onClick={() => {
            S.rparton = !S.rparton;
            S.rpick = false;
            S.rdone = null;
            rpaint();
            if (S.rparton) focusIn("rpane", "[data-pf]");
            else $("rparts").focus();
          }}
        >
          {n > 0 && names}
        </button>
      </div>
    </div>
  );
}
function Unit() {
  formView.useKey();
  return (
    <label>
      数え方
      <select id="runit" disabled={!!S.redit}>
        {UNITS.map((u) => (
          <option key={u}>{u}</option>
        ))}
      </select>
    </label>
  );
}
function Qty() {
  const bad = useErr("rqty", "n");
  return (
    <div className="cell" id="rqtycell" hidden={!!S.redit}>
      <label htmlFor="rqty">今、店にある数</label>
      <Stepper>
        <input
          id="rqty"
          className={bad.cls}
          data-u={drawn?.unit}
          inputMode="numeric"
          autoComplete="off"
          defaultValue="0"
        />
      </Stepper>
      {bad.err}
    </div>
  );
}
function typed(e: SyntheticEvent) {
  const { id } = e.target as HTMLElement;
  S.keepForm = false;
  errs.delete(id);
  if (["rjan", "rname", "rsize", "rcolor"].includes(id)) other = false;
  S.rdone = null;
  rpaint();
}
function chosen(e: SyntheticEvent) {
  const { id, tagName } = e.target as HTMLElement;
  if (tagName !== "SELECT") return;
  errs.delete(id);
  rpaint();
}
/** Enter で次の欄へ。終わりまで来たら、登録するへ */
function formKey(e: KeyboardEvent) {
  const { id, tagName } = e.target as HTMLElement;
  if (e.key !== "Enter" || e.nativeEvent.isComposing || tagName === "BUTTON") return;
  e.preventDefault();
  const f = ["rjan", "rname", "rsize", "rcolor", "rcost", "rprice", "rqty", "rlow", "rnote"];
  const k = f.indexOf(id);
  $(k < 0 || k === f.length - 1 ? "rgo" : f[k + 1]).focus();
}
const Form = (props: HTMLAttributes<HTMLDivElement>) => <div {...props} className="form" />;
function Foot() {
  formView.useKey();
  const n = drawn && !S.rdone ? lacks(drawn).length : 0;
  const will = n ? `あと${n}か所です。` : drawn && (other || !same(drawn)) && "そろいました。";
  return (
    <footer>
      <p id="rwill">{S.rdone ? `${S.rdone.name}を登録しました。` : will}</p>
      <button id="rgo" hidden={!!S.rdone} onClick={save}>
        {S.redit ? "この内容に直す" : "登録する"}
      </button>
    </footer>
  );
}
export const Regist = () => (
  <main id="regist" className="split" hidden>
    <div className="left">
      <Form id="form" onInput={typed} onChange={chosen} onKeyDown={formKey}>
        <h2>バーコード</h2>
        <Jan />
        <h2>どの商品か</h2>
        <div className="row">
          <Cell t="商品名" id="rname" />
          <Cell t="太さ・大きさ（あれば）" id="rsize" />
          <Cell t="色・柄・番号（あれば）" id="rcolor" />
        </div>
        <div className="row">
          <Maker />
          <Dept />
          <Cell t="品番（あれば）" id="rcode" />
        </div>
        <h2>値段と数</h2>
        <div className="row">
          <Cell t="原価（税抜）" id="rcost" cls="n" inputMode="numeric" />
          <Cell t="売価（税込）" id="rprice" cls="n" inputMode="numeric" />
          <Unit />
        </div>
        <div className="row">
          <Qty />
          <Cell t="知らせる数（あれば）" id="rlow" wrap="opt2" inputMode="numeric" />
          <Cell t="備考（あれば）" id="rnote" />
        </div>
        <PartBox />
      </Form>
    </div>
    <Detail />
    <Foot />
  </main>
);

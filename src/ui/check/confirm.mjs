// 確認の窓（D-207）。record.mjs と組にして下絵とアプリを比べ、窓の決まりは、ここで両方に確かめる。どの場面を流すかは SEED で選ぶ
import assert from "node:assert";
import { yes } from "./yes.mjs";
import { open } from "./open.mjs";

const eq = assert.deepEqual;
/** 売価が 0円か空の商品は、画面の操作では作れないので、blank の場面だけ見本を書き換える */
const priceless = (js) =>
  js
    .replace(/(kind: "20cm 紺",[^}]*price: )150/, (_, a) => `${a}0`)
    .replace(/(kind: "30cm 紺",[^}]*price: )180/, (_, a) => `${a}null`);
const page = open("", process.env.SEED === "5" ? priceless : undefined);
const { w, d, $, click, nav, press, row, put, enter } = page;
const text = (id) => $(id).textContent;
const all = (css) => [...$("cdlg").querySelectorAll(css)];
/** 窓の、その商品の行の字 */
const line = (name) =>
  [...(all("tbody tr:not(.part)").find((r) => r.children[0].textContent === name)?.children ?? [])]
    .slice(1)
    .map((c) => c.textContent);
const parts = () => all(".part").map((r) => r.textContent.trim());
/** 答えるか「合っている」を押すまで、n つ残っている */
const left = (n) => {
  eq([$("cdlg").open, all(".need").length, $("cgo").disabled], [true, n, n > 0], text("cleft"));
  assert.match(text("cleft"), n ? new RegExp(`^あと${n}${n > 9 ? "か所" : "つ"}`) : /^(?!あと)/);
  eq($("cleft").className, n ? "ng" : "");
};
const ok = (k = 0) => click(all("[data-ok]")[k]);
const say = (q, v) => click(all(`[data-q="${q}"][data-v=${v}]`)[0]);
/** 窓を出し、残りの数を見て、戻る */
const look = (id, n) => {
  click($(id));
  left(n);
  click($("cstop"));
  eq($("cdlg").open, false);
};
const field = (name) => $("xlist").querySelector(`[data-f=${name}]`);
const reprice = (name, price) => {
  nav("売価の一括変更");
  put($("xq"), name);
  click($("xhits").querySelector("button"));
  put(field("price"), price);
};
const fail = () => {
  nav("バックアップ");
  click($("upane").querySelector("[data-act=ufail]"));
};
/** 失敗した後に、決めた操作が画面から無くなっていれば、もう一度保存は何もしない */
const nothing = (id) => {
  eq($("lost").hidden, false);
  const was = text(id);
  click($("lostdo"));
  eq([$("cdlg").open, $("lost").hidden, text(id)], [false, true, was]);
};
const receiving = () => {
  nav("仕入れ");
  row("blist", "12月22日");
};
const restore = () => {
  nav("バックアップ");
  row("ulist", "12月20日");
  press("upane", "この時点に戻す");
  press("upane", "12月20日に戻す");
};
/** 棚卸しで数える */
const count = (name, n) => {
  nav("棚卸し");
  click($("tall"));
  const box = $("tlist").querySelector(`[data-name="${name}"] input`);
  box.focus();
  put(box, n);
  enter(box);
};
/** 商品の画面で、1 商品の売価を変える。窓は出ない */
const sell = (name, v) => {
  nav("商品");
  click($("list").querySelector(`[data-name="${name}"] td`));
  press("gpane", "売価を変える");
  put($("gpane").querySelector("[data-job]"), v);
  click($("ggo"));
  eq($("cdlg").open, false);
};
const stock = (name) => {
  nav("商品");
  return $("list").querySelector(`[data-name="${name}"] .stock`).textContent;
};
/** 仕入れの右の面で、原価と売価を打つ */
const cost = (v) => {
  press("pane", "原価が違う");
  put($("pane").querySelector("[data-cost]"), v);
  press("pane", "決める");
};
const type = (v) => put($("pane").querySelector("[data-price]"), v);
/** 商品の右の面 */
const goods = (name) => {
  nav("商品");
  click($("list").querySelector(`[data-name="${name}"] td`));
  return text("gpane");
};
/** 商品の画面の、アプリとレジの売価。食い違えば「のまま」が付く */
const priced = (name, price, reg = `${price}円原価`) =>
  assert.match(goods(name), new RegExp(`売価${price}円レジの売価${reg}`));
/** さくら手芸から、もう 1 つ仕入れを始めて、ファスナーを読む */
const second = () => {
  nav("仕入れ");
  click($("bnewbox"));
  press("dlist", "さくら手芸");
  put($("bq"), "2900000000007");
  enter($("bq"));
};
/** 値札がまだの商品に絞り、まとめて替える窓を出す */
const tags = () => {
  $("ntag").value = "yet";
  $("ntag").dispatchEvent(new w.Event("change", { bubbles: true }));
  click($("ggo"));
};
/** 1.15m × 50円は 57.5円。どの窓でも 58円 */
const tape = ["", "巻尺", "みどり糸", 100, 50, "m", "毛糸", 1.15];
const paste = (rows) => {
  nav("商品を登録");
  press("gpane", "まとめて登録");
  fill(rows);
};
const fill = (rows) => {
  const e = new w.Event("paste", { bubbles: true, cancelable: true });
  const head = ["JAN", "商品名", "メーカー", "売価", "原価", "単位", "部門", "数量"];
  e.clipboardData = { getData: () => [head, ...rows].map((x) => x.join("\t")).join("\n") };
  $("klist").querySelector("[data-c=jan]").dispatchEvent(e);
};
const wool = (jan, name, price, cost, maker = "みどり糸") => {
  return [jan, name, maker, price, cost, "玉", "毛糸", 1];
};

const SCENES = {
  /** 戻る・Esc では何も変わらない。焦点は題。同じ瞬間の二度押しは効かない。決めるボタンの一覧に漏れが無い */
  frame() {
    // 下の帯のボタンが増えたら、窓を出すかを決めて、ここに足す
    const foot = [...d.querySelectorAll("main > footer > button:not([data-go])")].map((b) => b.id);
    const asks = ["go", "ggo", "tgo", "igo", "xgo", "kgo", "lgo"];
    const free = ["bundo", "sback", "sgo", "rgo", "wpaper", "ugo", "pback", "pprint", "lundo"];
    eq(foot.toSorted(), [...asks, ...free].toSorted());
    receiving();
    const was = $("box").innerHTML;
    d.addEventListener("twice", () => {
      // この中の操作は、record.mjs の時計が進まない
      $("go").click();
      const down = new w.MouseEvent("mousedown", { bubbles: true, cancelable: true });
      eq($("cstop").dispatchEvent(down), false);
      $("cstop").click();
      all("[data-v=no]")[0].click();
    });
    d.dispatchEvent(new w.Event("twice"));
    left(1);
    eq(d.activeElement, $("cdlgt"));
    enter($("cdlgt")); // バーコードの終わりの Enter
    left(1);
    say("year", "no");
    left(0);
    for (const e of [d.activeElement, $("cdlgt")]) enter(e); // 決められるときの、バーコードの Enter
    left(0);
    click($("cstop"));
    eq($("box").innerHTML, was);
    click($("go"));
    left(0); // 答えは残る
    $("cdlg").close(); // Esc
    eq($("box").innerHTML, was);
    click($("go"));
    click($("cgo"));
    assert.match(text("pane"), /在庫に入れました/);
    // 失敗した後に別の画面へ移っても、決めた操作が同じまま残っていれば、もう一度保存で通す
    press("pane", "この仕入れを取り消す");
    fail();
    receiving();
    click($("go"));
    left(0);
    click($("cgo"));
    click($("bnew"));
    eq($("lost").hidden, false);
    click($("lostdo"));
    eq([$("cdlg").open, $("lost").hidden, stock("コットン糸 赤")], [false, true, "3玉"]);
  },
  /** 仕入れの 2 つの問い。もう数えた分は足さない。入れた直後に取り消せる */
  asks() {
    const red = "コットン糸 赤";
    count(red, 4);
    receiving();
    click($("bnew")); // 仕入れに足すだけの登録では、窓を出さない
    fill([wool("", "新しい糸", 500, 300)]);
    click($("kgo"));
    eq($("cdlg").open, false);
    row("rows", "赤");
    const rows = () => $("rows").textContent;
    const was = rows();
    click($("go"));
    left(2);
    eq(parts(), ["確かめる商品　1商品", "お知らせのある商品　3商品", "ほかの商品　1商品"]);
    eq(line("新しい糸").at(-1), "新しい商品。売価500円");
    eq(line("コットン糸 赤").slice(0, 3), ["＋2玉", "4", "6"]);
    say(0, "yes");
    left(1);
    eq(line("コットン糸 赤").slice(0, 3), ["＋2玉", "4", "4"]);
    say("year", "yes");
    left(0);
    click($("cstop"));
    const first = () => $("rows").querySelector("input");
    // 窓の外の「入荷後」も、同じ数になる
    const after = () => $("rows").children[0].children[5].textContent;
    eq(after(), "4");
    assert.match($("pane").querySelector(".big").textContent, /入荷前4→入荷後4$/);
    put(first(), 1); // 数を直すと、その商品だけ聞き直す
    eq(after(), "5");
    look("go", 1);
    put(first(), 2);
    look("go", 0);
    count(red, 4); // 同じ数でも、数え直すと聞き直す
    receiving();
    for (const [edit, name, v] of [
      ["原価が違う", "[data-cost]", 375],
      ["伝票の数を直す", "[data-slip]", 7],
    ]) {
      row("rows", "赤");
      press("pane", edit);
      put($("pane").querySelector(name), v);
      click($("go"));
      left(edit === "原価が違う" ? 1 : 0);
      say(0, "yes");
      click($("cstop"));
      eq($("pane").querySelector(name).value, `${v}`); // 打ちかけは消えない
      eq(after(), "4");
      press("pane", "やめる");
    }
    click($("go"));
    click($("cgo"));
    assert.match(text("pane"), /コットン糸 赤44/);
    press("pane", "この仕入れを取り消す");
    eq(rows(), was);
    eq(d.activeElement, $("go"));
    look("go", 1); // 決めた後は、数えたかを聞き直す
    click($("go"));
    say(0, "yes");
    click($("cgo"));
    put(first(), 3); // 後から届いた 1 玉は、別に聞く
    click($("go"));
    left(1);
    say(0, "no");
    eq(line("コットン糸 赤").slice(0, 3), ["＋1玉", "4", "5"]);
    click($("cgo"));
    put(first(), 1); // 減らすときは聞かず、足した 1 玉だけを引く
    click($("go"));
    left(0);
    eq(line(red).slice(0, 3), ["−2玉", "5", "4"]);
    click($("cgo"));
    /** 赤の仕入れの、数とその後の在庫。新しい順 */
    const history = () => {
      nav("在庫の履歴");
      const v = [...$("wlist").children].filter((r) => r.textContent.includes(`${red}仕入れた`));
      return v.map((r) => [...r.children].slice(4).map((c) => c.textContent));
    };
    // 履歴は届いた数で、在庫は足した分だけ動く
    eq(history(), [
      ["−2", "4"],
      ["＋1", "5"],
      ["＋2", "4"],
    ]);
    nav("棚卸し"); // 今年に払う分にしたので、翌年に回さない
    row("tlist", "コットン糸白");
    assert.match(text("tpane"), /コットン糸 白/);
    assert.doesNotMatch(text("tpane"), /翌年に払う分/);
    // 答えは、境が変わると聞き直す
    nav("取引先");
    click($("vh"));
    row("vlist", "みどり糸店");
    press("vpane", "12月分は翌年");
    receiving();
    put($("rows").querySelectorAll("input")[2], 4);
    click($("go"));
    left(1);
    assert.match(text("cyr"), /11月30日まで/);
    say("year", "no");
    click($("cgo"));
    nav("棚卸し"); // 前に入れた 3 玉も、12月10日の 3 玉も、翌年に回る
    row("tlist", "コットン糸白");
    assert.match(text("tpane"), /翌年に払う分7玉/);
    // 前に 3 袋入れてある仕入れに、1 袋足す
    nav("仕入れ");
    row("blist", "12月21日");
    put(first(), 4);
    click($("go"));
    left(1);
    say("year", "no");
    click($("cgo"));
    // 前の日の仕入れに、もう数えた 1 本を足す
    count("丸ゴム 黒", 12);
    nav("仕入れ");
    row("blist", "12月19日");
    put($("rows").querySelectorAll("input")[1], 11);
    click($("go"));
    left(1);
    say(0, "yes");
    click($("cgo"));
    restore(); // どの仕入れも、入れる前の数に戻る
    eq([red, "コットン糸 白", "Dカン 15mm 10個入り"].map(stock), ["1玉", "5玉", "0袋"]);
    nav("仕入れ");
    row("blist", "12月19日");
    assert.match(text("will"), /＋1点1商品/); // もう数えた分も、まだ入れていない形に戻る
    nav("バックアップ"); // 入れ直しても、同じ仕入れの中の順は変わらない
    press("upane", "入れ直す");
    eq(history(), [
      ["−2", "1"],
      ["＋1", "2"],
      ["＋2", "1"],
    ]);
  },
  /** 仕入れの中で変えた売価。空は止めずに知らせ、値を直すと「合っている」が外れる */
  price() {
    receiving();
    row("rows", "白");
    cost(320);
    press("pane", "売価を変える");
    const why = () => line("コットン糸 白").at(-1);
    for (const [v, n, t] of [
      ["", 1, /新しい売価がまだ/],
      [0, 2, /今の半分以下。売価が原価より安い.*500円から0円に変える/],
      [250, 2, /今の半分以下。売価が原価より安い/],
      [320, 1, /500円から320円に変える/],
      [319, 2, /売価が原価より安い/],
      [1000, 2, /今の2倍/],
    ]) {
      type(v);
      click($("go"));
      left(n);
      assert.match(why(), t);
      click($("cstop"));
    }
    click($("go"));
    ok();
    left(1);
    ok(); // もう一度押すと外れる
    left(2);
    ok();
    click($("cstop"));
    type(1040); // 出る文は同じ「2倍」でも、値が違えば外れる
    look("go", 2);
    type(1000);
    look("go", 1);
    // 原価を直すと、打った売価は消えて聞き直す。同じ売価を打っても、「合っている」は外れている
    cost(330);
    look("go", 1);
    press("pane", "売価を変える");
    type(1000);
    look("go", 2);
    cost(3300);
    press("pane", "売価を変える");
    type(1000);
    click($("go"));
    left(2);
    assert.match(why(), /原価が310円から3,300円に上がった.*500円から1,000円に変える/);
    click($("cstop"));
    press("pane", "値札を替えた");
    press("pane", "この商品を消す"); // 消して読み直しても、変える前の売価と比べる
    put($("bq"), "2900000000003");
    enter($("bq"));
    click($("go"));
    left(2);
    assert.match(why(), /今の2倍.*500円から1,000円に変える/);
    click($("cstop"));
    row("rows", "青"); // 売価を変えない商品も、原価とは比べる
    cost(510);
    press("pane", "500円のまま売る");
    look("go", 3);
    // 仕入れで打った売価は、値札を替えるまで、ほかの画面にもレジにも出ない
    const blue = "コットン糸 青";
    const at = (name, house = "みどり糸店") => {
      nav("仕入れ");
      row("blist", `${house}12月22日`);
      row("rows", name);
    };
    const change = (v) => {
      press("pane", "売価を変える");
      type(v);
    };
    press("pane", "選び直す");
    change(700);
    priced(blue, 500);
    // ほかの画面で、打った売価と同じ値に決め直しても、選び直す・打ち直す・消すで変わらない
    sell(blue, 520);
    sell(blue, 700);
    at("青");
    eq($("pane").querySelector("[data-price]").value, "700");
    press("pane", "選び直す");
    assert.match(text("pane"), /売価700円/);
    change(240);
    press("pane", "選び直す");
    priced(blue, 700, "500円のまま");
    at("青");
    press("pane", "売価を変える");
    eq($("pane").querySelector("[data-price]").value, "700");
    type(700);
    nav("商品");
    tags();
    yes($);
    eq(text("gwill"), "1商品の値札を替えました。レジも変わりました。");
    at("青");
    eq($("pane").querySelector("[data-price]").value, "700");
    press("pane", "この商品を消す");
    priced(blue, 700);
    // 同じ商品を 2 つの仕入れで打つ。どちらから消しても、戻しても、商品は元のまま
    const zip = "ファスナー 20cm 紺";
    at("ファスナー");
    change(180);
    second();
    cost(101);
    change(220);
    priced(zip, 150);
    at("ファスナー");
    press("pane", "この商品を消す");
    priced(zip, 150);
    at("ファスナー", "さくら手芸");
    click($("bdel"));
    priced(zip, 150);
    second();
    cost(102);
    change(220);
    at("白");
    put($("bq"), "2900000000007");
    enter($("bq"));
    cost(103);
    change(180);
    at("ファスナー", "さくら手芸");
    click($("bdel"));
    click($("bundo"));
    at("ファスナー", "さくら手芸");
    eq($("pane").querySelector("[data-price]").value, "220");
    press("pane", "この商品を消す"); // 後に打った方から消す
    priced(zip, 150);
    at("ファスナー");
    eq($("pane").querySelector("[data-price]").value, "180");
    // 売価を打った後に原価を直しても、元の原価に戻しても、打った売価はどこにも残らない
    for (const v of [99, 102]) {
      type(1500);
      cost(v);
      look("go", 2);
      priced(zip, 150);
      at("ファスナー");
      if (v === 99) press("pane", "売価を変える");
    }
    assert.doesNotMatch(text("pane"), /1500/);
  },
  /** 仕入れの中で変えて、値札を替えた（レジへも送った）売価。変える前の売価と比べる */
  tagged() {
    receiving();
    const zip = "ファスナー 20cm 紺";
    const why = () => line(zip).at(-1);
    row("rows", "ファスナー");
    press("pane", "売価を変える");
    type(15000);
    press("pane", "値札を替えた");
    click($("go"));
    left(2);
    assert.match(why(), /今の100倍.*150円から15,000円に変える/);
    click($("cstop"));
    press("pane", "選び直す"); // レジへ送った売価は戻らないので、まだ止める
    look("go", 2);
    press("pane", "15000円のまま売る");
    look("go", 2);
    press("pane", "選び直す");
    press("pane", "売価を変える");
    type(160); // もう一度変えても、初めの 150円と比べる
    click($("go"));
    left(1);
    assert.match(why(), /150円から160円に変える/);
    click($("cstop"));
    press("pane", "値札を替えた");
    click($("go"));
    left(1);
    assert.match(why(), /150円から160円に変える/);
    click($("cstop"));
    press("pane", "選び直す");
    press("pane", "売価を変える");
    type(15000);
    press("pane", "値札を替えた");
    cost(99); // 売価を変えた後に原価を直しても、見落とさない
    look("go", 2);
    // 入れて取り消すと、入れる前と同じ窓に戻る。入れたままなら、次の回は聞かない
    const receive = () => {
      click($("go"));
      ok();
      if (all(".need").length) say("year", "no");
      click($("cgo"));
      assert.match(text("pane"), /在庫に入れました/);
    };
    receive();
    press("pane", "この仕入れを取り消す");
    look("go", 1);
    receive();
    put($("rows").querySelectorAll("input")[3], 11);
    click($("go"));
    left(0);
    assert.doesNotMatch(why(), /売価/);
    click($("cstop"));
    // 数えた商品の売価も変えると、2 つ聞く。どちらから答えても、もう 1 つは消えない
    count(zip, 14);
    receiving();
    row("rows", "ファスナー");
    press("pane", "売価を変える");
    type(31000);
    click($("go"));
    left(2);
    say(0, "yes");
    ok();
    left(0);
    say(0, "no");
    left(0);
    click($("cgo"));
    // 値札を替えずに入れても、商品の売価は変わらず、仕入れに「値札がまだ」が残る
    priced(zip, 15000);
    nav("ホーム");
    assert.match(text("todo"), /ファスナー 20cm 紺は、値札がまだ/);
    receiving();
    row("rows", "ファスナー");
    press("pane", "値札を替えた");
    priced(zip, 31000);
    second(); // 前の仕入れの窓で確かめた売価を、次の仕入れでは聞かない
    click($("go"));
    assert.doesNotMatch(why(), /売価/);
    click($("cstop"));
    // 選び直しても、レジの売価には戻らない。後から商品の画面で変えた分は、この仕入れの変更にしない
    sell("コットン糸 白", 520);
    const mine = () => {
      nav("仕入れ");
      row("blist", "みどり糸店12月22日");
    };
    mine();
    put($("rows").querySelectorAll("input")[2], 4);
    row("rows", "白");
    cost(320);
    press("pane", "売価を変える");
    type(5000);
    press("pane", "選び直す");
    assert.match(text("pane"), /売価520円/);
    for (const v of [5000, 520]) {
      press("pane", "売価を変える");
      type(v);
      press("pane", "値札を替えた");
      press("pane", "選び直す");
    }
    sell("コットン糸 白", 1500);
    mine();
    click($("go"));
    left(0);
    assert.doesNotMatch(line("コットン糸 白").at(-1), /売価/);
  },
  /** 一括変更の境と、売価が空の商品。失敗した後の、もう一度保存 */
  reprice() {
    // 5 色が同じ値なら 1 行。ほかの画面で 1 色だけ変えると、行を分けて 1 商品ずつ比べる
    reprice("コットン糸", 1000);
    look("xgo", 1);
    sell("コットン糸 白", 2000);
    nav("売価の一括変更");
    click($("xgo"));
    left(2);
    eq(parts(), ["確かめる商品　2行"]);
    eq(line("コットン糸（4色）").slice(0, 2), ["500円", "1,000円"]);
    eq(line("コットン糸 白").slice(0, 2), ["2,000円", "1,000円"]);
    click($("cstop"));
    click($("xclear"));
    sell("コットン糸 白", 500);
    reprice("コットン糸 白", 999);
    for (const [v, cost, n] of [
      [999, "", 0],
      [1000, "", 1],
      [251, "", 0],
      [250, "", 1],
      [600, 600, 0],
      [600, 601, 1],
    ]) {
      put(field("price"), v);
      if (cost) put(field("cost"), cost);
      look("xgo", n);
    }
    put(field("cost"), 600);
    fail();
    nav("売価の一括変更");
    click($("xgo"));
    click($("cgo"));
    put(field("cost"), 599); // 失敗した後に原価だけを直しても、窓からやり直す
    click($("lostdo"));
    left(0);
    click($("cstop"));
    put(field("price"), 7200);
    click($("xgo"));
    ok();
    left(0);
    click($("cstop"));
    put(field("cost"), 300); // 原価を直しても外れる
    look("xgo", 1);
    put(field("cost"), 4464);
    fail();
    nav("売価の一括変更");
    click($("xgo"));
    left(0);
    click($("cgo"));
    eq([$("lost").hidden, $("xdone").hidden], [false, true]);
    put(field("price"), 7300);
    click($("lostdo")); // 失敗した後に直したら、窓からやり直す
    left(1);
    ok();
    click($("cstop"));
    fail();
    nav("売価の一括変更");
    click($("xgo"));
    click($("cgo"));
    click($("xgo")); // 失敗した後に「合っている」を外したら、窓からやり直す
    ok();
    click($("cstop"));
    click($("lostdo"));
    left(1);
    ok();
    click($("cstop"));
    fail();
    nav("売価の一括変更");
    click($("xgo"));
    click($("cgo"));
    put(field("price"), ""); // 失敗した後に、変える商品が無くなった
    nothing("reprice");
    put(field("price"), 7300);
    put(field("cost"), 4464);
    fail();
    nav("売価の一括変更");
    click($("xgo"));
    ok();
    click($("cgo"));
    click($("lostdo")); // 同じ中身なら、窓を出さずに通す
    eq([$("cdlg").open, $("lost").hidden, $("xdone").hidden], [false, true, false]);
    press("xdone", "取り消す");
    look("xgo", 1); // 決めた後は、前の印を使わない
    // 戻した後も、前の印を使わない
    click($("xgo"));
    ok();
    click($("cstop"));
    restore();
    nav("売価の一括変更");
    look("xgo", 1);
  },
  /** 売価が空の商品の一括変更。比べる売価が無いので、原価とだけ比べる */
  blank() {
    reprice("ファスナー 20cm 紺", 10000); // 0円は値として比べる
    click($("xgo"));
    left(1);
    assert.match(line("ファスナー 20cm 紺").at(-1), /^売価が0円から10,000円に上がる/);
    click($("cstop"));
    click($("xclear"));
    const none = "ファスナー 30cm 紺";
    reprice(none, 300);
    click($("xgo"));
    left(0);
    eq(line(none).slice(0, 4), ["—", "300円", "115円", "115円"]);
    click($("cstop"));
    put(field("price"), 114);
    click($("xgo"));
    left(1);
    ok();
    click($("cgo"));
    assert.match(text("xdone"), /ファスナー 30cm 紺—114円/);
    receiving();
    click($("bnew"));
    fill([tape]);
    click($("kgo"));
    click($("go"));
    eq(line("巻尺")[3], "58円");
    click($("cstop"));
    row("rows", "巻尺"); // 在庫に入れるまでは登録しかけなので、レジには送らない
    cost(60);
    press("pane", "売価を変える");
    press("pane", "値札を替えた");
    assert.match(text("pane"), /値札を100円に替えました/);
  },
  /** まとめて登録と、CSV の取込み。40 商品でも、同じ名でも、1 つずつ確かめる */
  register() {
    const many = Array.from({ length: 36 }, (_, k) => wool("", `見本糸 ${k + 1}番`, 500, 300));
    paste([
      wool(12345678, "同名糸", 30, 200),
      wool(12345679, "同名糸", 30, 200),
      [...wool("", "等しい糸", 200, 200).slice(0, -1), 1500],
      wool("", "新しい糸", 500, 300, "見本メーカー"),
      ...many,
      wool("", "", 500, 300),
    ]);
    click($("kgo"));
    left(2);
    eq(parts(), ["確かめる商品　2商品", "お知らせのある商品　1商品", "ほかの商品　37商品"]);
    assert.match(text("csum"), /40商品.*1,539点/);
    ok();
    left(1);
    click($("cstop"));
    look("kgo", 1);
    click($("kgo"));
    ok(1);
    eq(text("cleft"), "直す行が1つ残ります。");
    click($("cgo"));
    assert.match(text("kwill"), /40商品を登録しました。直す行が1つ/);
    fail(); // 失敗した後に、窓に出ない JAN を直しても、窓からやり直す
    paste([wool(12345670, "番号の糸", 500, 300)]);
    click($("kgo"));
    click($("cgo"));
    eq($("lost").hidden, false);
    put($("klist").querySelector("[data-c=jan]"), 87654321);
    click($("lostdo"));
    left(0);
    click($("cgo"));
    // 同じ行を別の商品に替えたら、「合っている」は外れる
    paste([wool(22345678, "赤い糸", 30, 200)]);
    click($("kgo"));
    ok();
    click($("cstop"));
    look("kgo", 0);
    for (const [c, v] of [
      ["jan", 32345678],
      ["name", "別の糸"],
    ]) {
      put($("klist").querySelector(`[data-c=${c}]`), v);
      click($("kgo"));
      left(1);
      ok();
      click($("cstop"));
    }
    fail(); // 失敗した後に、登録する商品が無くなった
    paste([wool("", "消す糸", 500, 300)]);
    click($("kgo"));
    click($("cgo"));
    put($("klist").querySelector("[data-c=name]"), "");
    nothing("kwill");
    nav("商品を登録");
    press("gpane", "CSVから取り込む");
    row("ilist", "20cm 白");
    press("ipane", "売価が違う");
    click($("igo"));
    left(0);
    assert.match(parts().join(), /売価を変える商品.*新しい商品|新しい商品.*売価を変える商品/);
    assert.match(text("cleft"), /取り込まずに残します/);
    yes($);
  },
  /** 値札を全部替えた・レジの売価・在庫なし。1 商品の変更と、1 品ずつの保存では出さない */
  rest() {
    nav("商品");
    for (const name of ["コットン糸 赤", "コットン糸 白"]) sell(name, 510);
    // 失敗した後に、廃棄を打つか、絞り込みを外した。1 商品の売価の失敗は、そのまま通す
    for (const other of [
      () => {
        press("gpane", "廃棄・破損");
        put($("gpane").querySelector("[data-job]"), 1);
      },
      () => click($("nchips").querySelector("[data-off=ntag]")),
    ]) {
      fail();
      nav("商品");
      tags();
      click($("cgo"));
      other();
      nothing("gwill");
    }
    // 1 商品だけを探して絞りを外すと、一覧は同じでも、値札を替える操作はもう出ていない
    fail();
    nav("商品");
    put($("q"), "コットン糸 赤");
    tags();
    click($("cgo"));
    click($("nchips").querySelector("[data-off=ntag]"));
    nothing("gwill");
    priced("コットン糸 赤", 510, "500円のまま");
    fail();
    sell("コットン糸 白", 520);
    click($("lostdo"));
    assert.match(text("gwill"), /コットン糸 白を520円にしました/);
    sell("コットン糸 白", 510);
    tags();
    left(0);
    eq($("cdlg").className, "slim");
    eq(line("コットン糸 赤"), ["1玉", "500円", "510円"]);
    assert.match(text("cyr"), /レジの売価も/);
    yes($);
    sell("コットン糸 赤", 300);
    const conf = (item, act) => {
      nav("設定");
      press("clist", item);
      press("cpane", act);
    };
    conf("見本の場面", "レジと違う値段が多いとき");
    // 食い違いが残る商品は、値札を替えてもレジへ送らない
    sell("コットン糸 黒", 530);
    put($("q"), "コットン糸 黒");
    tags();
    eq([$("cyr").hidden, line("コットン糸 黒")], [true, ["2玉", "520円", "530円"]]);
    yes($);
    eq(text("gwill"), "1商品の値札を替えました。");
    nav("ホーム");
    click($("todo").querySelector("[data-go=link]"));
    click($("lgo"));
    left(1);
    eq(line("コットン糸 赤").slice(0, 2), ["320円", "320円"]); // 値札がまだなので、レジは変わらない
    eq(line("コットン糸 白").slice(0, 2), ["530円", "510円"]);
    assert.match(line("コットン糸 赤").at(-1), /売価が原価より安い/);
    yes($, 1);
    // 全部は届いていないので、全部合ったとは言わない
    const told = () => ["lwill", "lnow", "lpane"].map(text);
    eq(told(), ["5商品をアプリの売価にしました。", "", "合わせる商品はありませんホームへ"]);
    priced("コットン糸 赤", 300, "320円のまま");
    press("gpane", "替えた");
    conf("レジとのつながり", "見本：つながらないとき");
    conf("見本の場面", "レジと違う値段が多いとき");
    click($("lgo"));
    left(1);
    eq(line("コットン糸 白").slice(0, 2), ["530円", "530円"]); // つながらない間は、どれも変わらない
    yes($, 1);
    eq(told(), ["レジには、つながると届きます。", "", "合わせる商品はありませんホームへ"]);
    priced("コットン糸 白", 510, "530円のまま");
    conf("レジとのつながり", "見本：つながった");
    priced("コットン糸 白", 510);
    paste([tape]);
    click($("kgo"));
    yes($);
    nav("棚卸し");
    const box = $("tlist").querySelector("input");
    put(box, 2);
    click($("tgo"));
    eq($("cdlg").open, false);
    // アプリの在庫が 0 なので、「合っている」は聞かない
    const pick = () => click($("tlist").querySelector('[data-name="コットン糸 青"] button'));
    // 失敗した後に、印を全部外したか、1 商品の数を打った
    for (const other of [
      pick,
      () => {
        click($("tzerob"));
        put($("tlist").querySelector("input"), 77);
      },
    ]) {
      fail();
      nav("棚卸し");
      if (text("tzerob") !== "やめる") click($("tzerob"));
      pick();
      click($("tgo"));
      click($("cgo"));
      other();
      nothing("twill");
    }
    click($("tzerob"));
    const names = [...$("tlist").children].map((r) => r.dataset.name);
    for (const n of names)
      click([...$("tlist").children].find((r) => r.dataset.name === n).querySelector("button"));
    click($("tgo"));
    const stock = all("[data-ok]").length;
    assert.ok(stock > 1 && stock < names.length);
    left(stock);
    eq(line("巻尺").slice(0, 3), ["1.15m", "0", "58円"]);
    for (let k = 0; k < stock; k++) ok(k);
    left(0);
    click($("cgo"));
    assert.match(text("twill"), new RegExp(`${names.length}商品を在庫なしに`));
  },
};
SCENES[Object.keys(SCENES)[process.env.SEED]]();
assert.doesNotMatch(d.body.textContent, /undefined|NaN|Infinity|∞|null/);
process.exit(0);

// 確認の窓（D-207）。record.mjs と組にして下絵とアプリを比べ、窓の決まりは、ここで両方に確かめる。どの場面を流すかは SEED で選ぶ
import assert from "node:assert";
import { yes } from "./yes.mjs";
import { open } from "./open.mjs";

const eq = assert.deepEqual;
/** 売価が 0円か空の商品は見本に無いので、blank の場面だけ見本を書き換える */
const priceless = (js) =>
  js
    .replace(/(kind: "20cm 紺",[^}]*price: )150/, (_, a) => `${a}0`)
    .replace(/(kind: "30cm 紺",[^}]*price: )180/, (_, a) => `${a}null`);
const page = await open("", process.env.SEED === "5" ? priceless : undefined);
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
/** 窓の中で、Tab が止まる順 */
const stops = () =>
  all('button:not([disabled]), [tabindex="0"]').map(
    (e) => e.id || `${e.dataset.q ?? "ok"} ${e.dataset.v ?? e.dataset.ok}`,
  );
/** 選択肢の組の、読み上げの名 */
const named = (q) => {
  const ids = all(`[data-q="${q}"]`)[0].parentElement.getAttribute("aria-labelledby");
  return (ids ?? "").split(" ").map((id) => $(id)?.textContent);
};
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
const nothing = () => {
  const now = () => d.querySelector("main:not([hidden])").textContent;
  eq($("lost").hidden, false);
  const was = now();
  click($("lostdo"));
  eq([$("cdlg").open, $("lost").hidden, now()], [false, true, was]);
};
/** 失敗した後に、もう一度保存を押すと、そのまま決まる */
const again = (id, told) => {
  eq($("lost").hidden, false);
  click($("lostdo"));
  eq([$("cdlg").open, $("lost").hidden], [false, true]);
  assert.match(text(id), told);
};
const receiving = () => {
  nav("仕入れ");
  row("blist", "12月22日");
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
/** 値札をまとめて替えた後の、右の面と下の帯 */
const tagged = () => ["gpane", "gwill"].map(text);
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
/** 途中の仕入れの 1 行を開く */
const at = (name, house = "みどり糸店") => {
  nav("仕入れ");
  row("blist", `${house}12月22日`);
  row("rows", name);
};
const change = (v) => {
  press("pane", "売価を変える");
  type(v);
};
const typed = () => $("pane").querySelector("[data-price]").value;
const conf = (item, act) => {
  nav("設定");
  press("clist", item);
  press("cpane", act);
};
/** 商品の画面で、登録の内容を 1 つだけ替える */
const edit = (name, id, v) => {
  goods(name);
  press("gpane", "登録の内容を直す");
  put($(id), v);
  click($("rgo"));
  assert.match(goods(name), new RegExp(`${v}`));
};
const rename = (name, jan) => edit(name, "rjan", jan);
/** 値札のボタンを押す。why があれば窓で止まり、無ければそのまま決まる */
const tag = (why) => {
  press("pane", "値札を貼った");
  eq($("cdlg").open, !!why);
  if (!why) return;
  left(1);
  assert.match(all("tbody tr:not(.part)")[0].lastChild.textContent, why);
};
/** さくら手芸から、もう 1 つ仕入れを始めて、ファスナーを読む */
const second = () => {
  nav("仕入れ");
  click($("bnewbox"));
  press("dlist", "さくら手芸");
  put($("bq"), "2900000000007");
  enter($("bq"));
};
/** 値札がまだの商品に絞る。tags は、まとめて替える窓も出す */
const yet = () => {
  click($("nopen"));
  $("ntag").value = "yet";
  $("ntag").dispatchEvent(new w.Event("change", { bubbles: true }));
  click($("nopen"));
};
const tags = () => {
  yet();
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

/** 1つずつ登録で、毛糸の商品を足す */
const single = (jan, name) => {
  nav("商品を登録");
  press("gpane", "1つずつ登録");
  click($("rmk"));
  press("rpane", "みどり糸");
  const typed = { rjan: jan, rname: name, rcost: 80, rprice: 210, rqty: 1 };
  for (const [id, v] of Object.entries(typed)) put($(id), v);
  $("rdept").value = "毛糸";
  click($("rgo"));
  assert.match(text("rwill"), /を登録しました/);
};

const SCENES = {
  /** 戻る・Esc では何も変わらない。焦点は題。同じ瞬間の二度押しは効かない。決めるボタンの一覧に漏れが無い */
  frame() {
    // 下の帯のボタンが増えたら、窓を出すかを決めて、ここに足す
    const foot = [...d.querySelectorAll("main > footer > button:not([data-go])")].map((b) => b.id);
    const asks = ["go", "ggo", "tgo", "igo", "xgo", "kgo", "lgo"];
    const free = ["sback", "sgo", "rgo", "wpaper", "ugo", "pback", "pprint"];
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
    assert.ok(d.activeElement === $("cdlgt"));
    eq(named("year"), ["伝票の日付は、12月20日までですか"]);
    eq(stops(), ["year yes", "year no", "clst", "cstop"]);
    assert.ok($("clst").getAttribute("aria-label"));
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
    put($("bq"), "店に無い糸"); // 上の「＋ 新しい商品」は、失敗の帯が出ている間は隠れる
    press("pane", "＋ 新しい商品");
    eq([$("bulk").hidden, $("lost").hidden], [false, false]);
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
    eq(named(0), ["コットン糸 赤", "この2玉は、もう数えましたか"]);
    eq(stops(), ["year yes", "year no", "clst", "0 yes", "0 no", "cstop"]);
    say(0, "yes");
    left(1);
    eq(line("コットン糸 赤").slice(0, 3), ["＋2玉", "4", "4"]);
    say("year", "no");
    assert.match(
      text("cyr"),
      /12月の締めの後なので、翌年払いです。年末の棚卸しの金額には入れません。$/,
    );
    say("year", "yes");
    assert.match(text("cyr"), /12月の締めに入る分です。年末の棚卸しの金額に入れます。$/);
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
    assert.ok(d.activeElement === $("go"));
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
    // 1 行を取るのは答えの文だけで、「はい・いいえ」は問いと並ぶ（D-220 の 5）
    const whole = [...$("cyr").children].map((e) => /100%/.test(w.getComputedStyle(e).flex));
    eq(whole, [false, false, true]);
    say("year", "yes");
    assert.match(text("cyr"), /11月までの分なので、年内払いです。年末の棚卸しの金額に入れます。$/);
    say("year", "no");
    assert.match(text("cyr"), /12月分なので、翌年払いです。年末の棚卸しの金額には入れません。$/);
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
  },
  /** 仕入れで打った売価。値札のボタンを押したときに、今の売価と原価に比べる */
  price() {
    const white = "コットン糸 白";
    receiving();
    row("rows", "白");
    cost(320);
    press("pane", "売価を変える");
    for (const v of ["", 0]) {
      type(v);
      tag();
      assert.match(text("pane"), /売価を打つ/);
    }
    type(500); // 同じ金額なら、レジは変わらない
    tag();
    assert.match(text("pane"), /値札を500円にしました/);
    press("pane", "選び直す");
    press("pane", "売価を変える");
    for (const [v, t] of [
      [250, /^売価が今の半分以下。売価が原価の320円より安い/],
      [319, /^売価が原価の320円より安い/],
      [1000, /^売価が今の2倍/],
    ]) {
      type(v);
      tag(t);
      click($("cstop"));
      eq(typed(), `${v}`); // 打った売価は残る
    }
    tag(/今の2倍/);
    eq([text("cdlgt"), text("cgo"), text("csum")], ["この売価に変えますか", "これで変える", ""]);
    eq(line(white).slice(0, 4), ["500円", "1,000円", "310円", "320円"]);
    ok();
    left(0);
    ok(); // もう一度押すと外れる
    left(1);
    ok();
    click($("cstop"));
    type(1040); // 出る文は同じ「2倍」でも、値が違えば外れる
    tag(/今の2倍/);
    click($("cstop"));
    type(1000);
    press("pane", "値札を貼った");
    left(0);
    click($("cstop"));
    priced(white, 500); // 決めるまで、商品もレジも変わらない
    rename(white, 2900000000999); // 番号だけを直しても、確かめ直す
    at("白");
    tag(/今の2倍/);
    ok();
    click($("cstop"));
    // 原価を直すと、売価を変えるかを聞き直し、欄に打った売価が残る。「合っている」は外れている
    cost(330);
    assert.match(text("pane"), /500円のまま売る/);
    press("pane", "売価を変える");
    eq(typed(), "1000");
    tag(/今の2倍/);
    click($("cstop"));
    type(999); // 打ち直せば、窓を出さずに決まる
    tag();
    assert.match(text("pane"), /値札とレジを999円にしました/);
    priced(white, 999);
    // 「在庫に入れる」では、売価の変更は見せず、今の売価が原価より安い商品だけを止める
    at("青");
    cost(510);
    press("pane", "500円のまま売る");
    click($("go"));
    left(2);
    assert.match(line("コットン糸 青").at(-1), /^売価が原価の510円より安い/);
    assert.doesNotMatch(line(white).at(-1), /売価/);
    ok();
    left(1);
    click($("cstop"));
    rename("コットン糸 青", 2900000000998);
    at("青");
    look("go", 2);
    press("pane", "選び直す");
    press("pane", "売価を変える"); // これから替える行は、値札のボタンで確かめる
    look("go", 1);
    press("pane", "選び直す");
    look("go", 2);
    // 仕入れで打った売価は、値札を替えるまで、ほかの画面にもレジにも出ない
    const blue = "コットン糸 青";
    change(700);
    priced(blue, 500);
    // ほかの画面で、打った売価と同じ値に決め直しても、選び直す・打ち直す・消すで変わらない
    goods(blue); // 在庫が無いと、替える値札も無い
    press("gpane", "在庫数を直す");
    put($("gpane").querySelector("[data-job]"), 1);
    click($("ggo"));
    sell(blue, 520);
    sell(blue, 700);
    at("青");
    eq(typed(), "700");
    press("pane", "選び直す");
    assert.match(text("pane"), /売価700円/);
    change(240);
    press("pane", "選び直す");
    priced(blue, 700, "500円のまま");
    at("青");
    press("pane", "売価を変える");
    eq(typed(), "700");
    type(700);
    nav("商品");
    tags();
    yes($);
    eq(tagged(), [
      "1商品の値札を替えましたレジも変わりました。今のレジ新しい値札新しいレジコットン糸 青500円700円700円",
      "16商品、ほかに廃番1",
    ]);
    at("青");
    eq(typed(), "700");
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
    eq(typed(), "220");
    press("pane", "この商品を消す"); // 後に打った方から消す
    priced(zip, 150);
    at("ファスナー");
    eq(typed(), "180");
    // 売価を打った後に原価を直しても、元の原価に戻しても、打った売価は行にだけ残る
    for (const [v, n] of [
      [90, 99],
      [1500, 98],
      [1500, 102],
    ]) {
      type(v);
      cost(n);
      look("go", 1);
      priced(zip, 150);
      at("ファスナー");
      if (n === 102) break; // 元の原価に戻ると、聞くことが無い
      press("pane", "売価を変える");
      eq(typed(), `${v}`);
    }
    assert.doesNotMatch(text("pane"), /売価を変える/);
    // 選び直すと、打った売価は使わない
    cost(99);
    press("pane", "150円のまま売る");
    press("pane", "選び直す");
    press("pane", "売価を変える");
    eq(typed(), "150");
  },
  /** 値札を替える順。先に替える、入れた後に替える、ほかの画面で決め直してから替える */
  tagged() {
    const zip = "ファスナー 20cm 紺";
    const told = (t) => assert.match(text("pane"), t);
    const receive = (n) => {
      click($("go"));
      left(n);
      assert.doesNotMatch(line(zip).at(-1), /売価/);
      if (n) say("year", "no");
      click($("cgo"));
      told(/在庫に入れました/);
    };
    // 商品の画面で原価を前の値に戻すと、原価の知らせも、売価を決め直す所も出ない
    at("ファスナー");
    change(160);
    for (const [v, n] of [
      [90, 0],
      [98, 1],
    ]) {
      edit(zip, "rcost", v);
      at("ファスナー");
      eq(/値札がまだ/.test(text("rows")), !!n);
      eq(/原価が|値札/.test(text("pane").replace("原価が違う", "")), !!n);
      click($("go"));
      eq(/原価が90円から98円に上がった/.test(line(zip).at(-1)), !!n);
      click($("cstop"));
    }
    press("pane", "選び直す");
    // 入れてから、並べる時に替える。打ち間違いは、替えるときに止まる
    change(1500);
    receive(1);
    nav("ホーム");
    assert.match(text("todo"), /ファスナー 20cm 紺は、値札がまだ/);
    priced(zip, 150);
    at("ファスナー");
    tag(/^売価が今の10倍/);
    click($("cstop"));
    priced(zip, 150);
    at("ファスナー");
    type(160);
    tag();
    told(/値札とレジを160円にしました/);
    priced(zip, 160);
    // 数を足してもう一度入れても、決めた売価は聞かない
    at("ファスナー");
    put($("rows").querySelectorAll("input")[3], 11);
    receive(0);
    // 先に替えてから入れる。止められても、合っていれば決まる
    second();
    cost(101);
    change(1600);
    tag(/^売価が今の10倍/);
    ok();
    click($("cgo"));
    told(/値札とレジを1600円にしました/);
    // 替えた後にまた打っても、「在庫に入れる」では何も言わず、商品は替えた売価のまま
    press("pane", "選び直す");
    change(160);
    click($("go"));
    left(0);
    assert.doesNotMatch(line(zip).at(-1), /売価/);
    click($("cgo"));
    press("pane", "この仕入れを取り消す");
    priced(zip, 1600);
    fail(); // 保存に失敗しても、もう一度保存で同じに入る
    at("ファスナー", "さくら手芸");
    click($("go"));
    click($("cgo"));
    click($("lostdo"));
    told(/在庫に入れました/);
    priced(zip, 1600);
    at("ファスナー", "さくら手芸");
    tag(/^売価が今の半分以下/); // 入れた後でも、今の売価と比べる
    ok();
    click($("cgo"));
    priced(zip, 160);
    // ほかの画面で決め直しても、仕入れの文は、その行で決めた売価を言う
    sell(zip, 520);
    at("ファスナー", "さくら手芸");
    told(/値札とレジを160円にしました/);
    // 打った後に、商品の画面か一括変更で決め直したら、決め直した売価と比べる
    for (const [v, set] of [
      [150, () => sell(zip, 150)],
      [
        520,
        () => {
          reprice(zip, 520);
          click($("xgo"));
          yes($, 1);
        },
      ],
    ]) {
      at("ファスナー", "さくら手芸");
      press("pane", "選び直す");
      change(200);
      set();
      at("ファスナー", "さくら手芸");
      tag(v === 520 && /^売価が今の半分以下/);
      if (v === 520) eq(line(zip).slice(0, 2), ["520円", "200円"]);
      else priced(zip, 200);
    }
    click($("cstop"));
    // 数えた商品の売価が原価より安いと、2 つ聞く。どちらから答えても、もう 1 つは消えない
    count(zip, 14);
    at("ファスナー", "さくら手芸");
    cost(600);
    press("pane", "520円のまま売る");
    put($("rows").querySelector("input"), 5);
    click($("go"));
    left(2);
    say(0, "yes");
    ok();
    left(0);
    say(0, "no");
    left(0);
    click($("cstop"));
    // 選び直すと、レジの売価でなく、商品の売価に戻る。値札のボタンも、レジの売価とは比べない
    sell("コットン糸 白", 520);
    at("白");
    cost(320);
    change(5000);
    press("pane", "選び直す");
    told(/売価520円/);
    change(1000);
    tag();
    told(/値札とレジを1000円にしました/);
    // つながらない間は、違う金額でも同じ金額でも、レジも替えたとは言わない
    conf("レジとのつながり", "見本：つながらないとき");
    for (const v of [1000, 1100]) {
      at("白");
      press("pane", "選び直す");
      change(v);
      tag();
      told(new RegExp(`値札を${v}円にしました`));
    }
    priced("コットン糸 白", 1100, "1000円のまま");
    conf("レジとのつながり", "見本：つながった");
    priced("コットン糸 白", 1100);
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
    nothing();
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
  },
  /** 売価が空の商品の一括変更。比べる売価が無いので、原価とだけ比べる */
  blank() {
    receiving(); // 空の売価は、原価と比べない。0円は比べる
    put($("bq"), "2900000000011");
    enter($("bq"));
    look("go", 2);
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
    const more = (name, price) => ["", name, "みどり糸", price, 50, "m", "毛糸", 1.15];
    fill([tape, more("安いひも", 30), more("直すひも", 100), wool("", "新しい糸", 500, 300)]);
    click($("kgo"));
    click($("go"));
    left(4); // 0円・114円の商品と、30円で原価 50円の新しい商品は、原価より安いので止まる
    eq(line("巻尺")[3], "58円");
    click($("cstop"));
    // 新しい商品には、貼り替える値札が無い。打った売価が、そのまま登録する売価になる
    const fresh = (name, c, v) => {
      row("rows", name);
      cost(c);
      change(v);
    };
    fresh("安いひも", 60, 100);
    assert.doesNotMatch(text("pane"), /値札/);
    fresh("直すひも", 120, 160);
    fresh("巻尺", 60, 55);
    fresh("新しい糸", 310, "");
    const news = () => ["安いひも", "直すひも", "巻尺", "新しい糸"].map((n) => line(n).at(-1));
    click($("go"));
    left(4); // 巻尺の 55円は、原価の 60円より安い
    eq(news(), [
      "新しい商品。売価100円原価が50円から60円に上がった",
      "新しい商品。売価160円原価が50円から120円に上がった",
      "売価が原価の60円より安い合っている新しい商品。売価55円原価が50円から60円に上がった",
      "新しい商品。売価—原価が300円から310円に上がった新しい売価がまだ",
    ]);
    click($("cstop"));
    press("pane", "決める");
    assert.match(text("pane"), /売価を打つ/);
    type(550);
    press("pane", "決める");
    assert.match(text("pane"), /550円のまま売ります/);
    row("rows", "巻尺");
    press("pane", "選び直す");
    change(230);
    // 仕入れを消して元に戻しても、原価を直したときと同じく、売価も残る
    click($("bdel"));
    click($("bundo"));
    receiving();
    assert.doesNotMatch(text("rows"), /値札がまだ/);
    click($("go"));
    left(3);
    const all4 = [100, 160, 230, 550];
    eq(
      news().map((t) => +/売価(\d+)円/.exec(t)[1]),
      all4,
    );
    yes($, 3);
    press("pane", "この仕入れを取り消す"); // 取り消しても、打った売価は残る
    click($("go"));
    yes($, 2);
    for (const [k, name] of ["安いひも", "直すひも", "巻尺", "新しい糸"].entries())
      priced(name, all4[k], `${all4[k]}円原価`);
    nav("ホーム");
    assert.doesNotMatch(text("todo"), /値札がまだ/);
    at("巻尺"); // 店の商品になった後は、値札のボタンで替える
    assert.match(text("pane"), /230円のまま売ります/);
    press("pane", "選び直す");
    change(560);
    tag(/^売価が今の2.4倍/);
    click($("cstop"));
    // 名と JAN が同じ登録しかけの商品（130円）があっても、候補で見せた商品（210円）が入る
    const draft = (jan, name) => {
      receiving();
      click($("bnew"));
      fill([[jan, name, "みどり糸", 100, 50, "m", "毛糸", 1.15]]);
      click($("kgo"));
      row("rows", name);
      cost(60);
      change(130);
      press("pane", "決める");
    };
    const picked = () => assert.match(text("pane"), /入荷前1\s*届いた数—売価210円原価80円/);
    const listed = (jan) => {
      nav("商品");
      const v = [...$("list").children].map((r) => r.textContent.split(jan)[1]?.trim());
      return v.filter(Boolean);
    };
    const [a, b] = [2900000000777, 2900000000778];
    draft(a, "消すひも");
    press("pane", "この商品を消す");
    single(a, "消すひも");
    goods("消すひも");
    press("gpane", "廃番");
    receiving();
    put($("bq"), "消すひも");
    press("pane", "廃番をやめて足す");
    picked();
    press("pane", "この商品を消す");
    put($("bq"), "消すひも");
    press("pane", "消すひも");
    picked();
    put($("rows").querySelector(".cur input"), 2);
    click($("go"));
    yes($);
    eq(listed(a), ["3個210円"]);
    draft(b, "残すひも");
    single(b, "残すひも");
    receiving();
    click($("go"));
    yes($);
    eq(listed(b), ["1.15m130円", "1個210円"]);
    second();
    put($("bq"), "残すひも"); // 名も JAN も同じ 2 つが候補に並ぶ
    click($("pane").querySelectorAll("button")[1]);
    picked();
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
    /** 窓と結果の、1 行ずつの名・売価・店の数 */
    const asked = all("tbody tr:not(.part)").map((r) => [0, 2, 4].map((k) => r.children[k]));
    const cells = (v) => v.map((r) => r.map((c) => c.textContent));
    const want = cells(asked);
    click($("cgo"));
    assert.match(text("kdone"), /^40商品を登録しました残りの1行へ/);
    eq(cells([...$("kdone").querySelectorAll("tbody tr")].map((r) => [...r.children])), want);
    eq([want.length, want.at(-1)], [40, ["見本糸 36番", "500円", "1玉"]]);
    fail(); // 失敗した後に、窓に出ない JAN を直しても、窓からやり直す
    paste([wool(12345670, "番号の糸", 500, 300)]);
    click($("kgo"));
    click($("cgo"));
    eq($("lost").hidden, false);
    put($("klist").querySelector("[data-c=jan]"), 87654321);
    click($("lostdo"));
    left(0);
    click($("cgo"));
    // 数のマイナスは、直す行。空と 0 は、そのまま登録できる
    const some = (name, n) => [...wool("", name, 500, 300).slice(0, -1), n];
    paste([some("引く糸", -2), some("空の糸", ""), some("無い糸", 0)]);
    click($("kgo"));
    eq([all("tbody tr").length, text("cleft")], [2, "直す行が1つ残ります。"]);
    click($("cstop"));
    put($("klist").querySelector("[data-c=qty]"), 2);
    click($("kgo"));
    eq([all("tbody tr").length, text("cleft")], [3, ""]);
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
    nothing();
    nav("商品を登録");
    press("gpane", "CSVから取り込む");
    row("ilist", "20cm 白");
    press("ipane", "売価が違う");
    click($("igo"));
    left(0);
    assert.match(parts().join(), /売価を変える商品.*新しい商品|新しい商品.*売価を変える商品/);
    assert.match(text("cleft"), /取り込まずに残します/);
    click($("cstop"));
    const zip = "ファスナー 20cm 白";
    const csv = () => {
      nav("商品を登録");
      press("gpane", "CSVから取り込む");
      click($("igo"));
    };
    sell(zip, 200); // 止めない値下げは、知らせる
    csv();
    left(0);
    eq(line(zip), ["200円", "160円", "98円", "104円", "売価が下がる"]);
    click($("cstop"));
    sell(zip, 400);
    csv();
    left(1);
    assert.match(line(zip).at(-1), /^売価が今の半分以下/);
    ok();
    click($("cstop"));
    rename(zip, 2900000000987); // 店の商品の番号を直したら、確かめ直す
    csv();
    yes($, 1);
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
      nothing();
    }
    // 1 商品だけを探して絞りを外すと、一覧は同じでも、値札を替える操作はもう出ていない
    fail();
    nav("商品");
    put($("q"), "コットン糸 赤");
    tags();
    click($("cgo"));
    click($("nchips").querySelector("[data-off=ntag]"));
    nothing();
    priced("コットン糸 赤", 510, "500円のまま");
    // 窓を出さない保存も、同じ。商品と操作が失敗したときと同じなら、打ち替えた値でそのまま決まる
    const zip = "ファスナー 20cm 紺";
    const job = (act, v) => {
      press("gpane", act);
      put($("gpane").querySelector("[data-job], [data-cut=n]"), v);
    };
    for (const other of [
      () => {},
      () => job("廃棄・破損", 1),
      () => {
        put($("q"), "コットン糸 黒");
        job("売価を変える", 530);
      },
    ]) {
      fail();
      sell(zip, 180);
      press("gpane", "やめる");
      other();
      nothing();
    }
    fail();
    sell(zip, 180);
    put($("gpane").querySelector("[data-job]"), "");
    nothing();
    eq([stock(zip), stock("コットン糸 黒")], ["3本", "2玉"]);
    for (const [name, price] of [
      [zip, 150],
      ["コットン糸 黒", 500],
    ])
      priced(name, price);
    for (const name of ["コットン糸 赤", "コットン糸 白"]) priced(name, 510, "500円のまま");
    // 値札がまだの商品に絞っていても、1 商品の操作を開いている間は、値札をまとめて替えるボタンに替わらない
    for (const [act, v, bad] of [
      ["売価を変える", 550, ""],
      ["売価を変える", 550, 510],
      ["廃棄・破損", 1, 2],
      ["在庫数を直す", 4, 1],
    ]) {
      fail();
      goods("コットン糸 赤");
      yet();
      job(act, v);
      click($("ggo"));
      put($("gpane").querySelector("[data-job]"), bad);
      nothing();
      eq($("ggo").hidden, true);
      press("gpane", "やめる");
      eq([$("ggo").hidden, text("ggo")], [false, "全部の値札を替えた"]);
    }
    fail();
    sell("コットン糸 白", 520);
    again("gwill", /コットン糸 白を520円にしました/);
    fail();
    sell("コットン糸 白", 520);
    put($("gpane").querySelector("[data-job]"), 530);
    again("gwill", /コットン糸 白を530円にしました/);
    // ばらす・仕入れに足すだけの登録・登録の内容を直す
    const big = "Dカン 15mm 10個入り";
    sell(big, 910);
    const cut = () => {
      fail();
      goods(big);
      yet(); // やめると、同じボタンが「全部の値札を替えた」に替わる
      job("ばらして", 1);
      put($("gpane").querySelector('[data-cut="0"]'), 10);
      eq($("ggo").hidden, false);
      click($("ggo"));
    };
    cut();
    press("gpane", "やめる");
    nothing();
    cut();
    again("gpane", /今日 ばらした−1/);
    const add = () => {
      fail();
      receiving();
      put($("bq"), "足す糸");
      press("pane", "＋ 新しい商品");
      fill([wool("", "足す糸", 500, 300)]);
      click($("kgo"));
    };
    add();
    click($("klist").querySelector("[data-del]"));
    nothing();
    add();
    again("rows", /足す糸/);
    fail(); // 登録に失敗した後に、もう店にある商品を見て、その内容を直しかけた
    goods(zip);
    nav("商品を登録");
    press("gpane", "1つずつ登録");
    click($("rgo"));
    put($("rjan"), "2900000000007");
    press("rpane", "その商品を見る");
    press("gpane", "登録の内容を直す");
    put($("rcost"), 96);
    nothing();
    fail();
    goods(zip);
    press("gpane", "登録の内容を直す");
    put($("rcost"), 97);
    click($("rgo"));
    again("gpane", /原価（税抜）97円/);
    sell("コットン糸 白", 510);
    tags();
    left(0);
    eq($("cdlg").className, "slim");
    eq(line("コットン糸 赤"), ["1玉", "500円", "510円", "510円"]);
    assert.match(text("cyr"), /レジの売価も/);
    yes($);
    sell("コットン糸 赤", 300);
    conf("見本の場面", "レジと違う値段が多いとき");
    // 食い違いが残る商品は、値札を替えてもレジへ送らない
    sell("コットン糸 黒", 530);
    put($("q"), "コットン糸 黒");
    tags();
    eq([$("cyr").hidden, line("コットン糸 黒")], [true, ["2玉", "520円", "530円", "520円"]]);
    yes($);
    eq(tagged(), [
      "1商品の値札を替えました今のレジ新しい値札新しいレジコットン糸 黒520円530円520円",
      "1商品",
    ]);
    nav("ホーム");
    click($("todo").querySelector("[data-go=link]"));
    click($("lgo"));
    left(1);
    eq(
      all("thead th").map((x) => x.textContent),
      ["商品", "今のレジ", "アプリの売価", "新しいレジ", "確かめること"],
    );
    eq(line("コットン糸 赤").slice(0, 3), ["320円", "300円", "320円"]); // 値札がまだなので、レジは変わらない
    eq(line("コットン糸 白").slice(0, 3), ["530円", "510円", "510円"]);
    assert.match(line("コットン糸 赤").at(-1), /売価が原価の310円より安い/);
    yes($, 1);
    // 全部は届いていないので、全部合ったとは言わない
    const told = () => ["lwill", "lnow", "lpane"].map(text);
    const chosen = (sent, rows) =>
      `アプリの売価を選びました${sent}ホームへ取り消す今のレジアプリの売価新しいレジ${rows}`;
    eq(told(), [
      "",
      "",
      chosen(
        "レジの5商品が変わりました。",
        "コットン糸 赤320円300円320円コットン糸 青520円500円500円コットン糸 白530円510円510円コットン糸 黒520円530円530円コットン糸 生成り520円500円500円Dカン 15mm120円100円100円",
      ),
    ]);
    priced("コットン糸 赤", 300, "320円のまま");
    press("gpane", "替えた");
    conf("レジとのつながり", "見本：つながらないとき");
    conf("見本の場面", "レジと違う値段が多いとき");
    click($("lgo"));
    left(1);
    eq(line("コットン糸 白").slice(0, 3), ["530円", "510円", "530円"]); // つながらない間は、どれも変わらない
    yes($, 1);
    eq(told(), [
      "",
      "",
      chosen(
        "レジには、つながると届きます。",
        "コットン糸 赤320円300円320円コットン糸 青520円500円520円コットン糸 白530円510円530円コットン糸 黒550円530円550円コットン糸 生成り520円500円520円",
      ),
    ]);
    priced("コットン糸 白", 510, "530円のまま");
    conf("レジとのつながり", "見本：つながった");
    priced("コットン糸 白", 510);
    // もうレジと同じ金額の商品は、変わったと数えない
    conf("見本の場面", "レジと違う値段が多いとき");
    sell("コットン糸 赤", 320);
    nav("ホーム");
    click($("todo").querySelector("[data-go=link]"));
    click($("lgo"));
    eq(line("コットン糸 赤").slice(0, 3), ["320円", "320円", "320円"]);
    yes($);
    eq(told(), [
      "",
      "全部合いました。",
      chosen(
        "レジの4商品が変わりました。",
        "コットン糸 赤320円320円320円コットン糸 青520円500円500円コットン糸 白530円510円510円コットン糸 黒550円530円530円コットン糸 生成り520円500円500円",
      ),
    ]);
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
      nothing();
    }
    click($("tzerob"));
    const names = [...$("tlist").children].map((r) => r.dataset.name);
    for (const n of names)
      click([...$("tlist").children].find((r) => r.dataset.name === n).querySelector("button"));
    click($("tgo"));
    const full = all("[data-ok]").length;
    assert.ok(full > 1 && full < names.length);
    left(full);
    eq(line("巻尺").slice(0, 3), ["1.15m", "0", "58円"]);
    for (let k = 0; k < full; k++) ok(k);
    left(0);
    click($("cgo"));
    assert.match(text("tpane"), new RegExp(`${names.length}商品を在庫なしに`));
    const close = () => {
      fail();
      nav("棚卸し");
      click($("tgo"));
      click($("tgo"));
    };
    close();
    press("tpane", "まだ終えない");
    nothing();
    close();
    again("tpane", /この額で終えました/);
  },
};
SCENES[Object.keys(SCENES)[process.env.SEED]]();
assert.doesNotMatch(d.body.textContent, /undefined|NaN|Infinity|∞|null/);
process.exit(0);

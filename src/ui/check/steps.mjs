// 検査 19 本と乱数が通らない操作を、決まった順に流す。record.mjs と組にして、下絵と移植を比べる。
import assert from "node:assert";
import { yes } from "./yes.mjs";
import { open } from "./open.mjs";

const dept = "手芸等材料";
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

const HOUSE = "12月22日";
const ZIP = "ファスナー";

{
  // 売価の欄を空にしたまま、原価を直す
  const { $, nav, press, row, put } = await open();
  nav("仕入れ");
  row("blist", HOUSE);
  row("rows", ZIP);
  press("pane", "売価を変える");
  assert.ok(!$("pane").querySelector(".ask label"), "「円」を押すと、売価の欄に入る");
  put($("pane").querySelector("[data-price]"), "");
  press("pane", "原価が違う");
  put($("pane").querySelector("[data-cost]"), 100);
  press("pane", "決める");
  assert.match($("pane").textContent, /円のまま売る/);
}

/** 仕入れから「まとめて登録」を開き、商品を 1 行打つ */
function typeNew({ $, click, nav, row, put, w }) {
  nav("仕入れ");
  row("blist", HOUSE);
  click($("bnew"));
  const box = (c) => $("klist").querySelector(`tr [data-c=${c}]`);
  for (const [c, v] of Object.entries({
    maker: "新しい糸",
    name: "しんぴん",
    price: 300,
    cost: 200,
    qty: 2,
  }))
    put(box(c), v);
  box("dept").value = dept;
  box("dept").dispatchEvent(new w.Event("change", { bubbles: true }));
}
{
  // レジの売価がまだ無い商品で、売価の選び直しをする
  const page = await open();
  const { $, click, press, row, put } = page;
  typeNew(page);
  click($("kgo"));
  row("rows", "しんぴん");
  press("pane", "原価が違う");
  put($("pane").querySelector("[data-cost]"), 250);
  press("pane", "決める");
  press("pane", "売価を変える");
  press("pane", "決める"); // 登録しかけの商品には、値札のボタンが無い
  press("pane", "選び直す");
  assert.match($("pane").textContent, /売価.*円/);
}
{
  // 打ちかけの登録を残して、元の仕入れを消す。続きは仕入れでなく、店の商品として登録する
  const page = await open();
  const { $, click, nav, press } = page;
  typeNew(page);
  press("trail", "みどり糸店");
  click($("bdel"));
  nav("ホーム");
  click($("todo").querySelector('[data-go="bulk"]'));
  click($("kgo"));
  yes($);
  assert.match($("kdone").textContent, /登録しました/);
  nav("取引先"); // 表に打った、新しいメーカーが増えている
  assert.match($("vlist").textContent, /新しい糸/);
}
{
  // 売価を変えた商品の値札を、仕入れの側で替える
  const { $, click, nav, press, row, put } = await open();
  nav("商品");
  row("list", ZIP);
  assert.ok($("gpane").querySelector("[data-act=price]"));
  click($("gpane").querySelector("[data-act=price]"));
  put($("gpane").querySelector("[data-job]"), 170);
  click($("ggo"));
  const name = $("gpane").querySelector("h2").textContent;
  nav("仕入れ");
  row("blist", HOUSE);
  $("rows")
    .querySelectorAll("tr")
    .forEach((r) => {
      if (
        name ===
        `${r.children[0].textContent} ${r.children[1].textContent} ${r.children[2].textContent}`
      )
        click(r.children[0]);
    });
  assert.equal($("pane").querySelector("h2").textContent, name);
  press("pane", "売価を変える");
  press("pane", "値札を貼った");
  nav("ホーム");
}
{
  // 続けて 2 回押しても、確かめを飛ばさず、2 回は刷らない
  const { $, click, nav } = await open();
  nav("棚卸し");
  for (const n of [1, 2]) click($("tgo"), n);
  nav("在庫の履歴");
  click($("wpaper"));
  for (const n of [1, 2]) click($("pprint"), n);
  nav("売上");
  for (const n of [1, 2, 1, 2]) click($("sgo"), n);
}
{
  // 暦の日を続けて 2 回押すと、その日を開く
  const { w, $, click, nav } = await open();
  nav("売上");
  click($("smonth"));
  const day = $("cal").querySelector("[data-d]");
  const at = day.dataset.d;
  click(day);
  $("cal")
    .querySelector(`[data-d="${at}"]`)
    .dispatchEvent(new w.MouseEvent("dblclick", { bubbles: true }));
  assert.ok($("cal").hidden);
}
{
  // 商品の右の面で、打って Enter を押す。ばらしたのを取り消す
  const { $, click, nav, press, row, put, enter } = await open();
  const box = (name) => $("gpane").querySelector(`[data-${name}]`);
  nav("商品");
  row("list", "15mm 10個入り");
  press("gpane", "廃棄・破損");
  enter(box("job"));
  put(box("job"), 1);
  enter(box("job"));
  press("gpane", "やめる");
  press("gpane", "売価を変える");
  put(box("job"), 800);
  enter(box("job"));
  press("gpane", "やめる");
  press("gpane", "知らせる数を変える");
  enter(box("lown"));
  press("gpane", "やめる");
  press("gpane", "備考を書く");
  put(box("note"), "棚の奥");
  enter(box("note"));
  press("gpane", "この備考にする");
  press("gpane", "ばらして");
  enter(box("cut"));
  put($("gpane").querySelector('[data-cut="0"]'), 10);
  enter(box("cut"));
  click($("ggo"));
  press("gpane", "今の変更を取り消す");
  // 原価を戻したのを取り消す
  row("list", "2cm");
  press("gpane", "元の150円に戻す");
  press("gpane", "今の変更を取り消す");
  assert.match($("gpane").textContent, /今回だけ/);
  // 直した記録を履歴で取り消すと、商品の「今の変更を取り消す」も消える
  press("gpane", "在庫数を直す");
  put(box("job"), 3);
  click($("ggo"));
  press("gpane", "在庫の履歴を見る");
  press("wpane", "この記録を取り消す");
  nav("商品");
  assert.doesNotMatch($("gpane").textContent, /今の変更を取り消す/);
}
{
  // CSV の右の面で、打って Enter を押す。最後の 1 つを決めると、取り込むボタンへ移る
  const { d, $, click, nav, press, row, put, enter } = await open();
  nav("商品");
  click($("more"));
  press("gpane", "CSVから取り込む");
  nav("ホーム");
  click($("todo").querySelector("[data-go=file]"));
  press("ipane", "同じ商品");
  enter($("ipane").querySelector("button")); // ボタンの上の Enter は、欄の Enter と分ける
  press("ipane", "次の商品へ");
  press("ipane", "ほかの大きさ");
  put($("ipane").querySelector("[data-kind]"), "7号");
  enter($("ipane").querySelector("[data-kind]"));
  press("ipane", "次の商品へ");
  press("ipane", "売価が違う");
  press("ipane", "次の商品へ");
  put($("ipane").querySelector("[data-fprice]"), "");
  enter($("ipane").querySelector("[data-fprice]"));
  put($("ipane").querySelector("[data-fprice]"), 120);
  enter($("ipane").querySelector("[data-fprice]"));
  assert.ok(d.activeElement === $("igo"));
  // ホームから開き直すと、取り込んだ後に商品へ移っても、道筋で CSV へ戻れる
  const goods = (name) => {
    click($("ibye"));
    put($("q"), name);
  };
  const back = () => press("trail", "商品一覧.csv");
  click($("igo"));
  yes($);
  goods("丸ゴム 白");
  back();
  press("ipane", "取り込みを取り消す");
  click($("igo"));
  yes($);
  row("ilist", "白500円"); // 取り込まない「コットン糸 白」。右に、店の在庫が出る
  goods("コットン糸 白");
  press("gpane", "在庫数を直す");
  put($("gpane").querySelector("[data-job]"), 9);
  click($("ggo"));
  back();
  assert.match($("ipane").textContent, /9玉/);
  row("ilist", "20cm 白");
  nav("商品を登録"); // もう決める物が無いので、「商品へ戻る」へ移る
  press("gpane", "CSVから取り込む");
  assert.ok(d.activeElement === $("ibye"));
}
{
  // 1つずつ登録で、もう店にある番号を「別の商品」にし、メーカーを Enter で選ぶ・足すのをやめる
  const { $, click, nav, press, put, enter } = await open();
  const maker = (text) => {
    click($("rmk"));
    put($("rpane").querySelector("[data-mq]"), text);
  };
  nav("商品");
  click($("more"));
  press("gpane", "1つずつ登録");
  put($("rjan"), "2900000000006");
  press("rpane", "別の商品");
  maker("みどり糸");
  enter($("rpane").querySelector("[data-mq]"));
  assert.equal($("rmk").textContent, "みどり糸");
  maker("新しい糸");
  press("rpane", "＋ 新しいメーカー「新しい糸」");
  press("rpane", "やめる");
}
{
  // 問屋の統合を取り消すと、その問屋の仕入れも戻る
  const { w, $, click, nav, press, row, put, enter } = await open();
  nav("取引先");
  click($("vh"));
  press("vpane", "ほかの問屋をここへ統合する");
  click($("vpane").querySelector("[data-act=vto]"));
  press("vpane", "統合する");
  press("vpane", "統合を取り消す");
  // 残したほうの締め日が空なら、消えたほうを引き継ぐ。取り消すと空に戻る（D-209 の 3）
  const close = () => $("vpane").querySelector("[aria-pressed=true]").textContent;
  row("vlist", "さくら手芸");
  press("vpane", "締め日なし");
  press("vpane", "ほかの問屋をここへ統合する");
  click($("vpane").querySelector("[data-act=vto]"));
  press("vpane", "統合する");
  assert.equal(close(), "20日");
  enter($("vpane").querySelector("[data-vr]")); // 名を変えずに Enter を押しても、取り消すボタンは効いたまま
  press("vpane", "統合を取り消す");
  assert.equal(close(), "締め日なし");
  row("vlist", "みどり糸店");
  assert.equal(close(), "20日");
  // 「問屋なし」という問屋は作れない。探していた字に合わない名へ直すと、探す字を消して、一覧にも出す
  click($("vadd"));
  put($("vpane").querySelector("[data-vn]"), "問屋なし");
  press("vpane", "足す");
  assert.equal($("vpane").querySelector(".err").textContent, "この名前は使えません");
  // 探しても、右の面が替わらなければ、打ちかけの名は残る
  put($("vq"), "みどり");
  assert.equal($("vpane").querySelector("[data-vn]").value, "問屋なし");
  put($("vq"), "");
  press("vpane", "やめる");
  row("vlist", "さくら手芸");
  // もう在る名を断られた後、元の名に戻すと、断った訳が消える
  for (const [name, why] of [
    ["みどり糸店", 1],
    ["さくら手芸", 0],
  ]) {
    put($("vpane").querySelector("[data-vr]"), name);
    enter($("vpane").querySelector("[data-vr]"));
    assert.equal($("vpane").querySelectorAll(".err").length, why);
  }
  put($("vpane").querySelector("[data-vr]"), "ＡＢ商店");
  put($("vq"), "手芸");
  enter($("vpane").querySelector("[data-vr]"));
  assert.deepEqual([$("vq").value, $("vlist").querySelector(".cur").dataset.name], ["", "AB商店"]);
  // 続けて押した 2 回目は、替わった中身のボタンに当たらない。左の行は、すぐ押せる
  const d = w.document;
  d.addEventListener("twice", () => {
    // この中の操作は、record.mjs の時計が進まない
    press("vpane", "ほかの問屋をここへ統合する");
    click($("vpane").querySelector("[data-act=vto]"));
    assert.ok(!$("vpane").querySelector("[data-act=vjoin]"));
    click($("vlist").querySelector("tr"));
    press("vpane", "月末");
  });
  d.dispatchEvent(new w.Event("twice"));
  assert.equal($("vpane").querySelector("h2").textContent, "みどり糸店");
  assert.equal(close(), "月末");
  nav("仕入れ");
}
{
  // 取引先を探して無ければ、前の相手を右に残さない。ほかの相手が見つかれば、その初めの相手を選ぶ
  const { $, click, nav, press, row, put } = await open();
  nav("取引先");
  const head = () => $("vpane").querySelector("h2").textContent;
  row("vlist", "みどり糸");
  press("vpane", "ほかのメーカーをここへ統合する");
  put($("vq"), "はな");
  assert.equal(head(), "はな服飾");
  put($("vq"), "<b>無い</b>");
  assert.equal($("vpane").textContent, "合うメーカーはありません<b>無い</b>");
  assert.equal($("vlist").textContent, "「<b>無い</b>」に合うメーカーはありません。");
  put($("vq"), "");
  assert.equal(head(), $("vlist").querySelector(".cur").dataset.name);
  put($("vq"), "無い");
  click($("vh"));
  assert.equal(head(), "みどり糸店");
  put($("vq"), "無い");
  assert.equal($("vpane").textContent, "合う問屋はありません無い");
  assert.equal($("vlist").textContent, "「無い」に合う問屋はありません。");
}
{
  // 棚に今ある数を打って Enter を押す
  const { $, nav, press, row, put, enter } = await open();
  nav("売上");
  row("slist", "13時20分");
  press("spane", "店の商品");
  enter($("spane").querySelector("[data-shelf]"));
  put($("spane").querySelector("[data-shelf]"), 2);
  enter($("spane").querySelector("[data-shelf]"));
}
{
  // 部門を足す。レジの商品を結び直し、登録の画面へ道筋で戻る
  const { $, nav, press, row, put } = await open();
  nav("設定");
  press("clist", "部門");
  put($("cpane").querySelector("[data-newd]"), "見本の部門");
  press("cpane", "＋ 新しい部門");
  assert.match($("cpane").textContent, /見本の部門/);
  press("clist", "レジとのつながり");
  press("cpane", "見本：初めてつなぐとき");
  press("cpane", "Squareにログインする");
  press("cpane", "この店につなぐ");
  press("lpane", "別の商品");
  row("llist", "はさみ");
  press("lpane", "レジだけに置く");
  press("trail", "設定"); // 合わせた後の残りの数が出る
  press("cpane", "レジの商品と合わせる");
  row("llist", "はさみ");
  press("lpane", "選び直す");
  row("llist", "丸ゴム（黒）"); // 値段の違う商品を結び、選び直す
  press("lpane", "同じ商品");
  row("llist", "丸ゴム（黒）");
  press("lpane", "選び直す");
  row("llist", "はさみ");
  press("lpane", "店の商品として登録");
  put($("rjan"), "2900000000006");
  press("rpane", "その商品を見る");
  press("trail", "1つずつ登録");
  assert.ok(!$("regist").hidden);
}
{
  // 2 番目の仕入れを消して「元に戻す」と、2 番目へ戻る
  const { $, click, nav, press, row, put, enter } = await open();
  const names = () => [...$("blist").children].map((r) => r.textContent).join("\n");
  nav("仕入れ");
  click($("bnewbox"));
  press("dlist", "さくら手芸");
  put($("bq"), "2900000000015"); // m で数える商品だけの仕入れ
  enter($("bq"));
  nav("仕入れ");
  const before = names();
  row("blist", "みどり糸店");
  click($("bdel"));
  assert.notEqual(names(), before);
  click($("bundo"));
  assert.equal(names(), before);
}
{
  // 保存に失敗した後、「もう一度保存」でなく、同じ所からもう一度保存する
  const { $, click, nav, press, row, put, enter } = await open();
  const fail = () => {
    nav("バックアップ");
    click($("upane").querySelector("[data-act=ufail]"));
  };
  fail();
  nav("商品");
  row("list", "5号");
  press("gpane", "在庫数を直す");
  put($("gpane").querySelector("[data-job]"), 3);
  for (const lost of [false, true]) {
    click($("ggo"));
    assert.equal($("lost").hidden, lost);
  }
  fail();
  nav("棚卸し");
  const box = $("tlist").querySelector("input");
  put(box, 4);
  for (const lost of [false, true]) {
    enter(box);
    assert.equal($("lost").hidden, lost);
  }
}
{
  // 番号の無い商品の原価を直し、決めた「知らせる数」を消す。登録した後に開き直すと、欄が空になっている
  const { $, w, click, nav, press, row, put } = await open();
  nav("商品");
  row("list", "2cm");
  press("gpane", "知らせる数を変える");
  press("gpane", "この数で知らせる");
  press("gpane", "登録の内容を直す");
  put($("rcost"), 160);
  put($("rlow"), "");
  click($("rgo"));
  assert.match($("gpane").textContent, /160円/);
  nav("商品を登録");
  press("gpane", "1つずつ登録");
  for (const n of [1, 2]) click($("rmk"), n);
  for (const [id, v] of Object.entries({ rjan: "2900000000777", rname: "しんぴん", rcost: 200 }))
    put($(id), v);
  put($("rprice"), 300);
  $("rdept").value = dept;
  $("rdept").dispatchEvent(new w.Event("change", { bubbles: true }));
  click($("rgo"));
  assert.match($("rpane").textContent, /登録しました/);
  nav("商品を登録");
  press("gpane", "1つずつ登録");
  assert.equal($("rname").value, "");
}
{
  // 廃番の商品を履歴から見る。同じ日の税率を 2 度決める
  const { $, click, nav, press, row, put } = await open();
  nav("商品");
  row("list", ZIP);
  press("gpane", "廃番");
  press("gpane", "在庫の履歴を見る");
  press("wpane", "この商品を見る");
  assert.equal($("ngone").value, "all");
  nav("売上");
  row("slist", "13時20分");
  press("spane", "取り寄せの商品");
  nav("設定");
  press("clist", "消費税の率");
  for (const [rate, from] of [
    [8, "2027-04-01"],
    [12, "2027-04-01"],
    [9, "2027-01-01"],
    [11, "2026-12-25"], // 今月の途中から変わる率。月の紙に、2 つの率が出る
  ]) {
    put($("cpane").querySelector("[data-rate]"), rate);
    put($("cpane").querySelector("[data-from]"), from);
    press("cpane", "この日から変える");
  }
  nav("売上");
  click($("smonth"));
  click($("sgo"));
  assert.match($("paper").textContent, /11%の売上.*10%の売上/);
}
{
  // 右の面・道筋・窓の、ボタンでない所を押す。決めた物も、焦点も動かない
  const { d, $, click, nav, press } = await open();
  const text = () => {
    for (const e of d.querySelectorAll("main:not([hidden]) .pane:not([hidden]) h2")) click(e);
    click($("trail").querySelector("h1"));
  };
  for (const b of [...d.querySelectorAll("nav button")].map((x) => x.textContent.trim())) {
    nav(b);
    text();
  }
  for (const way of ["1つずつ登録", "CSVから取り込む"]) {
    nav("商品を登録");
    press("gpane", way);
    text();
  }
  nav("設定");
  press("clist", "見本の場面");
  press("cpane", "レジと違う値段が多いとき");
  text();
  nav("仕入れ");
  click($("bnewbox"));
  click($("dlist").querySelector("p"));
  press("dlg", "やめる");
  nav("売価の一括変更");
  click($("xopenlist"));
  click($("pgrid"));
}
{
  // 商品の右の面で、足りない数・多すぎる数を打つ。前のばらし方から割り切れない数になる
  const { w, $, click, nav, press, row, put, enter } = await open();
  const box = (name) => $("gpane").querySelector(`[data-${name}]`);
  const pick = (id, v) => {
    $(id).value = v;
    $(id).dispatchEvent(new w.Event("change", { bubbles: true }));
  };
  nav("商品");
  row("list", "15mm 10個入り");
  press("gpane", "知らせる数を変える");
  put(box("lown"), 99999);
  press("gpane", "この数で知らせる");
  press("gpane", "やめる");
  press("gpane", "ばらして");
  put(box("cut"), 2);
  put(box('cut="0"'), 99999);
  put(box('cut="0"'), 5);
  click($("ggo"));
  press("gpane", "ばらして");
  put(box("cut"), "");
  put(box("cut"), 9);
  put(box('cut="0"'), 1);
  enter(box("cut"));
  row("list", "ゴムひも");
  press("gpane", "在庫数を直す");
  put(box("job"), "");
  press("gpane", "＋");
  // 値札がまだの商品を、まとまりで見る。廃番にして、探す欄で Enter を押す
  row("list", "5号");
  press("gpane", "売価を変える");
  put(box("job"), "");
  put(box("job"), 700);
  click($("ggo"));
  pick("gsort", "fold");
  row("list", "かぎ針");
  click($("nchips").querySelector("span"));
  pick("gsort", "name");
  row("list", "5号");
  press("gpane", "廃番");
  enter($("q"));
  nav("ホーム");
  click($("todo").querySelector('[data-name="かぎ針 5号"]'));
  assert.equal($("ngone").value, "all");
}
{
  // レジとつながらない間に値札を替える。レジと値段が違う商品の値札を替える
  const { $, click, nav, press, row, put, enter } = await open();
  const box = (name) => $("pane").querySelector(`[data-${name}]`);
  nav("設定");
  press("clist", "レジとのつながり");
  press("cpane", "見本：つながらないとき");
  nav("仕入れ");
  row("blist", HOUSE);
  row("rows", ZIP);
  press("pane", "売価を変える");
  put(box("price"), "");
  press("pane", "値札を貼った");
  press("pane", "伝票");
  press("pane", "やめる");
  put(box("price"), 170);
  press("pane", "値札を貼った");
  press("pane", "原価が違う");
  for (const v of ["", 9999999]) {
    put(box("cost"), v);
    press("pane", "決める");
  }
  // 今回だけ安い原価を、もう一度直す。数を消した商品を読む
  for (const v of [80, 70]) {
    put(box("cost"), v);
    press("pane", "決める");
    if (v === 80) press("pane", "今回だけ安い");
    if (v === 80) press("pane", "原価が違う");
  }
  put($("rows").querySelector("input"), "");
  put($("bq"), "2900000000001");
  enter($("bq"));
  nav("設定");
  press("clist", "見本の場面");
  nav("商品");
  row("list", "赤");
  press("gpane", "売価を変える");
  put($("gpane").querySelector("[data-job]"), 510);
  click($("ggo"));
  nav("設定");
  press("clist", "見本の場面");
  press("cpane", "レジと違う値段が多いとき");
  nav("商品");
  row("list", "赤");
  press("gpane", "替えた");
  press("gpane", "売価を変える");
  put($("gpane").querySelector("[data-job]"), 520);
  click($("ggo"));
  press("gpane", "アプリの520円にする");
}
{
  // 仕入れから「まとめて登録」を開き、そろった行だけ足す。貼り付けは、知らない見出しと、短い行がある
  const page = await open();
  const { w, $, click, nav, press, row, put } = page;
  const cell = (k, c) => $("klist").children[k].querySelector(`[data-c=${c}]`);
  const paste = (e, text) => {
    const v = new w.Event("paste", { bubbles: true, cancelable: true });
    v.clipboardData = { getData: () => text };
    e.dispatchEvent(v);
  };
  typeNew(page);
  paste(cell(1, "name"), "1 つだけ");
  put(cell(1, "name"), "コットン糸 藤色");
  assert.match($("klist").children[1].textContent, /廃番/);
  click($("kgo"));
  assert.match($("kwill").textContent, /仕入れに足しました/);
  nav("商品"); // 足した仕入れの一覧を描き直す前に、在庫の数だけが描き直される
  row("list", ZIP);
  press("gpane", "処分価格");
  nav("商品を登録");
  press("gpane", "まとめて登録");
  paste(cell(1, "jan"), "品名\t売価\t棚\nリボン\t120\tA");
  paste(
    cell(2, "jan"),
    "みどり糸\t\t麻糸\t480\t300\t玉\nひもだけ\nみどり糸\t2900000000401\t紐\t90\t50\t玉",
  );
}
{
  // 1つずつ登録: 番号の無い商品の色違い、似た商品から写す、直接のメーカー、ばらすと増える商品
  const { w, $, click, nav, press, row, put, enter } = await open();
  const typed = (all) => {
    for (const [id, v] of Object.entries(all)) put($(id), v);
  };
  const pick = (id, v) => {
    $(id).value = v;
    $(id).dispatchEvent(new w.Event("change", { bubbles: true }));
  };
  const pf = () => $("rpane").querySelector("[data-pf]");
  const maker = (text) => {
    click($("rmk"));
    put($("rpane").querySelector("[data-mq]"), text);
  };
  nav("商品を登録");
  press("gpane", "1つずつ登録");
  typed({ rname: "かぎ針" });
  press("rpane", "かぎ針");
  maker("新しい糸");
  press("rpane", "＋ 新しいメーカー「新しい糸」");
  press("rpane", "問屋なし");
  click($("rparts"));
  for (const v of ["2900", "", "かぎ針"]) put(pf(), v);
  enter(pf());
  put(pf(), "かぎ針 3");
  enter(pf());
  press("rpane", "決める");
  click($("rnojan"));
  typed({ rsize: "9号", rqty: 1 });
  pick("rdept", "雑貨");
  click($("rgo"));
  press("rpane", "＋ 色違いの商品");
  press("rpane", "別の商品");
  click($("rgo"));
  press("rpane", "＋ 新しい商品");
  // 部門が 2 つあるメーカーを選ぶ
  for (const more of [true, false]) {
    maker("竹針工房");
    press("rpane", "竹針工房");
    if (!more) break;
    typed({ rjan: "2900000000888", rname: "編み針", rcost: 200, rprice: 300, rqty: 1 });
    pick("rdept", "雑貨");
    click($("rgo"));
    press("rpane", "＋ 新しい商品");
  }
  // 同じ名前の 2 つを、まとまりと、売価の一括変更で見る
  nav("商品");
  pick("gsort", "fold");
  row("list", "2つ");
  nav("売価の一括変更");
  put($("xq"), "かぎ針 9号");
  click($("xhits").querySelector("button"));
  // 結果の文と、履歴で取り消した後の面は、同じ名のどちらの物かを番号で言う（UI-WRITE-D8・UI-HIST-D6）
  nav("商品");
  pick("gsort", "name");
  put($("q"), "かぎ針 9号");
  assert.equal($("list").children.length, 2);
  click($("list").querySelector("td"));
  const said = (t) =>
    assert.match($("gwill").textContent, new RegExp(`^かぎ針 9号（(JAN|店内コード) \\d+）${t}`));
  const lose = () => {
    press("gpane", "廃棄・破損");
    put($("gpane").querySelector("[data-job]"), 1);
    click($("ggo"));
    said("は、");
  };
  lose();
  click($("gpane").querySelector("[data-un]"));
  const named = /^商品かぎ針 9号（(JAN|店内コード) \d+）記録今日\u3000廃棄・破損\u30001/;
  assert.match($("arows").textContent, named);
  click($("ago"));
  said("の記録を取り消しました。今の在庫は");
  lose();
  press("gpane", "在庫の履歴を見る");
  assert.deepEqual([$("wq").selectionStart, $("wq").selectionEnd], [0, 6]);
  press("wpane", "この記録を取り消す");
  assert.match($("arows").textContent, named);
  click($("ago"));
  assert.match($("wpane").textContent, /取り消しましたかぎ針 9号(JAN|店内コード)\d+店の在庫/);
  // 探す欄で Enter を押すと、次に読む番号で置き換わる（UI-HIST-D2）
  put($("wq"), "かぎ針");
  enter($("wq"));
  assert.deepEqual([$("wq").selectionStart, $("wq").selectionEnd], [0, 3]);
  // 同じ JAN で品番だけが違う物も在ると、下の帯は品番で言い、履歴の右の面は品番も出す
  const twin = { rjan: "2900000000777", rcode: "KH-90" };
  nav("商品を登録");
  press("gpane", "1つずつ登録");
  typed({ rname: "かぎ針", rsize: "9号", rcost: 200, rprice: 300, rqty: 1 });
  typed({ ...twin, rcode: "KH-91" });
  pick("rdept", "雑貨");
  maker("竹針工房");
  press("rpane", "竹針工房");
  press("rpane", "別の商品");
  click($("rgo"));
  nav("商品");
  put($("q"), "かぎ針 9号");
  click($("list").querySelector("td"));
  press("gpane", "登録の内容を直す");
  click($("rnojan"));
  typed(twin);
  press("rpane", "別の商品");
  click($("rgo"));
  press("gpane", "廃棄・破損");
  put($("gpane").querySelector("[data-job]"), 1);
  click($("ggo"));
  assert.match($("gwill").textContent, /^かぎ針 9号（品番 KH-90）は、/);
  press("gpane", "在庫の履歴を見る");
  assert.match($("wpane").textContent, /JAN2900000000777品番KH-90この商品を見る/);
  press("wpane", "この記録を取り消す");
  click($("ago"));
  assert.match($("wpane").textContent, /かぎ針 9号JAN2900000000777品番KH-90店の在庫/);
  // 番号のある商品を「JANがない」に、番号の無い商品をその逆に直して、CSV と比べる
  nav("商品");
  row("list", "赤");
  press("gpane", "登録の内容を直す");
  click($("rnojan"));
  click($("rgo"));
  assert.match($("gpane").textContent, /店内コード/);
  row("list", "2cm");
  press("gpane", "登録の内容を直す");
  click($("rnojan"));
  put($("rjan"), "2900000000999");
  click($("rgo"));
  nav("商品を登録");
  press("gpane", "CSVから取り込む");
  row("ilist", "2cm");
}
{
  // 取引先と部門に、空の名前と、もうある名前を打つ
  const { $, nav, press, put, enter } = await open();
  nav("取引先");
  put($("vpane").querySelector("[data-vr]"), "");
  enter($("vpane").querySelector("[data-vr]"));
  $("vadd").click();
  for (const v of ["", "みどり糸"]) {
    put($("vpane").querySelector("[data-vn]"), v);
    press("vpane", "足す");
  }
  nav("設定");
  press("clist", "部門");
  put($("cpane").querySelector("[data-newd]"), "糸");
  press("cpane", "＋ 新しい部門");
}
{
  // 売上: 前の日の返品を探す、見つからない商品、大きすぎる数、最後の 1 件、廃番の商品、暦の空いた所、年をまたぐ月
  const { w, $, click, nav, press, row, put } = await open();
  const pick = (id, v) => {
    $(id).value = v;
    $(id).dispatchEvent(new w.Event("change", { bubbles: true }));
  };
  nav("商品");
  row("list", "20cm紺");
  press("gpane", "廃番");
  nav("売上");
  row("slist", "11時05分");
  press("spane", "店の商品");
  put($("spane").querySelector("[data-item]"), "ない商品");
  put($("spane").querySelector("[data-item]"), "ファスナー 20cm 紺");
  click($("hits").querySelector("button"));
  press("spane", "次の会計へ");
  press("spane", "店の商品");
  for (const v of [99999, 2]) {
    put($("spane").querySelector("[data-shelf]"), v);
    press("spane", "合わせる");
  }
  click($("sgoods"));
  row("slist", "ファスナー 20cm 紺");
  press("spane", "この商品を見る");
  assert.equal($("ngone").value, "all");
  nav("棚卸し");
  $("tlist").querySelector('[data-name="ファスナー 20cm 紺"] input').focus();
  nav("売上");
  put($("sq"), "はぎれ");
  click($("slist").querySelector("[data-sall]"));
  put($("sq"), "返品");
  row("slist", "返品");
  assert.match($("spane").textContent, /12月21日/);
  nav("売上");
  click($("smonth"));
  click($("cal").querySelector(".off"));
  click($("sgoods"));
  pick("cmonth", "3");
}
{
  // 在庫なしを 13 商品選ぶ。打ちかけを消して、失敗した保存をやり直す。数え直しの商品で、打った数を消す
  const { $, click, nav, put, enter } = await open();
  nav("棚卸し");
  const again = [...$("tlist").children].find((r) => r.textContent.includes("数え直す"));
  again.querySelector("input").focus();
  put(again.querySelector("input"), 5);
  put(again.querySelector("input"), "");
  nav("バックアップ");
  click($("upane").querySelector("[data-act=ufail]"));
  nav("棚卸し");
  const lost = $("tlist").querySelector('[data-name="かぎ針 4号"] input');
  lost.focus();
  put(lost, 4);
  enter(lost);
  put(lost, "");
  click($("lostdo"));
  click($("tzerob"));
  for (let k = 0; k < 13; k++) click($("tlist").children[k].querySelector("button"));
  assert.match($("tpane").textContent, /ほか1商品/);
  // 数え直す 1 つだけを残す
  for (const r of [...$("tlist").children].map((x) => x.dataset.name)) {
    const b = $("tlist").querySelector(`[data-name="${r}"] button`);
    if ((b.textContent === "") !== (r === "ファスナー 20cm 白")) click(b);
  }
  click($("tgo"));
  yes($, 11);
  assert.match($("tnow").textContent, /^数え直す商品が1つ/);
}
{
  // 売価の一括変更で、色の無い商品と、処分価格の商品を探す
  const { w, $, click, nav, press, row, put } = await open();
  nav("在庫の履歴");
  $("wkind").value = "etc";
  $("wkind").dispatchEvent(new w.Event("change", { bubbles: true }));
  nav("商品");
  row("list", "3号");
  press("gpane", "処分価格");
  nav("売価の一括変更");
  put($("xq"), "2900000000008");
  put($("xq"), "かぎ針");
  click($("xhits").querySelector("button"));
}
{
  // 200 を超える商品と記録。先の 200 だけが出る
  const { w, $, click, nav, press } = await open();
  nav("商品を登録");
  press("gpane", "まとめて登録");
  const v = new w.Event("paste", { bubbles: true, cancelable: true });
  const lines = Array.from({ length: 201 }, (_, k) => `見本 ${k}号\t100\t50\t1\t雑貨\t個`);
  v.clipboardData = {
    getData: () => ["商品名\t売価\t原価\t数量\t部門\t単位", ...lines].join("\n"),
  };
  $("klist").querySelector("input").dispatchEvent(v);
  click($("kgo"));
  yes($);
  nav("売価の一括変更");
  click($("xopenlist"));
  assert.match($("pcount").textContent, /先の200行/);
  press("pickdlg", "やめる");
  nav("在庫の履歴");
  assert.match($("wwill").textContent, /（新しい200件を表示しています）$/);
}
{
  // 使い始めの日。レジをつなぎ、問屋を足し、1 商品を登録して、仕入れと棚卸しまで終えると、途中のものが無くなる
  const { w, $, click, nav, press, row, put, enter } = await open("#empty");
  const pick = (id, v) => {
    $(id).value = v;
    $(id).dispatchEvent(new w.Event("change", { bubbles: true }));
  };
  nav("設定");
  press("clist", "見本の場面");
  press("clist", "レジとのつながり");
  press("cpane", "Squareにログインする");
  press("cpane", "この店につなぐ");
  row("llist", "コットン糸 赤");
  press("lpane", "レジだけに置く");
  row("llist", "はさみ");
  press("lpane", "店の商品として登録");
  put($("rcost"), 700);
  pick("rdept", "手芸等材料");
  click($("rgo"));
  nav("商品");
  pick("gsort", "house");
  pick("nhouse", "-");
  nav("在庫の履歴");
  click($("wpaper"));
  nav("仕入れ");
  click($("bnewbox"));
  press("dlist", "＋ 新しい問屋");
  nav("ホーム");
  click($("todo").querySelector("[data-go=vendor]"));
  click($("vh"));
  click($("vadd"));
  put($("vpane").querySelector("[data-vn]"), "みどり糸店");
  press("vpane", "足す");
  press("trail", "ホーム"); // 足した後は、「取引先」が途中のものから消える
  assert.ok($("todo").querySelector("[data-go=vendor]") === null);
  nav("仕入れ");
  const receive = () => {
    click($("bnewbox"));
    press("dlist", "みどり糸店");
    put($("bq"), "2900000000202");
    enter($("bq"));
  };
  receive();
  click($("bdel"));
  receive();
  click($("go"));
  yes($);
  nav("棚卸し");
  put($("tlist").querySelector("input"), 1);
  enter($("tlist").querySelector("input"));
  for (const text of ["棚卸しを終える", "この額で終える"]) {
    assert.equal($("tgo").textContent, text);
    click($("tgo"));
  }
  press("tpane", "一覧の紙を見る");
  click($("pprint"));
  nav("ホーム");
  assert.match($("todo").textContent, /途中のものはありません/);
}
{
  // 先へ進んだ画面で記録を変え、道筋で前の画面へ戻ると、変わった後の中身が出る
  const { $, click, nav, press, row, put, enter } = await open();
  const fix = (n) => {
    press("gpane", "在庫数を直す");
    put($("gpane").querySelector("[data-job]"), n);
    click($("ggo"));
  };
  nav("在庫の履歴");
  press("wpane", "この商品を見る");
  fix(31);
  press("trail", "在庫の履歴");
  assert.match($("wlist").textContent, /31/);
  nav("商品");
  fix(32);
  press("gpane", "在庫の履歴を見る");
  press("wpane", "この記録を取り消す");
  assert.match($("arows").textContent, /数を直した\u300032本（＋1本）在庫今 32本→後 31本/);
  click($("ago"));
  assert.match($("wpane").textContent, /^数を直した記録（32本）を取り消しました.*店の在庫31本$/);
  press("trail", "商品");
  assert.doesNotMatch($("gpane").textContent, /32/);
  assert.match($("gwill").textContent, /^\d+商品/); // 取り消す前の「32本になりました」を残さない
  nav("売上");
  click($("sgoods"));
  row("slist", "かぎ針 3号");
  press("spane", "この商品を見る");
  fix(34);
  press("trail", "売上");
  assert.match($("spane").textContent, /34本/);
  nav("棚卸し");
  put($("tq"), "とじ針");
  enter($("tq"));
  press("tlist", "＋ 新しい商品");
  put($("rjan"), "2900000000006");
  press("rpane", "その商品を見る");
  fix(33);
  press("trail", "1つずつ登録");
  assert.match($("rpane").textContent, /33本/);
  put($("rcost"), 100);
  put($("rprice"), 200);
  $("rdept").value = dept;
  click($("rnojan"));
  click($("rgo"));
  press("trail", "2026年の棚卸し");
  assert.match($("tlist").textContent, /とじ針/);
}
{
  // 「まとめて登録」をホームから開き直して仕入れに足し、道筋で戻ると、表が空になっている
  const page = await open();
  const { $, click, nav, press } = page;
  typeNew(page);
  nav("ホーム");
  click($("todo").querySelector("[data-go=bulk]"));
  click($("kgo"));
  press("trail", "まとめて登録");
  assert.equal($("klist").querySelector("[data-c=name]").value, "");
}
{
  // 見つからない間は、前に選んだ商品を右に残さず、見つからないことと打った字を出す。探す字を消すと、初めの商品を選ぶ
  const { $, nav, press, row, put, enter } = await open();
  nav("商品");
  row("list", "赤");
  const none = "この番号の商品は、登録されていません";
  put($("q"), "9999999999994");
  assert.equal($("gpane").textContent, `${none}9999999999994`);
  enter($("q"));
  assert.equal($("gpane").textContent, `${none}9999999999994`);
  assert.equal($("list").textContent, "この番号の商品はありません。");
  put($("q"), "<b>赤</b>"); // 打った字は、字のまま出す
  assert.equal($("gpane").textContent, "合う商品はありません<b>赤</b>");
  assert.equal($("list").textContent, "「<b>赤</b>」に合う商品はありません。");
  // 番号の一部だけが合う商品は、一覧に並んでいても選ばない
  put($("q"), "2900000");
  const some = $("list").textContent;
  assert.ok($("gpane").querySelector(".jan"));
  put($("q"), "29000000");
  for (let k = 0; k < 2; k++) {
    assert.equal($("list").textContent, some);
    assert.equal($("gpane").textContent, `${none}29000000`);
    enter($("q"));
  }
  put($("q"), "2900000000001");
  enter($("q"));
  assert.match($("gpane").textContent, /2900000000001/);
  put($("nmin"), 99999);
  // 店に在る番号は、絞り込みで外れていても「登録されていません」と言わない
  assert.equal($("gpane").textContent, "絞り込みで外れていますコットン糸 赤500円");
  assert.equal($("list").textContent, "この番号の商品は、絞り込みで外れています。");
  // 出した商品を押すと、Enter と同じ画面になる
  const face = () => ["gpane", "list", "nchips"].map((id) => $(id).textContent).join();
  press("gpane", "コットン糸 赤");
  const pressed = face();
  assert.match(pressed, /^コットン糸 赤みどり糸/);
  put($("nmin"), 99999);
  put($("q"), "2900000000001");
  enter($("q"));
  assert.equal(face(), pressed);
  put($("nmin"), 99999);
  put($("q"), "");
  assert.equal($("gpane").textContent, "合う商品はありません");
  assert.equal($("list").textContent, "合う商品はありません。");
  put($("q"), "2900000000001");
  press("nchips", "99999円から");
  assert.match($("gpane").textContent, /2900000000001/);
}
{
  // 読んだ番号の商品が絞り込みで外れていれば、Enter で絞り込みを外して出す。端の矢印は、今の行を見せる
  const { w, $, nav, click, press, put, enter } = await open();
  const names = () => [...$("list").children].map((r) => r.dataset.name);
  const cur = () => $("list").querySelector(".cur")?.dataset.name;
  const set = (id, v) => {
    $(id).value = v;
    $(id).dispatchEvent(new w.Event("change"));
  };
  nav("商品");
  click($("nopen"));
  set("nstock", "zero");
  put($("nmaker"), "みどり");
  put($("q"), "2900000000001");
  assert.equal($("nstock").value, "zero");
  enter($("q"));
  assert.equal(cur(), "コットン糸 赤");
  assert.match($("gpane").textContent, /^コットン糸 赤/);
  assert.equal(`${$("nstock").value}${$("nmaker").value}${$("gpane").hidden}`, "false");
  // 矢印で隣を見ても、Enter で、読んだ番号の商品へ戻る。無い番号なら、見つからないと出す。開いた絞り込みは閉じる
  const down = () =>
    $("q").dispatchEvent(new w.KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }));
  put($("q"), "綿テープ");
  press("gpane", "備考を書く");
  put($("gpane").querySelector("[data-note]"), "2900000000001");
  press("gpane", "この備考にする");
  for (const [no, found] of [
    ["2900000000001", /^コットン糸 赤/],
    ["29000000", /^この番号の商品は、登録されていません29000000$/],
  ]) {
    put($("q"), no);
    enter($("q"));
    assert.match($("gpane").textContent, found);
    down();
    assert.doesNotMatch($("gpane").textContent, found);
    click($("nopen"));
    enter($("q"));
    assert.match($("gpane").textContent, found);
    assert.equal($("gpane").hidden, false);
  }
  put($("q"), "2900000000001");
  put($("q"), "");
  set("gsort", "low");
  assert.equal(cur(), "コットン糸 赤");
  for (const k of ["ArrowDown", "ArrowUp"]) {
    for (let n = 0; n <= names().length; n++)
      $("q").dispatchEvent(new w.KeyboardEvent("keydown", { key: k, bubbles: true }));
    assert.equal(cur(), names().at(k === "ArrowDown" ? -1 : 0));
  }
  set("ngone", "all");
  put($("q"), "藤色");
  const gone = $("gpane").querySelector(".jan").textContent;
  set("ngone", "");
  // 廃番の商品も、番号を読めば印つきで出る。ホームの探す欄からも同じ
  for (const [go, box] of [
    ["商品", "q"],
    ["ホーム", "hq"],
  ]) {
    nav(go);
    put($(box), gone);
    enter($(box));
    assert.equal(cur(), "コットン糸 藤色");
    assert.match($("gpane").textContent, /^コットン糸 藤色廃番/);
  }
}
{
  // 行を押した後は、右の題から上下の矢印で隣へ移り、続けて押せる。変換中・打つ欄を開いている間・ボタンに居る間は、移らない
  const { w, d, $, click, nav, put } = await open();
  const cur = () => {
    const r = $("list").querySelector(".cur");
    return r.dataset.name ?? r.dataset.ser;
  };
  const key = (k, isComposing = false) =>
    d.activeElement.dispatchEvent(
      new w.KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true, isComposing }),
    );
  const title = () => $("gpane").querySelector("h2");
  nav("商品");
  const all = () => [...$("list").children].map((r) => r.dataset.name ?? r.dataset.ser);
  const from = (at) => click($("list").children[at].querySelector("td"));
  let names = all();
  from(3);
  for (const [k, at, ime] of [
    ["ArrowDown", 4],
    ["ArrowDown", 5],
    ["ArrowUp", 4],
    ["ArrowDown", 4, true],
  ]) {
    key(k, ime);
    assert.equal(cur(), names[at]);
    assert.ok(d.activeElement === title(), "焦点が題に無い");
  }
  for (let n = 0; n <= names.length; n++) key("ArrowUp");
  assert.equal(cur(), names[0]);
  assert.ok(d.activeElement === title(), "焦点が題に無い");
  $("gpane").querySelector("[data-act=edit]").focus();
  key("ArrowDown");
  // 題からも、探す欄からも、打ちかけの字を残す
  const cuts = names.indexOf("Dカン 15mm 10個入り");
  for (const [act, css, at = 0] of [
    ["price", "[data-job]"],
    ["noteedit", "[data-note]"],
    ["lowedit", "[data-lown]"],
    ["cut", "[data-cut]", cuts],
  ]) {
    from(at);
    click($("gpane").querySelector(`[data-act=${act}]`));
    put($("gpane").querySelector(css), 7);
    for (const e of [title(), $("q")]) {
      e.focus();
      key("ArrowDown");
      assert.deepEqual([cur(), $("gpane").querySelector(css)?.value], [names[at], "7"]);
    }
    // 「＋ 新しい商品」か絞り込みへ移って、欄が見えなくなれば、探す欄から動く。打った売価は、絞り込みの裏に残るので動かない
    for (const go of ["more", "nopen"]) {
      from(at);
      click($("gpane").querySelector(`[data-act=${act}]`));
      put($("gpane").querySelector(css), 7);
      click($(go));
      $("q").focus();
      key("ArrowDown");
      const kept = act === "price" && go === "nopen";
      assert.equal(cur(), names[kept ? at : at + 1], `${act} の欄から ${go} へ移った後の ↓`);
      if (!kept) continue;
      assert.equal($("gpane").querySelector(css)?.value, "7", "打ちかけの売価が消えた");
      from(at + 1); // 行を押したときは移る
      assert.equal(cur(), names[at + 1]);
    }
  }
  // 1 件だけの一覧では、移る先が無い。ばらす数を打ったまま絞り込みを開いて ↓ を押しても、選び直さず、数を残す
  put($("q"), "Dカン 15mm 10個入り");
  assert.equal(all().length, 1);
  from(0); // 開いたままの絞り込みを閉じる
  click($("gpane").querySelector("[data-act=cut]"));
  put($("gpane").querySelector("[data-cut]"), 7);
  click($("nopen"));
  assert.equal($("gpane").hidden, true);
  $("q").focus();
  for (const k of ["ArrowDown", "ArrowUp"]) key(k);
  click($("nopen"));
  assert.equal($("gpane").querySelector("[data-cut]")?.value, "7", "ばらす数が消えた");
  put($("q"), "");
  // ばらす数を打ったまま、まとまりを押す。見えない欄の「この数でばらす」を残さない
  from(cuts);
  click($("gpane").querySelector("[data-act=cut]"));
  for (const box of $("gpane").querySelectorAll("[data-cut]")) put(box, 1);
  assert.equal($("ggo").hidden, false);
  // 色違いをまとめた一覧では、まとまりの行を 1 つと数える。右の面も、まとまりのまま動く
  $("gsort").value = "fold";
  $("gsort").dispatchEvent(new w.Event("change"));
  names = all();
  const at = names.findIndex((x, k) => /\|/.test(x) && /\|/.test(names[k + 1]));
  from(at);
  assert.equal($("ggo").hidden, true, "ばらす数のボタンが残っている");
  key("ArrowDown");
  assert.equal(cur(), names[at + 1]);
  assert.match($("gpane").textContent, /店の在庫の合計/);
  key("ArrowUp");
  key("ArrowUp");
  assert.equal(cur(), names[at - 1]);
  // 直して絞り込みに合わなくなり、元の所に残した行へも、矢印で移る
  nav("商品");
  const was = all();
  from(2);
  click($("gpane").querySelector("[data-act=gone]"));
  assert.deepEqual(all(), was);
  from(1);
  key("ArrowDown");
  assert.equal(cur(), was[2], "残した行を飛ばした");
  key("ArrowDown");
  assert.equal(cur(), was[3]);
  // 全部の値札を替えた後は、結果の題で ↓ を押しても、結果の表が残る
  put($("q"), "Dカン 15mm 10個入り");
  click($("gpane").querySelector("[data-act=price]"));
  put($("gpane").querySelector("[data-job]"), 700);
  click($("ggo"));
  put($("q"), "");
  $("ntag").value = "yet";
  $("ntag").dispatchEvent(new w.Event("change"));
  click($("ggo"));
  yes($);
  assert.ok($("gpane").querySelector("table"), "値札を替えた結果の表が出ていない");
  assert.ok(d.activeElement === title(), "焦点が結果の題に無い");
  key("ArrowDown");
  assert.ok($("gpane").querySelector("table"), "値札を替えた結果の表が消えた");
  nav("ホーム");
}
{
  // 絞り込みで外れた商品を続けて押しても、2 回目は、替わった中身の「廃番」に当たらない
  const { w, d, $, click, nav, put } = await open();
  nav("商品");
  click($("nopen"));
  put($("nmin"), 99999);
  put($("q"), "2900000000001");
  click($("nopen"));
  d.addEventListener("twice", () => {
    // この中の操作は、record.mjs の時計が進まない
    click($("gpane").querySelector("[data-act=unhide]"));
    click($("gpane").querySelector("[data-act=gone]"));
    click($("gpane").querySelector("[data-go=hist]"));
  });
  d.dispatchEvent(new w.Event("twice"));
  assert.equal($("gpane").querySelector("h2").textContent, "コットン糸 赤");
  assert.equal($("goods").hidden, false, "続けて押しただけで、在庫の履歴へ移った");
  // 開いた直後の押しは、−＋ にも、ほかの画面へ移るボタンにも届かない
  const qty = () => $("gpane").querySelector("[data-job]");
  const was = () => qty()?.defaultValue;
  const later = () => click($("gpane").querySelector("h2")); // 時計を進めるだけ
  later();
  d.addEventListener("again", () => {
    click($("gpane").querySelector("[data-act=count]"));
    click($("gpane").querySelector('[data-step="1"]'));
    assert.equal(qty().value, was());
    click($("gpane").querySelector("[data-act=stop]"));
  });
  d.dispatchEvent(new w.Event("again"));
  assert.ok(qty(), "続けて押した「やめる」が届いた");
  later();
  click($("gpane").querySelector('[data-step="1"]'));
  assert.equal(qty().value, String(Number(was()) + 1));
  d.addEventListener("leave", () => {
    click($("gpane").querySelector("[data-act=stop]"));
    click($("gpane").querySelector("[data-go=hist]"));
  });
  d.dispatchEvent(new w.Event("leave"));
  later();
  assert.equal($("goods").hidden, false, "続けて押しただけで、在庫の履歴へ移った");
}
{
  // 仕入れの右の面でも、開いた直後の押しは −＋ に届かない
  const { w, d, $, click, nav, row, press } = await open();
  nav("仕入れ");
  row("blist", HOUSE);
  row("rows", ZIP);
  const qty = () => $("pane").querySelector("[data-slip]").value;
  const plus = () => click($("pane").querySelector('[data-step="1"]'));
  let was;
  d.addEventListener("twice", () => {
    // この中の操作は、record.mjs の時計が進まない
    press("pane", "伝票");
    was = qty();
    plus();
    assert.equal(qty(), was, "続けて押した 2 回目が、伝票の数の ＋ に届いた");
  });
  d.dispatchEvent(new w.Event("twice"));
  click($("pane").querySelector("h2")); // 時計を進めるだけ
  plus();
  assert.equal(qty(), String(Number(was) + 1));
}
{
  // 履歴の右の面でも、取り消した押しの 2 回目は、入れ直す数の −＋ に届かない
  const { w, d, $, click, nav, press, put } = await open();
  nav("商品");
  press("gpane", "廃棄・破損");
  put($("gpane").querySelector("[data-job]"), 1);
  click($("ggo"));
  press("gpane", "在庫の履歴を見る");
  const qty = () => $("wpane").querySelector("[data-redo]").value;
  const plus = () => click($("wpane").querySelector('[data-step="1"]'));
  press("wpane", "この記録を取り消す");
  d.addEventListener("twice", () => {
    // この中の操作は、record.mjs の時計が進まない
    click($("ago"));
    plus();
    assert.equal(qty(), "1", "続けて押した 2 回目が、入れ直す数の ＋ に届いた");
  });
  d.dispatchEvent(new w.Event("twice"));
  click($("wpane").querySelector("h2")); // 時計を進めるだけ
  plus();
  assert.equal(qty(), "2");
  // 読めない字へ戻す時は、欄に居たままでも、字を残して全部選ぶ
  const box = $("wpane").querySelector("[data-redo]");
  box.focus();
  put(box, "7x");
  press("wpane", "入れ直す");
  assert.deepEqual([d.activeElement === box, box.value], [true, "7x"]);
  assert.deepEqual([box.selectionStart, box.selectionEnd], [0, 2]);
  // 「この商品を見る」の 2 回目も、移った先の商品のボタンに届かない
  nav("在庫の履歴");
  const count = () => {
    press("gpane", "在庫数を直す");
    return !!$("gpane").querySelector("[data-job]");
  };
  d.addEventListener("see", () => {
    press("wpane", "この商品を見る");
    assert.equal(count(), false, "続けて押した 2 回目が、商品の右の面に届いた");
  });
  d.dispatchEvent(new w.Event("see"));
  click($("gpane").querySelector("h2")); // 時計を進めるだけ
  assert.equal(count(), true);
}
{
  // メーカー名と品番は、商品の一覧と右の面と絞り込みに、打った字のまま出る
  const { w, $, click, nav, put, press, row } = await open();
  nav("商品を登録");
  press("gpane", "まとめて登録");
  const typed = { maker: "<b>甲</b>", name: "しるし糸", price: 300, cost: 200, qty: 2 };
  for (const [c, v] of Object.entries(typed)) put($("klist").querySelector(`tr [data-c=${c}]`), v);
  $("klist").querySelector("tr [data-c=dept]").value = "雑貨";
  $("klist")
    .querySelector("tr [data-c=dept]")
    .dispatchEvent(new w.Event("change", { bubbles: true }));
  click($("kgo"));
  yes($);
  nav("商品");
  row("list", "しるし糸");
  press("gpane", "登録の内容を直す");
  put($("rcode"), "<i>7</i>");
  click($("rgo"));
  $("gsort").value = "house";
  $("gsort").dispatchEvent(new w.Event("change"));
  put($("q"), "しるし糸");
  assert.match(
    $("list").textContent,
    /^<b>甲<\/b>（問屋なし）\s1商品\s*しるし糸<i>7<\/i>\s*—<b>甲<\/b>/,
  );
  assert.ok([...$("nmakers").children].some((o) => o.value === "<b>甲</b>"));
  // 問屋ごとの順は、打った字で決まる
  nav("商品を登録");
  press("gpane", "まとめて登録");
  for (const [k, maker] of ["甲<印", "甲#印"].entries()) {
    const box = (c) => $("klist").querySelectorAll("tr")[k].querySelector(`[data-c=${c}]`);
    for (const [c, v] of Object.entries({ ...typed, maker, name: `しるし布${k}` })) put(box(c), v);
    box("dept").value = "雑貨";
    box("dept").dispatchEvent(new w.Event("change", { bubbles: true }));
  }
  click($("kgo"));
  yes($);
  nav("商品");
  $("gsort").value = "house";
  $("gsort").dispatchEvent(new w.Event("change"));
  put($("q"), "しるし布");
  assert.deepEqual(
    [...$("list").querySelectorAll(".part")].map((r) => r.textContent.trim()),
    ["甲#印（問屋なし）　1商品", "甲<印（問屋なし）　1商品"],
  );
}
{
  // 商品の右の面。欄に入ると中の数が選ばれ、一覧から外れた商品には書けず、商品が替わらない限り打ちかけが残る
  const { w, d, $, click, nav, put } = await open();
  const pane = $("gpane");
  const act = (a) => click(pane.querySelector(`[data-act=${a}]`));
  const box = () => pane.querySelector("[data-job]");
  const key = (e, k, isComposing = false) =>
    e.dispatchEvent(
      new w.KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true, isComposing }),
    );
  const range = () => [box().selectionStart, box().selectionEnd];
  /** 欄の at 字目を押す。browser は、もう選んである字の上なら、click の後で選択を外す（edit.test.ts の poke と同じ） */
  const tap = (e, at) => {
    const on = d.activeElement === e && e.selectionStart < e.selectionEnd;
    const down = new w.MouseEvent("mousedown", { bubbles: true, cancelable: true });
    const free = e.dispatchEvent(down);
    if (free) e.focus();
    if (free && !on) e.setSelectionRange(at, at);
    click(e);
    if (free && on) e.setSelectionRange(at, at);
    return [e.selectionStart, e.selectionEnd];
  };
  const change = (id, v) => {
    $(id).value = v;
    $(id).dispatchEvent(new w.Event("change", { bubbles: true }));
  };
  const has = (a) => !!pane.querySelector(`[data-act=${a}]`);
  /** この中の操作は、record.mjs の時計が進まない */
  const atOnce = (f) => {
    d.addEventListener("at-once", f, { once: true });
    d.dispatchEvent(new w.Event("at-once"));
    click(pane.querySelector("h2")); // 時計を進めるだけ
  };
  nav("商品");
  put($("q"), "コットン糸 赤");
  act("count");
  const was = box().value;
  assert.deepEqual(range(), [0, was.length], "開いた欄の数を選んでいない");
  // 開いた時と同じ数を打ち直して押しても、選び直さない
  $("q").focus();
  box().focus();
  put(box(), was);
  assert.deepEqual(tap(box(), 0), [0, 0], "打った数を選び直した");
  put(box(), 7);
  key(box(), "ArrowDown", true);
  assert.equal(box().value, "7", "変換中の矢印で、数が動いた");
  key(box(), "ArrowDown");
  assert.deepEqual([box().value, ...range()], ["6", 0, 1], "矢印で動かした数を選んでいない");
  // 探す欄の Enter で絞り込みを閉じても、打ちかけは残る。「閉じる」の 2 回目は、現れた −＋ に当たらない
  click($("nopen"));
  key($("q"), "Enter");
  assert.deepEqual([$("npane").hidden, box()?.value], [true, "6"]);
  click($("nopen"));
  atOnce(() => {
    click($("nclose"));
    click(pane.querySelector('[data-step="1"]'));
  });
  assert.equal(box().value, "6", "続けて押した 2 回目が、−＋ に当たった");
  // 直して絞り込みに合わなくなった商品は、元の所に残り、続けて直せる。取り消しても残り、探し直すと外れる
  const names = () => [...$("list").querySelectorAll("[data-name]")].map((r) => r.dataset.name);
  const choose = (name) => click($("list").querySelector(`[data-name="${name}"] td`));
  const row1 = (of) => pane.querySelector(`[data-un="${of}"]`);
  const undo = (of) => {
    click(row1(of));
    click($("ago"));
  };
  const title = () => pane.querySelector("h2").textContent;
  act("stop");
  put($("q"), "");
  put($("nmax"), 600);
  const all = names();
  act("price");
  put(box(), 9000);
  click($("ggo"));
  assert.deepEqual(names(), all, "直した行が、一覧から外れたか、動いた");
  assert.equal($("list").querySelector(".cur").dataset.name, "コットン糸 赤");
  assert.equal($("list").querySelector("button:not(.pick)"), null, "一覧に押す物が在る");
  act("loss");
  put(box(), 1);
  click($("ggo"));
  assert.match(pane.querySelector("dl").textContent, /^売価500 → 9000円/);
  undo("price");
  assert.deepEqual([names(), has("price")], [all, true]);
  undo(0);
  assert.equal(pane.querySelector(".big").textContent, `${was}玉`);
  // 履歴で取り消して在庫が戻ると、絞り込みで一覧から外れる。その間は、変えるボタンも、押せる行も出ない
  act("price");
  put(box(), 550);
  click($("ggo"));
  act("loss");
  put(box(), was);
  click($("ggo"));
  change("nstock", "zero");
  assert.ok(names().includes("コットン糸 赤"));
  click(pane.querySelector("[data-go=hist]"));
  click($("wpane").querySelector("[data-act=wcancel]"));
  click($("ago"));
  click($("trail").querySelector("button"));
  assert.ok(!names().includes("コットン糸 赤"));
  assert.equal(title(), "コットン糸 赤");
  assert.deepEqual([has("price"), has("gone")], [false, false], "一覧に無い商品を直せる");
  assert.equal(pane.querySelector("[data-un]"), null, "一覧に無い商品を取り消せる");
  assert.equal($("ggo").hidden, true);
  change("nstock", "");
  assert.equal(title(), "コットン糸 赤");
  assert.ok(has("price"));
  undo("price");
  // 問屋ごとの見出しの件数には、残した行を数えない
  change("gsort", "house");
  put($("nmax"), 600);
  const heads = () =>
    [...$("list").querySelectorAll(".part")].map((r) => parseInt(r.textContent.split("　").at(-1)));
  const sum = () => heads().reduce((a, b) => a + b, 0);
  const [rows, houses] = [names(), heads().length];
  assert.equal(sum(), rows.length);
  act("price");
  put(box(), 9000);
  click($("ggo"));
  assert.deepEqual([names(), heads().length, sum()], [rows, houses, rows.length - 1]);
  undo("price");
  change("gsort", "name");
  put($("nmax"), "");
  // 押せる行を続けて押しても、聞くだけ。やめ方のどれでも、何も変わらず、押した行へ焦点が戻る（UI-WRITE-D12）
  for (const n of [5, 7]) {
    act("count");
    put(box(), n);
    click($("ggo"));
  }
  const small = $("adlg");
  const down = (e) => e.dispatchEvent(new w.MouseEvent("mousedown", { bubbles: true }));
  const quits = [
    () => click($("astop")),
    () => small.dispatchEvent(new w.Event("cancel", { cancelable: true })),
    () => {
      down(small);
      click(small);
    },
  ];
  for (const quit of quits) {
    atOnce(() => {
      undo(0); // 出てすぐの「取り消す」は受けない
    });
    assert.ok(small.open && d.activeElement === $("adlgt"));
    down($("ago"));
    click(small); // 中で押し始めて、外で離した
    assert.ok(small.open);
    quit();
    assert.ok(!small.open && d.activeElement === row1(0));
    assert.equal(pane.querySelectorAll("[data-un]").length, 2);
  }
  undo(0);
  assert.equal(pane.querySelectorAll("[data-un]").length, 1);
  undo(0);
  assert.equal(pane.querySelector("[data-un]"), null);
  const other = names().find((x) => x !== "コットン糸 赤");
  choose("Dカン 15mm 10個入り");
  // 数の欄は、1 度目に押すと全部選び、もう 1 度押すか、打った後に押すと、字の間に入る
  for (const [a, stop, count] of [
    ["price", "stop", 1],
    ["count", "stop", 1],
    ["loss", "stop", 1],
    ["lowedit", "lowstop", 1],
    ["cut", "cutstop", 2],
  ]) {
    act(a);
    // 「やめる」は、欄の横でなく、欄の下の行に置く
    if (stop === "stop")
      assert.equal(pane.querySelector("[data-act=stop]").previousElementSibling.tagName, "DIV", a);
    const boxes = [...pane.querySelectorAll("input")];
    assert.equal(boxes.length, count, a);
    for (const e of boxes) {
      e.focus();
      const n = e.value.length;
      e.dispatchEvent(new w.MouseEvent("mousedown", { bubbles: true, button: 2 })); // 右の押しは数えない
      assert.deepEqual(tap(e, n), [0, n], `${a}: 1 度目の押しで選んでいない`);
      assert.deepEqual(tap(e, 0), [0, 0], `${a}: 2 度目の押しで字の間に入れない`);
      put(e, 12);
      assert.deepEqual(tap(e, 1), [1, 1], `${a}: 打った数を選び直した`);
      $("q").focus();
      assert.deepEqual(tap(e, 1), [0, 2], `${a}: 戻って押しても選んでいない`);
    }
    act(stop);
  }
  // 0 から減らしても、数は動かない。＋ で動かした数は、選んである
  const step = (n) => {
    const b = pane.querySelector(`[data-step="${n}"]`);
    b.focus();
    click(b);
  };
  choose("コットン糸 赤");
  act("count");
  put(box(), 0);
  click($("ggo"));
  act("count");
  step(-1);
  assert.equal(box().value, "0");
  step(1);
  assert.deepEqual(range(), [0, box().value.length], "＋ で動かした数を選んでいない");
  act("stop");
  choose(other);
  // 色違いをまとめた一覧で廃番にしても、続けて直せる。戻すのは、同じスイッチ
  change("gsort", "fold");
  act("gone");
  assert.deepEqual([title(), has("price")], [`${other}廃番`, true]);
  act("gone");
  assert.deepEqual([title(), has("price")], [other, true]);
  // 丸付きの数字は、番号でない。全角とハイフンは番号
  for (const [v, name] of [
    ["２９００００００－００００１", "コットン糸 赤"],
    ["②900000000001", "合う商品はありません"],
  ]) {
    put($("q"), v);
    key($("q"), "Enter");
    assert.equal(pane.querySelector("h2").textContent, name);
  }
}
{
  // 開いている途中が終わると、ホームが出る
  const { w, d, $ } = await open("#loading");
  await sleep(4200);
  d.body.dispatchEvent(new w.Event("look"));
  assert.ok(!$("home").hidden);
}
{
  // 開けないとき。「もう一度開く」は、待ってから同じ所へ戻る
  const { w, d, click, press } = await open("#broken");
  const look = () => d.body.dispatchEvent(new w.Event("look"));
  click(d.querySelector("#bootbox h2"));
  press("bootbox", "もう一度開く");
  await sleep(600);
  look();
  await sleep(900);
  look();
  click(d.querySelector("[data-act=bootpick]"));
  press("bootbox", "この時点に戻す");
}
{
  const { press } = await open("#broken");
  press("bootbox", "見本：ふだん");
}
{
  const { nav, press } = await open();
  nav("設定");
  press("clist", "見本の場面");
  press("cpane", "使い始めの日");
}
process.exit(0);

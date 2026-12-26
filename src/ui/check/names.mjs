// 名前に " や < や & があっても、打ったとおりに出て、選んだ物と登録した値が同じになる。
// 下絵は名前を HTML として読み、字が欠けるので、比べずにアプリだけを流す。
import assert from "node:assert";
import fs from "node:fs";
import { Window } from "happy-dom";
import "./assert.mjs";
import { yes } from "./yes.mjs";

const html = fs.readFileSync(process.argv[2], "utf8");
const script = /<script>([\s\S]*)<\/script>/.exec(html);

// 確認の窓は、出てすぐの操作を受けない。時計を、読むたびに 1 秒進める
let clock = Date.now();
Date.now = () => (clock += 1000);

/** 前に開いた画面。閉じ終わるのを待たないと、メモリに残る */
let last;
/** 新しく開いた画面と、名で押す・打つ道具 */
async function open() {
  await last?.happyDOM.close();
  const w = new Window({ url: "http://localhost/" });
  last = w;
  w.document.write(html.replace(script[0], ""));
  w.print = () => {};
  new Function("window", "document", script[1])(w, w.document);
  const d = w.document;
  const $ = (id) => d.getElementById(id);
  const click = (e) => {
    assert.ok(e, "押す所が無い");
    e.dispatchEvent(new w.MouseEvent("click", { bubbles: true, cancelable: true, detail: 1 }));
  };
  const put = (e, v) => {
    assert.ok(e, "打つ所が無い");
    e.value = String(v);
    e.dispatchEvent(new w.Event("input", { bubbles: true }));
  };
  const press = (at, text) =>
    click([...at.querySelectorAll("button")].find((b) => b.textContent.trim().startsWith(text)));
  const text = (id) => $(id).textContent;
  return {
    w,
    d,
    $,
    click,
    put,
    text,
    /** 左の目次。移る前に、名から余分な要素ができていないのを見る */
    nav: (t) => {
      assert.equal(d.querySelectorAll("u").length, 0);
      press(d.querySelector("nav"), t);
    },
    press: (id, t) => press($(id), t),
    head: (id) => $(id).querySelector("h2").textContent,
    /** 打ったとおりの字が、その場所に出ている */
    says: (id, ...all) => {
      for (const t of all) assert.ok(text(id).includes(t), `${id} に ${t} が無い: ${text(id)}`);
    },
    /** 名を持つボタンを押す。出ている字も、その名で始まる */
    pick: (id, name, shown = name, key = "name") => {
      const b = [...$(id).querySelectorAll(`button[data-${key}]`)].find(
        (x) => x.dataset[key] === name,
      );
      assert.ok(b, `${id} に ${name} のボタンが無い: ${text(id)}`);
      assert.ok(b.textContent.startsWith(shown), `${shown} のボタンの字が違う: ${b.textContent}`);
      click(b);
    },
    /** 名の出ている行を押す */
    row: (id, name) => {
      const b = [...$(id).querySelectorAll("tr .pick")].find((x) => x.textContent === name);
      assert.ok(b, `${id} に ${name} の行が無い: ${text(id)}`);
      click(b);
    },
    /** その名の選択肢があり、選ぶと値も同じ */
    choose: (e, v, shown = v) => {
      e.value = v;
      assert.equal(e.value, v);
      assert.ok(e.options[e.selectedIndex].textContent.startsWith(shown));
      e.dispatchEvent(new w.Event("change", { bubbles: true }));
    },
    enter: (e) => {
      const init = { key: "Enter", bubbles: true, cancelable: true };
      e.dispatchEvent(new w.KeyboardEvent("keydown", init));
    },
  };
}

/** N(種類, 番号) は、その種類の中で重ならない名 */
async function walk(N) {
  const { w, $, click, put, text, nav, press, head, says, pick, row, choose, enter } = await open();
  const [H, M, DEPT, S] = ["問屋", "メーカー", "部門", "大きさ"].map((k) => N(k));
  const NOTE = N("備考", 13); // 番号だけの版でも、商品の名と重ならない
  const G = (k) => N("商品", k);
  const T = (k, color = "") => [G(k), S, color].filter(Boolean).join(" ");

  // 取引先: 名を直す、足す、結ぶ、まとめる、戻す
  const rename = (from, to) => {
    row("vlist", from);
    put($("vpane").querySelector("[data-vr]"), to);
    press("vpane", "この名前に直す");
    row("vlist", to);
    assert.equal(head("vpane"), to);
  };
  const add = (name) => {
    press("vpane", "＋");
    put($("vpane").querySelector("[data-vn]"), name);
    press("vpane", "足す");
    assert.equal(text("vwill"), `${name}を足しました。`);
  };
  nav("取引先");
  rename("みどり糸", M);
  add(N("メーカー", 2));
  click($("vh"));
  rename("みどり糸店", H);
  add(N("問屋", 2));
  click($("vb"));
  row("vlist", N("メーカー", 2));
  pick("vpane", H);
  assert.equal(text("vwill"), `${N("メーカー", 2)}を「${H}」にしました。`);
  press("vpane", "ほかの");
  pick("vpane", M);
  assert.equal(head("vpane"), `${N("メーカー", 2)}をまとめる`);
  says("vpane", `${M}にまとめますか`);
  press("vpane", "まとめる");
  press("vpane", "まとめたのを取り消す");
  row("vlist", N("メーカー", 2));

  // 設定: 部門を足して開く
  nav("設定");
  press("clist", "部門");
  put($("cpane").querySelector("[data-newd]"), DEPT);
  press("cpane", "部門を足す");
  says("config", `${DEPT}を足しました。`);
  pick("cpane", DEPT);
  assert.equal(head("cpane"), DEPT);

  // 商品: 見本の商品の名・大きさ・部門・メーカー・備考を直す。前の売上・仕入れ・履歴は、その商品のまま続く
  const goods = (name) => {
    nav("商品");
    const all = [...$("list").querySelectorAll("tr[data-name]")];
    const tr = all.find((x) => x.dataset.name === name);
    assert.ok(tr, `商品に ${name} が無い`);
    click(tr.querySelector(".pick"));
    assert.equal(head("gpane"), name);
  };
  const fill = (all) => {
    for (const [id, v] of Object.entries(all)) put($(id), v);
    click($("rmk"));
    pick("rpane", M);
    assert.equal(text("rmk"), M);
    choose($("rdept"), DEPT);
  };
  const edit = (from, k, color = "") => {
    goods(from);
    press("gpane", "登録の内容を直す");
    fill({ rname: G(k), rsize: S, rcolor: color, rnote: NOTE });
    assert.equal(head("rpane"), T(k, color));
    click($("rgo"));
    assert.equal(head("gpane"), T(k, color));
    assert.equal(text("gwill"), `${T(k, color)}を直しました。`);
    says("gpane", M, H, NOTE);
  };
  edit("コットン糸 赤", 1, N("色"));
  edit("コットン糸 白", 1, N("色", 2)); // 1 の色違い
  edit("丸ゴム 黒", 2);
  edit("ファスナー 30cm 紺", 3);
  edit("Dカン 15mm", 4);
  edit("Dカン 15mm 10個入り", 5);
  edit("コットン糸 青", 9);
  const [A, B] = [T(1, N("色")), T(1, N("色", 2))];
  goods(A);
  press("gpane", "登録の内容を直す"); // 登録した値が、打ったとおりに戻る
  const typed = ["rname", "rsize", "rcolor", "rnote", "rdept"].map((id) => $(id).value);
  assert.deepEqual([...typed, text("rmk")], [G(1), S, N("色"), NOTE, DEPT, M]);
  nav("商品");
  const listed = () => [...$("list").querySelectorAll("tr[data-name]")].map((x) => x.dataset.name);
  for (const [id, v, label] of [
    ["nhouse", H, "問屋"],
    ["ndept", DEPT, "部門"],
  ]) {
    choose($(id), v);
    assert.ok(listed().includes(A));
    assert.ok(!listed().some((x) => x.startsWith("綿テープ")));
    says("nchips", `${label}：${v}`);
    choose($(id), "");
  }
  assert.ok([...$("nmakers").children].some((x) => x.value === M));
  put($("nmaker"), M);
  assert.ok(listed().includes(A));
  put($("nmaker"), "");
  choose($("gsort"), "house", "問屋");
  says("list", `${H}\u3000`);
  put($("q"), NOTE);
  says("list", `備考\u3000${NOTE}`);
  put($("q"), "");
  choose($("gsort"), "fold", "色違い");
  row("list", G(1));
  assert.equal(head("gpane"), `${G(1)} ${S}`);
  press("gpane", N("色", 2));
  assert.equal(head("gpane"), B);
  // ばらす、廃棄する、売価を変える、備考を直す、廃番にする
  goods(T(5));
  press("gpane", `ばらして${T(4)}にする`);
  says("gpane", T(4));
  put($("gpane").querySelector('[data-cut="0"]'), 10);
  says("gwill", T(4));
  click($("ggo"));
  says("gwill", `${T(5)}を`);
  const job = (name, act, v) => {
    goods(name);
    press("gpane", act);
    put($("gpane").querySelector("[data-job]"), v);
    says("gwill", name);
    click($("ggo"));
    says("gwill", name);
  };
  job(T(2), "廃棄・破損", 1);
  job(T(4), "売価を変える", 130);
  goods(T(4));
  press("gpane", "備考を直す");
  assert.equal($("gpane").querySelector("[data-note]").value, NOTE);
  put($("gpane").querySelector("[data-note]"), N("備考", 14));
  press("gpane", "この備考にする");
  says("gpane", N("備考", 14));
  goods(T(9));
  press("gpane", "廃番");
  assert.equal(text("gwill"), `${T(9)}を廃番にしました。`);

  // ホーム: 途中のものと、もうすぐなくなる商品
  nav("ホーム");
  says("todo", `${H}からの仕入れ`, `${A}は、`, `${T(4)}の値札`);
  click([...$("todo").querySelectorAll("button")].find((b) => b.dataset.name === T(4)));
  assert.equal(head("gpane"), T(4));
  nav("ホーム");
  put($("hq"), N("備考", 14)); // T(4) にだけ付けた備考
  enter($("hq"));
  assert.equal($("q").value, N("備考", 14));
  assert.equal(head("gpane"), T(4));

  // 1つずつ登録: メーカーを足す、似た商品から写す、ばらすと増える商品
  const one = () => {
    nav("商品を登録");
    press("gpane", "1つずつ登録");
  };
  one();
  put($("rname"), G(1));
  pick("rpane", A, G(1));
  assert.deepEqual([$("rsize").value, $("rdept").value, text("rmk")], [S, DEPT, M]);
  click($("rmk"));
  put($("rpane").querySelector("[data-mq]"), N("メーカー", 3));
  press("rpane", `「${N("メーカー", 3)}」を新しく足す`);
  assert.equal(head("rpane"), N("メーカー", 3));
  pick("rpane", H);
  assert.equal(text("rmk"), N("メーカー", 3));
  for (const [id, v] of Object.entries({ rjan: "2900000000777", rname: G(7), rnote: NOTE }))
    put($(id), v);
  click($("rparts"));
  put($("rpane").querySelector("[data-pf]"), T(4));
  pick("rpane", T(4));
  press("rpane", "決める");
  assert.equal(text("rparts"), T(4));
  nav("ホーム");
  says("todo", `${T(7)}を、まだ登録していません。`);
  click($("todo").querySelector("[data-go=regist]"));
  click($("rgo"));
  says("rpane", "登録しました", T(7));
  press("rpane", "この商品を見る");
  assert.equal(head("gpane"), T(7));
  says("gpane", N("メーカー", 3), H, NOTE);

  // 仕入れ: 消して戻す、相手を選ぶ、商品を選ぶ、廃番をやめて足す、店にない商品を登録する
  nav("仕入れ");
  row("blist", H);
  says("rows", G(1), S, N("色"));
  assert.equal(head("pane"), A);
  click($("bdel"));
  assert.equal(text("bwill"), `${H} 12月22日の仕入れを消しました。`);
  click($("bundo"));
  click($("bnewbox"));
  pick("dlist", H, H, "house");
  says("trail", H);
  assert.equal(head("pane"), H);
  put($("bq"), T(2));
  // press は前後の空白を除いて比べるので、ここは出ている字をそのまま比べて、名の前に足された空白を見つける
  click([...$("pane").querySelectorAll("button")].find((b) => b.textContent.startsWith(T(2))));
  put($("bq"), T(9));
  says("pane", "廃番の商品です", `${T(9)}（廃番）`);
  press("pane", "廃番をやめて足す");
  assert.equal(head("pane"), T(9));
  for (const x of $("rows").querySelectorAll("input")) put(x, 2);
  click($("go"));
  says("cdlg", H, T(2), T(9));
  yes($, 1);
  says("pane", "在庫に入れました", T(2), T(9));
  put($("bq"), G(10));
  says("pane", "店にない商品です", G(10).replace(/[<&]/g, "")); // ここは下絵が自分で字を抜く
  press("pane", "＋ 商品を登録");

  // まとめて登録: 仕入れに足す、貼り付けて登録する
  const cell = (c) => $("klist").querySelector(`[data-c=${c}]`);
  assert.equal(cell("name").value, G(10));
  const more = { maker: M, size: S, price: 300, cost: 200, qty: 2, note: NOTE };
  for (const [c, v] of Object.entries(more)) put(cell(c), v);
  choose(cell("dept"), DEPT);
  choose(cell("unit"), "個");
  click($("kgo"));
  assert.equal(head("pane"), T(10));
  says("trail", H);
  click($("go"));
  says("cdlg", T(10));
  yes($);
  says("pane", T(10));
  goods(T(10));
  says("gpane", M, H, NOTE);
  nav("商品を登録");
  press("gpane", "まとめて登録");
  put($("kmaker"), N("メーカー", 4));
  choose($("kdept"), DEPT);
  const paste = new w.Event("paste", { bubbles: true, cancelable: true });
  const lines = [
    ["品名", "大きさ", "売価", "原価", "単位", "備考", "部門"],
    [G(11), S, 300, 200, "個", NOTE],
    [G(2), S, 300, 200, "個", NOTE, N("部門", 2)], // 登録していない部門
  ];
  paste.clipboardData = { getData: () => lines.map((x) => x.join("\t")).join("\n") };
  cell("jan").dispatchEvent(paste);
  assert.deepEqual([cell("name").value, cell("size").value, cell("note").value], [G(11), S, NOTE]);
  says("klist", `もう店にある（${T(2)}）`);
  const unknown = $("klist").children[1].querySelector("[data-c=dept]");
  assert.equal(unknown.options[unknown.selectedIndex].textContent, N("部門", 2));
  click($("kgo"));
  says("cdlg", T(11), N("メーカー", 4));
  yes($);
  assert.equal(cell("name").value, G(2));
  click(cell("jan").closest("tr").querySelector("[data-del]"));
  goods(T(11));
  says("gpane", N("メーカー", 4), NOTE);
  press("gpane", "登録の内容を直す");
  assert.deepEqual([$("rdept").value, text("rmk")], [DEPT, N("メーカー", 4)]);

  // 売価の一括変更と、その窓
  nav("売価の一括変更");
  put($("xq"), T(2));
  pick("xhits", T(2));
  says("xlist", G(2), S);
  put($("xlist").querySelector("[data-f=price]"), 125);
  click($("xgo"));
  says("cdlg", T(2));
  yes($);
  says("xdone", T(2));
  press("xdone", "続けて変える");
  click($("xopenlist"));
  put($("pmaker"), M);
  choose($("pdept"), DEPT);
  press("pgrid", T(3));
  click($("pgo"));
  says("xlist", G(3));

  // 在庫の履歴と、仕入れと廃棄の紙
  nav("在庫の履歴");
  put($("wq"), T(5));
  row("wlist", T(5));
  says("wpane", T(4)); // ばらして増えた商品
  choose($("wkind"), "仕入れた");
  row("wlist", T(5));
  says("wpane", H);
  put($("wq"), "");
  row("wlist", T(2));
  assert.equal(head("wpane"), T(2));
  click($("wpaper"));
  says("ppaper", H, T(2), T(9), T(10));

  // 売上: 会計、何が売れたか、商品ごと、日報
  nav("売上");
  row("slist", T(2));
  says("spane", T(2));
  row("slist", T(3));
  says("spane", T(3));
  click($("slist").querySelector('[data-no="1044"] .pick'));
  press("spane", "店の商品");
  put($("spane").querySelector("[data-item]"), A);
  pick("spane", A);
  row("slist", A);
  says("spane", A);
  click($("sgoods"));
  row("slist", T(2));
  assert.equal(head("spane"), T(2));
  says("spane", DEPT);
  click($("sgo"));
  says("paper", T(2), A, DEPT);

  // CSV: 店の商品と並べる、取り込んだ結果に出す
  nav("商品を登録");
  press("gpane", "CSVから取り込む");
  click([...$("ilist").querySelectorAll(".pick")][3]);
  says("ipane", M); // 店の商品のメーカー
  press("ipane", "売価が違う");
  click($("igo"));
  says("cdlg", T(3));
  yes($);
  says("ipane", "取り込みました", T(3));

  // レジの商品と合わせる
  nav("設定");
  press("clist", "レジとのつながり");
  press("cpane", "見本：初めてつなぐとき");
  press("cpane", "Squareにログインする");
  press("cpane", "この店につなぐ");
  says("llist", T(2));
  row("llist", "丸ゴム（黒）");
  says("lpane", T(2));

  // 値札をまとめて替える
  nav("商品");
  choose($("ntag"), "yet", "値札");
  click($("ggo"));
  says("cdlg", T(2), T(3), T(4));
  yes($);

  // 棚卸し: 数える、在庫なしにする、終える、紙
  nav("棚卸し");
  choose($("tmaker"), M);
  const counting = [...$("tlist").querySelectorAll("tr")].find((x) => x.dataset.name === T(10));
  click(counting.querySelector("td"));
  assert.equal(head("tpane"), T(10));
  says("tpane", M);
  put(counting.querySelector("input"), 9);
  enter(counting.querySelector("input"));
  choose($("tmaker"), "");
  click($("tzerob"));
  for (const x of [...$("tlist").querySelectorAll("tr")].map((r) => r.dataset.name))
    click(
      [...$("tlist").querySelectorAll("tr")]
        .find((r) => r.dataset.name === x)
        .querySelector(".chk"),
    );
  says("tpane", B);
  click($("tgo"));
  says("cdlg", A, B);
  yes($, 13);
  click($("tgo"));
  says("tpane", `${H} 12月22日`);
  click($("tgo"));
  press("tpane", "一覧の紙を見る");
  says("ppaper", M, T(2), H);

  // バックアップ: 戻した後の、入れ直す記録
  nav("バックアップ");
  row("ulist", "12月20日 16時00分");
  press("upane", "この時点に戻す");
  press("upane", "12月20日に戻す");
  row("ulist", H);
  assert.equal(head("upane"), H);
  row("ulist", T(2));
  assert.equal(head("upane"), T(2));
  nav("文字の大きさ");
  nav("ホーム");
  walked++;
}

let walked = 0;
await walk((kind, k = 1) => `${kind}${k}"<u>&amp;'`);
await walk((_, k = 1) => "&amp;".repeat(k));
assert.equal(walked, 2, "2 周とも、終わりまで待っていない");
process.exit(0);

// 決めた後の見せ方（D-215）。record.mjs と組にして下絵とアプリを比べ、決まりは、ここで両方に確かめる。どの場面を流すかは SEED で選ぶ
import assert from "node:assert";
import { open } from "./open.mjs";

const eq = assert.deepEqual;
const { w, d, $, click, nav, press, row, put, enter } = await open();
const text = (id) => $(id).textContent;
const all = (css) => [...$("cdlg").querySelectorAll(css)];
const face = () => d.querySelector("main:not([hidden])").id;
const mouse = (e, type, detail) =>
  e.dispatchEvent(new w.MouseEvent(type, { bubbles: true, cancelable: true, detail }));
/** 続けて detail 回目に押す。mousedown が通れば true */
const push = (e, detail = 1) => {
  const on = mouse(e, "mousedown", detail);
  mouse(e, "click", detail);
  return on;
};
const change = (id, v) => {
  $(id).value = v;
  $(id).dispatchEvent(new w.Event("change", { bubbles: true }));
};
/** 目次の「仕入れ」。窓の下に在った物として、続け押しを当てる */
const under = d.querySelector("nav [data-go=boxes]");
/** 窓のボタンを押し、続けての 2・3 回目を下の物に当てる。どちらも届かない */
const twice = (e, id) => {
  push(e);
  eq(push(under, 2), false, "2 回目の mousedown が通った");
  push(under, 3);
  eq(face(), id);
};
/** 出ている窓の問いに答え、決めるボタンを f で押す */
const decide = (f = (e) => click(e)) => {
  eq($("cdlg").open, true);
  for (const k of all("[data-v=no]").keys()) click(all("[data-v=no]")[k]);
  while ($("cgo").disabled) click(all('[data-ok][aria-pressed="false"]')[0]);
  f($("cgo"));
  eq($("cdlg").open, false);
};
const item = (name) => $("list").querySelector(`[data-name="${name}"] td`);
const goods = (name) => {
  nav("商品");
  click(item(name));
};
/** 商品の画面で、1 つの数を打って決める */
const work = (act, v) => {
  press("gpane", act);
  put($("gpane").querySelector("[data-job]"), v);
  click($("ggo"));
};
const sell = (name, v) => {
  goods(name);
  work("売価を変える", v);
};
/** 値札がまだの商品の全部を、まとめて替える */
const tags = (f) => {
  click($("nopen"));
  change("ntag", "yet");
  click($("nopen"));
  click($("ggo"));
  decide(f);
};
const receiving = () => {
  nav("仕入れ");
  row("blist", "12月22日");
};
const bulk = () => {
  nav("商品を登録");
  press("gpane", "まとめて登録");
};
/** まとめて登録の、k 行目に貼る */
const fill = (rows, k = 0) => {
  const e = new w.Event("paste", { bubbles: true, cancelable: true });
  const head = ["JAN", "商品名", "メーカー", "売価", "原価", "単位", "部門", "数量"];
  e.clipboardData = { getData: () => [head, ...rows].map((x) => x.join("\t")).join("\n") };
  $("klist").children[k].querySelector("[data-c=jan]").dispatchEvent(e);
};
const wool = (name, price) => ["", name, "みどり糸", price, 300, "玉", "毛糸", 1];
const cell = (c) => $("klist").querySelector(`[data-c=${c}]`);
const register = (f) => {
  click($("kgo"));
  decide(f);
};
const conf = (item, act) => {
  nav("設定");
  press("clist", item);
  press("cpane", act);
};
const online = (on) =>
  conf("レジとのつながり", on ? "見本：つながったとき" : "見本：つながらないとき");
const fail = () => {
  nav("バックアップ");
  press("upane", "見本：次の");
};
/** 額が 3 つ並ぶ結果の面の、題から終わりまで。top は表の上の文とボタン、want は 1 商品ずつの「名 今のレジ 選んだ額 新しいレジ」 */
const faced = (id, top, heads, want) => {
  const cells = [...$(id).querySelectorAll(".res tbody")].map((r) =>
    [...r.querySelectorAll("th, td")].map((c) => c.textContent),
  );
  eq(
    cells.map((r) => r.join(" ")),
    want,
  );
  eq(text(id), top + heads.join("") + cells.flat().join(""));
};
/** 窓に並んだ商品の名 */
const asked = () => all("tbody tr:not(.part) th").map((c) => c.textContent);
const listed = (id) => [...$(id).querySelectorAll(".res tbody th")].map((c) => c.textContent);
/** 結果の間は、一覧に選んだ印が無く、焦点は題に在る */
const marks = (list, pane) => {
  eq($(list).querySelectorAll(".cur").length, 0);
  assert.ok(d.activeElement === $(pane).querySelector("h2"));
};

const COLORS = ["赤", "青", "白", "黒", "生成り"].map((c) => `コットン糸 ${c}`);
/** 全部合わせたときの 6 商品。届けば新しいレジはアプリの売価、届かなければ今のレジのまま */
const six = (sent) =>
  [...COLORS.map((n) => [n, 520, 500]), ["Dカン 15mm", 120, 100]].map(
    ([n, a, b]) => `${n} ${a}円 ${b}円 ${sent ? b : a}円`,
  );
const RED = "コットン糸 赤 320円 300円 320円"; // 値札がまだなので、つながっていても届かない

const SCENES = {
  /** 窓を閉じた押しの 2 回目から後は届かない。窓と関係の無い続け押しは、全部届く */
  double() {
    receiving();
    click($("go"));
    twice($("cstop"), "box");
    push($("go"), 2); // 窓の下に在ったのが保存のボタンでも、窓はもう 1 度開かない
    eq($("cdlg").open, false);
    click($("go"));
    decide((e) => twice(e, "box"));
    assert.match(text("pane"), /^在庫に入れました/);
    push(under); // 数え直した 1 回目
    eq(face(), "boxes");
    nav("売価の一括変更");
    click($("xopenlist"));
    click($("pgrid").querySelector("button"));
    twice($("pgo"), "reprice");
    eq($("xlist").children.length, 1);
    goods("コットン糸 白");
    press("gpane", "廃棄・破損");
    for (const n of [1, 2, 3]) push($("gpane").querySelector('[data-step="1"]'), n);
    eq($("gpane").querySelector("[data-job]").value, "3");
    receiving();
    push(under, 1);
    push(under, 2);
    eq(face(), "boxes");
    // 窓を閉じた後に、キーボードで押した物（detail は 0）
    nav("売価の一括変更");
    click($("xopenlist"));
    push($("pstop"));
    d.querySelector("nav [data-go=take]").click();
    eq(face(), "take");
  },
  /** 表の代わりに結果が出る。残りの行、道筋で戻る、仕入れに足すだけ、保存の失敗 */
  bulk() {
    /** 表と結果の、どちらが出ているか */
    const shown = (done) =>
      eq([$("bulk").querySelector(".left").hidden, $("kdone").hidden], [done, !done]);
    /** 結果の間、下の帯は空で、登録のボタンも出ない */
    const band = () => eq([text("kwill"), $("kgo").hidden], ["", true]);
    bulk();
    fill([wool("糸の一", 500), wool("糸の二", 520), wool("糸の三", 0)]);
    register((e) => twice(e, "bulk"));
    shown(true);
    assert.ok(d.activeElement === $("kdone").querySelector("h2"));
    eq(
      text("kdone"),
      "2商品を登録しました残りの1行へ登録した商品を見る商品売価店の数糸の一500円1玉糸の二520円1玉",
    );
    band();
    press("kdone", "登録した商品を見る");
    eq([face(), text("trail")], ["goods", "商品"]);
    assert.match(text("gpane"), /^糸の一/);
    nav("ホーム"); // 残りの行は、ホームから続けられる
    click($("todo").querySelector("[data-go=bulk]"));
    shown(false);
    // 道筋で戻れば、結果のまま。開いた商品の売価と在庫を直しても、登録した時の値
    fill([wool("糸の零", 500)], 1);
    register();
    const was = text("kdone");
    assert.match(was, /糸の零500円1玉$/);
    press("kdone", "登録した商品を見る");
    work("売価を変える", 700);
    work("在庫数を直す", 9);
    press("trail", "まとめて登録");
    shown(true);
    eq(text("kdone"), was);
    press("kdone", "残りの1行へ");
    shown(false);
    eq(cell("name").value, "糸の三");
    put(cell("price"), 510);
    register();
    press("kdone", "続けて登録");
    shown(false);
    eq(cell("name").value, "");
    // 部門が空の行は、同じメーカーの 1 行目を登録するとそろう。結果の間は、それを登録するボタンを出さない
    const shop = (name, dept) => ["", name, "新しい店", 500, 300, "玉", dept, 1];
    fill([shop("新糸の一", "毛糸"), shop("新糸の二", "")]);
    register();
    band();
    press("kdone", "残りの1行へ");
    eq([$("kgo").hidden, text("kwill")], [false, "1商品"]);
    register();
    shown(true);
    // 確かめる商品は、窓でも結果でも先に並ぶ。開くのは、登録した順の 1 つ目
    bulk();
    fill([wool("ふつうの糸", 500), wool("安い糸", 200)]);
    let names;
    register((e) => {
      names = asked();
      click(e);
    });
    eq([names, listed("kdone")], [["安い糸", "ふつうの糸"], names]);
    press("kdone", "登録した商品を見る");
    assert.match(text("gpane"), /^ふつうの糸/);
    bulk(); // 目次から入り直す
    shown(false);
    fill([wool("五", 500)]);
    register();
    shown(true);
    // 仕入れから開くと外れる。仕入れに足すだけなら、窓も結果も出さない
    receiving();
    click($("bnew"));
    shown(false);
    fill([wool("足す糸", 500), wool("足す糸の二", 0)]);
    click($("kgo"));
    eq(face(), "bulk");
    shown(false);
    assert.match(text("kwill"), /^1商品を仕入れに足しました。直す行が1つ/);
    put(cell("price"), 500);
    click($("kgo"));
    eq(face(), "box");
    // 保存に失敗したら、打った行のまま。もう一度保存で、結果が出る
    fail();
    bulk();
    fill([wool("七", 500)]);
    register();
    shown(false);
    eq($("lost").hidden, false);
    click($("lostdo"));
    shown(true);
  },
  /** 結果の額は窓と同じ。次の仕事を始めたら外れる */
  tags() {
    /** 右の面と下の帯の全部。帯は、ふだんの数だけで、決めるボタンも出ない */
    const told = (sent, want, n = 16) => {
      const heads = ["今のレジ", "新しい値札", "新しいレジ"];
      faced("gpane", `${want.length}商品の値札を替えました${sent}`, heads, want);
      eq([text("gwill"), $("ggo").hidden], [`${n}商品、ほかに廃番1`, true]);
    };
    const outs = [
      () => click(item("コットン糸 白")),
      () => put($("q"), "コットン糸 白"),
      () => click($("more")),
      () => nav("商品"),
      () => change("gsort", "fold"),
    ];
    let was = [500, 500];
    for (const [k, out] of outs.entries()) {
      const now = [510 + k, 520 + k];
      sell("コットン糸 赤", now[0]);
      sell("コットン糸 白", now[1]);
      tags((e) => twice(e, "goods"));
      told(
        "レジも変わりました。",
        ["赤", "白"].map((c, n) => `コットン糸 ${c} ${was[n]}円 ${now[n]}円 ${now[n]}円`),
      );
      was = now;
      marks("list", "gpane");
      out();
      assert.doesNotMatch(text("gpane"), /値札を替えました/);
    }
    // 色違いをまとめた一覧の、まとまりを選ぶ
    nav("商品");
    sell("コットン糸 赤", 600);
    change("gsort", "fold");
    tags();
    click(
      [...$("list").children]
        .find((r) => r.textContent.startsWith("コットン糸"))
        .querySelector("td"),
    );
    assert.match(text("gpane"), /^コットン糸みどり糸/);
    // 貼ってある額へ戻せば、替える値札が無い（37 の SPEC-RITEM-D3）
    sell("コットン糸 赤", 590);
    assert.match(item("コットン糸 赤").closest("tr").textContent, /値札がまだ/);
    sell("コットン糸 赤", 600);
    assert.doesNotMatch(item("コットン糸 赤").closest("tr").textContent, /値札がまだ/);
    // 売価の上限は、設計書の 999,999円
    goods("コットン糸 赤");
    press("gpane", "売価を変える");
    for (const [v, over] of [
      [999999, false],
      [1000000, true],
    ]) {
      put($("gpane").querySelector("[data-job]"), v);
      eq([v, $("ggo").hidden, /数が大きすぎる/.test(text("gpane"))], [v, over, over]);
    }
    press("gpane", "やめる");
    // 貼ってある額は、レジの額とは別に持つ。つながらない間に札を替えると、2 つは違う
    online(false);
    const waits = (name) => /値札がまだ/.test(item(name).closest("tr").textContent);
    sell("コットン糸 赤", 610);
    press("gpane", "替えた");
    for (const [v, on] of [
      [590, true],
      [610, false],
      [600, true],
      [610, false],
      [600, true],
    ]) {
      sell("コットン糸 赤", v);
      eq([v, waits("コットン糸 赤")], [v, on]);
    }
    press("gpane", "替えた");
    online(true);
    // 在庫が 0 の商品に、替える値札は無い
    sell("コットン糸 青", 540);
    eq(waits("コットン糸 青"), false);
    // 登録の内容で変えて元に戻した売価は、同じ額が並び、レジが変わったとは言わない
    for (const v of [590, 600]) {
      goods("コットン糸 赤");
      press("gpane", "登録の内容を直す");
      put($("rprice"), v);
      click($("rgo"));
    }
    tags();
    told("", ["コットン糸 赤 600円 600円 600円"]);
    // つながらないときも、決めた額が出る。レジにまだ無い商品も
    online(false);
    bulk();
    fill([wool("開店の糸", 500)]);
    register();
    sell("開店の糸", 550);
    sell("コットン糸 赤", 610);
    tags();
    const far = "レジには、つながると届きます。";
    told(far, ["コットン糸 赤 600円 610円 600円", "開店の糸 — 550円 —"], 17);
    // レジとの違いが残る商品は、値札を替えても、その商品だけレジへ届かない。行で分かり、変わったとは言わない
    online(true);
    conf("見本の場面", "レジと違う値段が多いとき");
    sell("コットン糸 黒", 530);
    sell("ゴムひも 5mm", 90);
    tags();
    told("", ["コットン糸 黒 520円 530円 520円", "ゴムひも 5mm 80円 90円 90円"], 17);
  },
  /** 数は窓と同じ。次の行へ焦点が移る前に、探す・絞る・始める、のどれでも外れる */
  take() {
    const zero = (...names) => {
      nav("棚卸し");
      click($("tzerob"));
      for (const n of names) click($("tlist").querySelector(`[data-name="${n}"] button`));
      click($("tgo"));
      decide((e) => twice(e, "take"));
      assert.match(text("tpane"), new RegExp(`^${names.length}商品を在庫なしにしました`));
      eq($("tgo").hidden, true);
      marks("tlist", "tpane");
    };
    const gone = () => assert.doesNotMatch(text("tpane"), /在庫なしにしました/);
    zero("かぎ針 5号", "ゴムひも 5mm");
    eq(
      text("tpane"),
      "2商品を在庫なしにしました「全部」から直せます。商品今の在庫数えた後かぎ針 5号2本0ゴムひも 5mm12.5m0",
    );
    assert.match(text("twill"), /^\d+品のうち\d+品を数えました。$/);
    click($("tall")); // 「全部」から直す
    gone();
    const box = $("tlist").querySelector('[data-name="かぎ針 5号"] input');
    box.focus();
    assert.match(text("tpane"), /^かぎ針 5号/);
    put(box, 2);
    assert.match(text("tpane"), /2本で保存します/);
    enter(box);
    nav("商品");
    eq($("list").querySelector('[data-name="かぎ針 5号"] .stock').textContent, "2本");
    zero("コットン糸 青");
    put($("tq"), "コットン");
    gone();
    assert.ok($("tlist").children.length > 1);
    zero("コットン糸 生成り");
    click($("tleft")); // もう「まだの商品」でも、押せば外れる
    gone();
    zero("コットン糸 黒");
    put($("tq"), "ない商品");
    gone();
    click($("tlist").querySelector("[data-treg]"));
    eq(face(), "regist");
    press("trail", "2026年の棚卸し");
    eq(face(), "take");
    gone();
    zero("かぎ針 4号");
    change("tmaker", "竹針工房");
    gone();
    assert.match(text("tlist"), /ここは全部数えました/);
    zero("綿テープ 2cm 生成り");
    nav("棚卸し");
    gone();
    zero("ファスナー 20cm 白");
    $("tlist").querySelector("input").focus(); // 次の商品を選ぶ
    gone();
    zero("ファスナー 30cm 紺");
    click($("tzerob")); // まとめて選ぶのを始めて、やめる
    click($("tzerob"));
    gone();
    // 同じ名の 2 商品の 1 つだけを決める。残ったほうの行に、選んだ印は付かない（zero が見る）
    bulk();
    const twin = (jan, price, n, unit) => [jan, "同名糸", "みどり糸", price, 100, unit, "毛糸", n];
    fill([twin(12345678, 500, 2, "玉"), twin(12345679, 200, 9, "本")]);
    register();
    zero("同名糸");
    eq($("tlist").querySelectorAll('[data-name="同名糸"]').length, 1);
    // 残りの全部を在庫なしにして、そのまま終える
    nav("棚卸し");
    click($("tzerob"));
    for (const n of [...$("tlist").children].map((r) => r.dataset.name))
      click([...$("tlist").children].find((r) => r.dataset.name === n).querySelector("button"));
    click($("tgo"));
    decide();
    assert.match(text("tpane"), /^\d+商品を在庫なしにしました/);
    click($("tgo"));
    assert.match(text("tpane"), /^原価の合計/);
  },
  /** 商品ごとの「新しいレジ」と、変わった数。届いていないのに、変わった・全部合ったと言わない */
  link() {
    /** レジと違う 5 商品を作って、全部をアプリの売価にする */
    const settle = () => {
      conf("見本の場面", "レジと違う値段が多いとき");
      click($("lgo"));
      decide();
      marks("llist", "lpane");
    };
    /** 右の面・下の帯・上の帯の全部。left は、まだ決めていない商品の数。決めるボタンは出ない */
    const told = (sent, want, { left = 0, now = "" } = {}) => {
      const top = `アプリの売価を選びました${sent}${left ? "次の商品へ" : "ホームへ"}取り消す`;
      faced("lpane", top, ["今のレジ", "アプリの売価", "新しいレジ"], want);
      const count = left ? `決める商品が${left}つあります。` : now;
      eq([text("lwill"), text("lnow"), $("lgo").hidden], ["", count, true]);
    };
    const all6 = () => told("レジの6商品が変わりました。", six(true), { now: "全部合いました。" });
    conf("見本の場面", "レジと違う値段が多いとき");
    const whole = () => ["llist", "lpane", "lwill", "lnow"].map(text);
    const was = whole();
    click($("lgo"));
    decide((e) => twice(e, "link"));
    all6();
    press("lpane", "取り消す"); // 右の面も、決める前に戻る
    eq(whole(), was);
    click($("lgo")); // レジの額も戻っているので、もう 1 度決めても同じ
    decide();
    all6();
    press("lpane", "ホームへ");
    eq(face(), "home");
    // 値札がまだの商品が混じる。決めた額が出て、変わった数だけを上で言う
    sell("コットン糸 赤", 300);
    settle();
    told("レジの4商品が変わりました。", [RED, ...six(true).slice(1, 5)]);
    // 1 つずつ決めて、決める商品が無くなる。値札がまだの商品が残るので、全部合ったとは言わない
    conf("見本の場面", "レジと違う値段が多いとき");
    const use = () => $("lpane").querySelector("[data-act=useapp]");
    for (let k = 0; k < 9 && use(); k++) click(use());
    assert.match(text("lpane"), /^合わせる商品はありません/);
    eq(text("lnow"), "");
    // 決める商品が残っていれば、次へ進む。行を選んでも、入り直しても外れる
    conf("レジとのつながり", "見本：初めてつなぐ");
    press("cpane", "Square");
    press("cpane", "この店につなぐ");
    for (const out of [
      () => press("lpane", "次の商品へ"),
      () => click($("llist").querySelector("td")),
      () => {
        nav("ホーム");
        click($("todo").querySelector("[data-go=link]"));
      },
    ]) {
      settle();
      told("レジの4商品が変わりました。", [RED, ...six(true).slice(1, 5)], { left: 3 });
      out();
      assert.match(text("lpane"), /同じ商品ですか/);
    }
    nav("商品");
    tags();
    online(false);
    settle();
    told("レジには、つながると届きます。", [RED, ...six(false).slice(1, 5)], { left: 3 });
    // つながらず、値札がまだの商品も在る
    goods("コットン糸 青"); // 在庫が無いと、替える値札も無い
    work("在庫数を直す", 1);
    sell("コットン糸 青", 490);
    settle();
    const blue = "コットン糸 青 510円 490円 510円";
    told("", [RED, blue, ...six(false).slice(2, 5)], { left: 3 });
    // つながっていて、5 商品とも値札がまだ
    online(true);
    for (const n of COLORS) sell(n, 530);
    settle();
    told(
      "",
      COLORS.map((n) => `${n} 550円 530円 550円`),
      { left: 3 },
    );
  },
  /** 取り消すと、入れる前の面に戻る。結果は、登録を始めるか、一覧から開き直したら外れる */
  back() {
    const back = () => {
      click([...$("trail").querySelectorAll("button")].at(-1));
      eq(face(), "box");
    };
    const put18 = () => {
      click($("go"));
      decide();
    };
    const gone = () => assert.doesNotMatch(text("pane"), /在庫に入れました/);
    receiving();
    const was = text("pane");
    put18();
    assert.match(
      text("pane"),
      /^在庫に入れました\d+時\d+分に18点を入れました。この仕入れを取り消す店の在庫入荷前入荷後コットン糸 赤13/,
    );
    press("pane", "この仕入れを取り消す");
    eq(text("pane"), was);
    put18();
    assert.match(text("pane"), /^在庫に入れました/);
    click($("bnew"));
    back();
    gone();
    put($("rows").children[3].querySelector("input"), 11); // もう 1 本届いた
    put18();
    assert.match(text("pane"), /^在庫に入れました/);
    press("trail", "仕入れ");
    row("blist", "12月22日");
    eq(face(), "box");
    gone();
  },
  /** 読めない数、番号で足す、届いた日、原価を閉じる、前の仕入れの取り消し、消した仕入れを戻す（UI-RCV-D2〜D6） */
  receive() {
    const qty = (k) => $("rows").children[k].querySelector("input");
    const word = (k) => $("rows").children[k].querySelector(".word").textContent;
    const scan = (no) => {
      put($("bq"), no);
      enter($("bq"));
    };
    const missed = () => ($("bmiss").hidden ? "" : text("bmiss"));
    receiving();
    // 読めない数は、打った字のまま残り、直すまで移れない
    for (const [v, t] of [
      ["1.5", "数を確かめる"],
      ["2900000000007", "数が大きすぎる"],
    ]) {
      qty(1).focus();
      put(qty(1), v);
      $("bq").focus();
      eq([qty(1).value, word(1)], [v, t]);
      nav("商品");
      eq(face(), "box");
      assert.ok(d.activeElement === qty(1));
    }
    scan("2900000000002"); // 読めない数の行には足さない
    eq([qty(1).value, missed()], ["2900000000007", "足せなかった番号: 2900000000002"]);
    put(qty(1), "４");
    $("bq").focus();
    eq([qty(1).value, word(1)], ["4", "1玉多い"]);
    scan("2900000000002");
    eq([qty(1).value, missed()], ["5", ""]);
    // 番号の一部では足さない。無い番号と廃番は、読み続けても残る
    const n = $("rows").children.length;
    for (const no of ["29000000000", "4999999999999", "2900000000014"]) scan(no);
    eq($("rows").children.length, n);
    eq(missed(), "足せなかった番号: 29000000000、4999999999999、2900000000014");
    eq([$("bq").selectionStart, $("bq").selectionEnd], [0, 13]);
    assert.match(text("pane"), /^廃番の商品です/);
    // 丸付きの数字は、番号と読まない。空白とハイフンは外して読む
    scan("②900000000002");
    eq([$("rows").children.length, qty(1).value], [n, "5"]);
    assert.match(text("pane"), /^店にない商品です②900000000002/);
    scan("2900000000002-");
    assert.match(text("pane"), /^店にない商品です2900000000002-/);
    scan("29-0000000 0002");
    eq(qty(1).value, "6");
    // 行の名を押しても、欄を押しても、中の数を全部選ぶ
    click($("rows").children[1].firstElementChild);
    eq([d.activeElement === qty(1), qty(1).selectionStart, qty(1).selectionEnd], [true, 0, 1]);
    put(qty(1), 5);
    put(qty(2), 9999);
    scan("2900000000003"); // これ以上は足せない
    eq([qty(2).value, word(2)], ["9999", "数が大きすぎる"]);
    put(qty(2), 3);
    // 原価は、小数を受ける。別の行へ移っても決まり、読めなければ戻る
    row("rows", "紺");
    press("pane", "原価が違う");
    const cost = () => $("pane").querySelector("[data-cost]");
    put(cost(), "83.333");
    row("rows", "白");
    assert.ok(d.activeElement === cost());
    assert.match(text("pane"), /0.01円までの数で打つ/);
    put(cost(), "83.33");
    row("rows", "白");
    row("rows", "紺");
    assert.match(text("pane"), /今回の原価83.33円/);
    // 届いた日。先の日と、1 年より前の日は受けない
    put($("bday"), "2026-12-23");
    row("rows", "白"); // ほかの行を押しても、知らせと打った日は残る
    assert.match(text("bdate"), /1年前から今日までの日を選ぶ/);
    eq($("bday").value, "2026-12-23");
    nav("商品");
    eq(face(), "box");
    put($("bday"), "2026-12-18");
    eq([text("trail"), text("bdate")], ["仕入れみどり糸店 12月18日", "届いた日"]);
    // 消した仕入れは、ほかの画面を見た後も戻せる
    click($("bdel"));
    nav("商品");
    nav("仕入れ");
    click($("bundo"));
    row("blist", "12月18日");
    eq($("rows").children.length, n);
    // 前に入れた仕入れを取り消すと、在庫が戻り、同じ中身の、途中の仕入れになる
    nav("仕入れ");
    row("blist", "12月10日");
    const stock = () => $("rows").children[0].children[3].textContent;
    eq([$("bdate").hidden, qty(0).readOnly], [true, true]);
    click($("bdel"));
    eq([qty(0).value, qty(0).readOnly, stock()], ["3", false, "1"]);
    eq([text("bdel"), $("go").hidden], ["この仕入れを消す", false]);
  },
};
SCENES[Object.keys(SCENES)[process.env.SEED]]();
assert.doesNotMatch(d.body.textContent, /undefined|NaN|Infinity|∞/);
process.exit(0);

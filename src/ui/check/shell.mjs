// 外側の形（D-208）: check24.mjs が通らない境と、ほかの操作との重なり。下絵とアプリで比べ、決まりは両方で確かめる
import assert from "node:assert";
import { open } from "./open.mjs";

const eq = assert.strictEqual;
/** 決まった幅の窓で開いた画面。size は窓の大きさを変え、その後の画面も記録に残す */
async function at(width, scene = "", edit = undefined) {
  const x = await open(scene, edit, width);
  const { w, d, $ } = x;
  const key = (k, e = d.activeElement) =>
    e.dispatchEvent(new w.KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true }));
  return {
    ...x,
    key,
    size(W, H = 700) {
      w.happyDOM.setViewport({ width: W, height: H });
      w.dispatchEvent(new w.Event("resize"));
      key("Shift", d.body); // 窓の event は記録に残らないので、何もしないキーで 1 行残す
    },
    shape: () => ["float", "shut"].filter((c) => d.body.classList.contains(c)).join(),
    now: () => Number($("grip").getAttribute("aria-valuenow")),
    point: (t, x, button = 0) =>
      $("grip").dispatchEvent(new w.MouseEvent(t, { clientX: x, button, bubbles: true })),
  };
}
const SCENES = [
  async function 窓の幅の境とメニュー() {
    const { $, d, size, shape, click, key, nav } = await at(1280);
    eq(shape(), "");
    size(1279);
    eq(shape(), "float,shut");
    key("Escape", d.body); // 閉じているときの Esc は何もしない
    click($("menub"));
    eq($("menub").getAttribute("aria-expanded"), "true");
    size(1200); // 重ねて開いたまま、狭いままで大きさを変えても閉じない
    eq(shape(), "float");
    $("hq").focus();
    eq(shape(), "float,shut", "メニューの外へ移ると閉じる");
    eq(d.activeElement.id, "hq", "移った先の焦点は取らない");
    click($("menub"));
    d.activeElement.blur(); // 本物は、押せる物の無い所を押すと、先に焦点が外れる
    click(d.querySelector("#home h2"));
    eq(shape(), "float,shut");
    eq(d.activeElement.id, "menub", "閉じた後の焦点は、ボタンへ戻す");
    size(1280);
    eq(shape(), "");
    size(1000);
    click($("menub"));
    size(1366);
    size(1000);
    eq(shape(), "float,shut", "広げて戻すと、重ねて開いた形は残らない");
    size(1280);
    d.querySelector('nav [data-go="take"]').focus();
    click($("menub"));
    eq(d.activeElement.id, "menub", "畳むメニューの中の焦点は、ボタンへ移す");
    nav("売上");
    eq(shape(), "shut", "並べる広さがあれば、行き先を選んでも手で畳んだまま");
    size(1000);
    click($("menub"));
    size(1280);
    eq(shape(), "", "重ねて開いたまま広げたら、手で畳んだ後でも並べて開く");
  },
  async function 右の枠の幅() {
    const x = await at(1366);
    const { $, d, key, now, nav, size, point, click, press, put } = x;
    nav("商品");
    $("grip").focus();
    key("ArrowUp");
    eq(now(), 360, "上下の矢印では動かない");
    point("pointerdown", 1000, 2);
    point("pointermove", 900);
    eq(now(), 360, "右のボタンでは掴まない");
    point("pointerdown", 1000);
    point("pointermove", 990);
    point("lostpointercapture", 990);
    point("pointermove", 900);
    eq(now(), 370, "掴みが外れたら、離したのと同じ");
    size(1280);
    eq(
      $("grip").getAttribute("aria-valuemax"),
      "364",
      "メニューを並べている間は、一覧に 720 を残す",
    );
    click($("menub"));
    eq($("grip").getAttribute("aria-valuemax"), "480", "手で畳めば、一覧に残すのは 640");
    click($("menub"));
    size(960);
    eq(now(), 320);
    key("ArrowLeft", $("grip"));
    size(1366);
    eq(now(), 370, "出せない幅へ押しても、選んだ幅は変わらない");
    click($("nopen"));
    eq($("grip").parentElement.id, "goods");
    for (const t of [
      "仕入れ",
      "棚卸し",
      "在庫の履歴",
      "取引先",
      "バックアップ",
      "設定",
      "売価の一括変更",
      "ホーム",
    ]) {
      nav(t);
      eq(now(), 370, t);
    }
    click(d.querySelector("nav [data-c=size]"));
    size(1366);
    eq($("grip").getAttribute("aria-valuemax"), "450");
    click(d.querySelector("#cpane [data-act=csize]:last-of-type"));
    eq($("grip").getAttribute("aria-valuemax"), "480", "文字「小さい」を選ぶと、すぐに合わせ直す");
    point("pointerdown", 1000);
    point("pointermove", 991);
    point("pointerup", 991);
    size(960);
    // まとめて登録の結果（D-215）は、一覧の場所に出る。境目は付けない
    nav("商品を登録");
    press("gpane", "まとめて登録");
    const e = new x.w.Event("paste", { bubbles: true, cancelable: true });
    const rows = [
      ["JAN", "商品名", "メーカー", "売価", "原価", "単位", "部門", "数量"],
      ["", "見本の糸", "みどり糸", 500, 300, "玉", "毛糸", 1],
    ];
    e.clipboardData = { getData: () => rows.map((r) => r.join("\t")).join("\n") };
    d.querySelector("#klist [data-c=jan]").dispatchEvent(e);
    click($("kgo"));
    while ($("cgo").disabled) click($("cdlg").querySelector('[data-ok][aria-pressed="false"]'));
    click($("cgo"));
    eq($("kdone").hidden, false);
    size(1000);
    eq($("grip").closest("#bulk") === null, true);
    // 紙を出している間は、右の枠が無い。刷ってホームへ戻り、もう一度開いても、境目は売上に在る
    nav("売上");
    for (const t of ["紙を見る", "刷る", "ホームへ戻る"]) press("sales", t);
    nav("売上");
    eq($("grip").parentElement.id, "sales");
    // 数を打つ途中で境目を掴んでも、焦点が動かず、打ちかけの数を保存しない
    nav("棚卸し");
    const box = d.activeElement;
    put(box, 12);
    const down = new x.w.MouseEvent("mousedown", { bubbles: true, cancelable: true });
    point("pointerdown", 1000);
    if ($("grip").dispatchEvent(down)) $("grip").focus(); // 止めなければ、本物は焦点を移す
    point("pointermove", 990);
    point("pointerup", 990);
    eq(d.activeElement === box, true, "打っている欄の焦点");
    eq(box.value, "12");
    eq($("twill").textContent, `${box.closest("tr").dataset.name} 12本`, "まだ保存していない");
  },
  async function 足すボタンと保存の失敗() {
    const { $, d, nav, click, row, put } = await at(1000);
    const hidden = () => ["more", "bnewbox", "bnew"].map((id) => $(id).hidden).join();
    nav("仕入れ");
    eq(hidden(), "true,false,true");
    row("blist", "みどり糸");
    eq(hidden(), "true,true,false");
    click($("bnew"));
    eq($("bulk").hidden, false);
    nav("仕入れ");
    row("blist", "ひかり産業12月4日"); // 済んだ仕入れ
    eq($("box").hidden, false);
    eq(hidden(), "true,true,true");
    nav("商品");
    eq(hidden(), "false,true,true");
    click($("more"));
    eq(hidden(), "true,true,true");
    nav("バックアップ");
    click(d.querySelector("[data-act=ufail]"));
    nav("商品");
    click(d.querySelector("#gpane [data-act=count]"));
    put(d.querySelector("#gpane [data-job]"), 3);
    click($("ggo"));
    eq(d.body.classList.contains("lost"), true);
    click($("menub"));
    nav("売上"); // 重ねたメニューから移ろうとしても、先に聞く
    eq($("lostgo").hidden, false);
    eq($("goods").hidden, false);
    click($("lostdo"));
    eq(d.body.classList.contains("lost"), false);
  },
  async function 確認の窓とメニューと開けない画面() {
    const { $, d, nav, click, row, size, shape } = await at(1366);
    nav("仕入れ");
    row("blist", "みどり糸");
    size(1000);
    click($("menub"));
    click($("go"));
    eq($("cdlg").open, true);
    eq(shape(), "float,shut");
    size(1366);
    size(960, 600);
    eq($("cdlg").open, true, "窓の大きさを変えても、確認の窓は開いたまま");
    click($("menub")); // 後ろのボタンは本物では押せない。押されても、窓の中身は変わらない
    click($("cstop"));
    eq(d.querySelector("#box").hidden, false);
    // 開けないときは、メニューのボタンも出さない
    const boot = await at(1000, "#broken");
    eq(boot.$("menub").hidden, true);
    boot.click(boot.d.querySelector("[data-act=bootpick]"));
    eq(boot.$("menub").hidden, true);
    (await at(1000, "#empty")).nav("仕入れ");
  },
  async function 今日へ戻る() {
    const { $, w, nav, click, press, put, row } = await at(1100);
    nav("売上");
    row("slist", "ウール毛糸");
    assert.match($("spane").textContent, /750円 × 10玉/);
    const today = $("stitle").textContent;
    eq($("stoday").disabled, true);
    click($("sprev"));
    click($("ssum")); // 内訳を見ている日から
    click($("stoday"));
    eq($("stitle").textContent, today);
    put($("sq"), "コットン");
    click($("slist").querySelector("[data-sall]"));
    eq($("stoday").hidden, true, "全部の日から探している間は出さない");
    put($("sq"), "");
    click($("sprev"));
    click($("smonth"));
    click($("sprev"));
    click($("stoday"));
    eq($("cmonth").value, "12");
    click($("smode"));
    click($("sprev"));
    click($("stoday"));
    eq($("cyear").value, "2026");
    click($("sday"));
    eq($("stoday").disabled, false, "見ていた前の日へ戻る");
    // 狭い窓で隠す列（単価・支払い・JAN）は、行を押せば右の枠か、そこから開く商品の画面で読める
    const pane = () => $("spane").textContent;
    const cur = () => $("slist").querySelector("tr.cur");
    const month = (v) => {
      $("cmonth").value = String(v);
      $("cmonth").dispatchEvent(new w.Event("change", { bubbles: true }));
    };
    nav("売上");
    for (const per of ["smonth", "smode"]) {
      click($(per));
      const sum = pane();
      put($("sq"), "ウール");
      for (const no of [...$("slist").querySelectorAll("tr")].map((r) => r.dataset.no)) {
        if (!no) continue; // 「ほかの日に○件」の行
        const line = $("slist").querySelector(`[data-no="${no}"]`);
        const [, name, each, n, pay] = [...line.children].map((c) => c.textContent);
        click(line.querySelector("td"));
        const want = [`${pay}、番号 ${no}`, `${name}\n${each} × ${n}玉`];
        eq(want.filter((t) => !pane().includes(t)).join(), "", `${per} の検索で選んだ会計`);
      }
      eq(pane().includes("次の会計へ"), false, "探した結果の外へ移るボタンは出さない");
      put($("sq"), "無い言葉");
      eq(pane(), sum, "見つからなければ、集計に戻る");
      put($("sq"), "ウール");
      put($("sq"), "");
      eq(pane(), sum, "検索をやめたら、集計に戻る");
    }
    click($("smonth"));
    put($("sq"), "ウール");
    month(11);
    assert.match(cur()?.textContent ?? "", /^11月/, "月を替えたら、その月の結果から選び直す");
    eq(pane().includes(`番号 ${cur().dataset.no}`), true);
    put($("sq"), "無い言葉");
    click($("sday"));
    assert.match(pane(), /番号/, "見つからないまま日へ戻っても、その日の会計を出す");
    // 月の検索で開いた会計に答えると、探す言葉に合わなくなっても、答えた会計を出したままにする
    click($("smonth"));
    month(12);
    put($("sq"), "金額だけ");
    press("spane", "取り寄せ");
    assert.match(pane(), /番号 1044.*取り寄せの商品/s);
    put($("sq"), "");
    click($("sgoods"));
    for (const r of $("slist").children) {
      const [name, no] = [...r.children].map((c) => c.textContent);
      click(r.querySelector("td"));
      const goods = pane().includes("この商品を見る");
      eq(goods || no === "—" || pane().includes(`JAN ${no}`), true, `${name} の JAN`);
      eq(goods && pane().includes("JAN"), false, `${name} の JAN は、商品の画面で読む`);
    }
    // 棚卸しの前回: 1 商品の面が出ない 2 つの場面でも、押した行の名と前回が、右の枠のいちばん上に出る
    const t = await at(960);
    const rows = t.$("tlist").children;
    const readPrev = (least) => {
      eq(rows.length >= least, true, `行が ${rows.length} しか無い`);
      for (let k = 0; k < rows.length; k++) {
        const want = `${rows[k].dataset.name} 前回 ${rows[k].children[3].textContent.replace("—", "なし")}`;
        t.$("tpane").scrollTop = 50;
        t.click(rows[k].querySelector("td"));
        const [name, list] = t.$("tpane").firstElementChild.children;
        const [dt, dd] = list?.querySelectorAll("dt, dd") ?? [];
        eq(
          `${name?.textContent} ${dt?.textContent} ${dd?.textContent.replace(/(\d)\D+$/, "$1")}`,
          want,
        );
        eq(t.$("tpane").scrollTop, 0, "下まで動かしてあっても、上に戻す");
      }
    };
    t.nav("棚卸し");
    t.click(t.$("tzerob"));
    readPrev(14);
    eq(t.$("tpane").textContent.includes(`チェックした${rows.length}商品`), true);
    t.click(t.$("tzerob"));
    t.click(t.$("tall"));
    for (let b; (b = t.d.querySelector("#tlist input.blank")); ) {
      b.focus();
      t.put(b, 1);
      t.click(t.$("tgo"));
    }
    t.click(t.$("tgo"));
    t.click(t.$("tgo"));
    eq(t.$("tnow").textContent, "終わりました。");
    readPrev(16);
    // 金額だけの会計は、数が 1 でなくても、一覧と同じに単価と数を出さない
    const two = await at(960, "", (js) =>
      js.replace(/(["']{2}, (?:n: )?)1(, (?:yen: )?500\b)/, "$12$2"),
    );
    two.nav("売上");
    two.row("slist", "金額だけ");
    assert.match(two.$("spane").textContent, /番号 1044.*金額だけ500円/s);
  },
  async function 売上の一覧と右の枠() {
    const { $, w, nav, click, press, put } = await at(960);
    const no = () =>
      /番号 (\d+)$/.exec($("spane").querySelector("p.quiet")?.textContent)?.[1] ?? "集計";
    const list = () => [...new Set([...$("slist").children].map((r) => r.dataset.no))];
    /** 右の枠の会計が、一覧の選んだ行と同じか、集計。その番号を返す */
    const same = (what) => {
      const cur = $("stable").hidden ? null : $("slist").querySelector("tr.cur");
      eq(no(), cur?.dataset.no ?? "集計", what);
      return no();
    };
    const sort = (v) => {
      $("ssort").value = v;
      $("ssort").dispatchEvent(new w.Event("change", { bubbles: true }));
    };
    const pick = (n) => click($("slist").querySelector(`[data-no="${n}"] td`));
    nav("売上");
    for (const per of ["smonth", "smode", "sday"]) {
      sort("yen");
      click($(per));
      same(`${per} を開いた`);
      put($("sq"), "現金"); // 金額が多い順のまま探す
      eq(list().includes(same(`${per} で探した`)), true);
      const [, second] = list();
      pick(second);
      put($("sq"), "現金 円"); // 当たらない言葉
      eq(same(`${per} で見つからない`), "集計");
      put($("sq"), "現金");
      pick(second);
      put($("sq"), "現 金");
      eq(same(`${per} で言葉を変えた`), second, "残っていれば、選んだまま");
      for (const v of ["n", "t", "yen"]) {
        const was = list().filter(Boolean).at(-1); // いちばん下は、並びを替えると 60 件から外れることがある
        pick(was);
        sort(v);
        eq(same(`${per} の並びを ${v} にした`), list().includes(was) ? was : list()[0]);
      }
      const all = $("slist").querySelector("[data-sall]");
      if (all) {
        click(all);
        sort("t");
        same(`${per} から、全部の日を探した`);
      }
      put($("sq"), "");
      eq(same(`${per} の検索を消した`) === "集計", per !== "sday");
      sort("yen");
      put($("sq"), "現金 円");
      click($("sgoods"));
      click($("stime"));
      eq(same(`${per} を商品ごとから戻した`) === "集計", per !== "sday");
      put($("sq"), "現金");
      click($(per === "sday" ? "smonth" : "sday"));
      eq(same(`${per} から期間を替えた`) === "集計", per === "sday");
      click($("sday"));
    }
    click($("smonth"));
    put($("sq"), "現金");
    for (let n = 0; n < 3; n++) {
      click($("sprev"));
      eq(list().includes(same("月を替えた")), true);
    }
    // 答えて言葉に合わなくなった会計は、次に探すか並べ替えるまで出したまま。探している間は、一覧に無い会計へ移るボタンを出さない
    click($("sday"));
    put($("sq"), "金額だけ");
    press("spane", "取り寄せ");
    eq(no(), "1044");
    eq($("spane").textContent.includes("次の会計へ"), false);
    sort("t");
    eq(same("答えた後に並べ替えた"), "集計");
  },
];
await SCENES[Number(process.env.SEED)]();
process.exit(0);

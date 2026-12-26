// 仕入れ: 一覧から1件を開き、読んで足し、違いを決めて在庫に入れる
import {createRequire} from "node:module"; import fs from "node:fs"; import assert from "node:assert"; import {yes} from "../../yes.mjs";
const {Window}=await import(createRequire(process.cwd()+"/package.json").resolve("happy-dom").replace(/\.cjs$/,".js"));
const html=fs.readFileSync(process.argv[2],"utf8"); const m=html.match(/<script>([\s\S]*)<\/script>/);
const w=new Window(); w.document.write(html.replace(m[0],"")); new Function("window","document",m[1])(w,w.document);
const d=w.document,$=i=>d.getElementById(i),P=$("pane"),inp=(e,v)=>{e.value=String(v);e.dispatchEvent(new w.Event("input",{bubbles:true}))},key=(e,k)=>e.dispatchEvent(new w.KeyboardEvent("keydown",{key:k,bubbles:true}));
const nav=n=>[...d.querySelectorAll("nav button")].find(b=>b.textContent===n).click(),K=n=>[...$("rows").children].find(r=>r.children[0].textContent+r.children[1].textContent+r.children[2].textContent===n);
const cells=n=>[...K(n).children].slice(3).map(c=>c.querySelector("input")?.value??c.textContent),title=()=>P.querySelector("h2").textContent,B=(t,p=P)=>{const b=[...p.querySelectorAll("button")].find(b=>b.textContent.startsWith(t));assert.ok(b,t+": "+p.textContent);b.click();look()};
const look=()=>{for(const x of d.querySelectorAll(".mk"))assert.ok(x.textContent.length<=10,x.textContent);for(const e of [P,$("will")])assert.ok((e.textContent.match(/。/g)||[]).length<=2,e.textContent)};
const scan=v=>{inp($("bq"),v);key($("bq"),"Enter");look()},at=n=>{K(n).querySelector("td").click();look()},list=()=>[...$("blist").children].map(r=>r.textContent);
// 一覧: いろいろな相手の仕入れが、途中と済みに分かれて並ぶ
nav("仕入れ");assert.equal($("boxes").hidden,false);assert.equal(list()[0],"途中");assert.match(list()[1],/^みどり糸店12月22日4191玉足りないほか2$/);assert.match(list()[2],/^さくら手芸12月19日215伝票を待つ$/);assert.equal(list()[3],"済み");assert.equal(list().length,8);
const row=n=>$("blist").querySelectorAll("tr[data-d]")[n].querySelector("td").click();
row(0);assert.equal(d.querySelector("nav [aria-current]").textContent,"仕入れ");assert.equal(d.activeElement===$("bq"),true);assert.deepEqual(cells("コットン糸赤"),["1","2","3","1玉足りない"]);assert.deepEqual(cells("コットン糸青"),["0","4","3","1玉多い"]);assert.deepEqual(cells("ファスナー20cm紺"),["3","10","13","原価が上がった"]);
// 読むと1つ増え、同じ商品は同じ行に足す。欄はそのまま次を読める
scan("2900000000004");assert.deepEqual(cells("コットン糸黒"),["2","1","3",""]);assert.equal(d.activeElement===$("bq"),true);scan("２９００００００００００４");assert.deepEqual(cells("コットン糸黒"),["2","2","4",""]);assert.equal($("rows").children.length,5);assert.equal(title(),"コットン糸 黒");
// 名前なら候補から選び、数を打つ。数がまだの間は在庫に入らない
inp($("bq"),"かぎ針");assert.equal(title(),"届いた商品を選ぶ");assert.equal(P.querySelectorAll(".pick2").length,3);B("かぎ針 5号");assert.equal(d.activeElement===K("かぎ針5号").querySelector("input"),true);assert.deepEqual(cells("かぎ針5号"),["2","","—","数がまだ"]);inp(d.activeElement,"99999");assert.match(cells("かぎ針5号")[3],/大きすぎる/);inp(d.activeElement,"３");key(d.activeElement,"Enter");assert.equal(d.activeElement===$("bq"),true);assert.deepEqual(cells("かぎ針5号"),["2","3","5",""]);
// 伝票と違うときだけ、伝票の数を打つ
at("かぎ針5号");B("伝票と数が違う");inp(P.querySelector("[data-slip]"),"");B("決める");assert.equal(P.querySelector(".err").textContent,"数を打つ");inp(P.querySelector("[data-slip]"),2);B("決める");assert.equal(cells("かぎ針5号")[3],"1本多い");B("買い取る");assert.deepEqual(cells("かぎ針5号"),["2","3","5",""]);
at("コットン糸黒");B("伝票と数が違う");inp(P.querySelector("[data-slip]"),2);B("決める");assert.equal(cells("コットン糸黒")[3],"");B("この商品を消す");assert.equal(K("コットン糸黒"),undefined);
at("コットン糸白");B("原価が違う");inp(P.querySelector("[data-cost]"),300);B("決める");assert.match(P.textContent,/原価が10円下がった前の原価310円今回の原価300円/);B("500円のまま売る");
at("コットン糸赤");assert.equal(P.querySelector(".big").textContent,"入荷前1→入荷後3");B("後で届く");assert.equal(cells("コットン糸赤")[3],"あと1玉届く");at("コットン糸青");B("返す");assert.equal(cells("コットン糸青")[3],"1玉を返す");B("選び直す");B("返す");
at("ファスナー20cm紺");B("売価を変える");inp(P.querySelector("[data-price]"),170);assert.ok($("go").hidden===false);console.log($("now").textContent,"|",$("will").textContent);assert.equal($("will").textContent,"＋21点5商品");
// 入れた後も、入荷前と入荷後が残る。結果にも見出しが付く
$("go").click();yes($,1);look();assert.match(P.querySelector(".res").textContent,/店の在庫入荷前入荷後コットン糸 赤13/);assert.deepEqual(cells("コットン糸赤"),["1","2","3","あと1玉届く"]);assert.ok($("go").hidden);assert.equal($("now").textContent,"残りは3つです。");
nav("商品");inp($("q"),"コットン糸 青");assert.equal($("gpane").querySelector(".big").textContent,"3玉");nav("仕入れ");assert.match(list()[1],/あと1玉届くほか2/);
nav("ホーム");assert.match($("todo").children[0].textContent,/みどり糸店からの仕入れ12月22日に届いた分残りは3つです。コットン糸 赤は、あと1玉届く/);assert.match($("todo").children[1].textContent,/さくら手芸からの仕入れ/);$("todo").children[0].querySelector("button").click();assert.equal(title(),"コットン糸 赤");
B("届いた");assert.deepEqual(cells("コットン糸赤"),["3","3","4","あと1玉入れる"]);at("コットン糸青");B("返した");at("ファスナー20cm紺");B("値札を替えた");$("go").click();yes($);assert.equal($("now").textContent,"この仕入れは終わりました。");$("bye").click();assert.equal(list()[0],"途中");assert.match(list()[1],/^さくら手芸/);assert.match(list()[3],/^みどり糸店12月22日5\d+済み$/);
// 新しい仕入れ: 相手を選ぶだけで始まる。店にない商品は、登録して戻れる。済んだものは直せない
$("bnewbox").click();assert.match($("dlg").textContent,/どこから届きましたかみどり糸店さくら手芸メーカーから直接ひかり産業やめる/);B("ひかり産業",$("dlist"));assert.equal($("trail").textContent,"仕入れひかり産業 12月22日");assert.equal($("now").textContent,"まだ商品がありません。");assert.ok($("go").hidden&&$("bye").hidden);scan("2900000000999");assert.equal(title(),"店にない商品です");B("＋ 商品を登録");assert.equal($("bulk").hidden,false);assert.equal($("trail").textContent,"仕入れひかり産業 12月22日商品を登録");
const C=(k,c)=>$("klist").children[k].querySelector(`[data-c=${c}]`);assert.equal(C(0,"jan").value,"2900000000999");inp(C(0,"name"),"花ボタン");inp(C(0,"price"),110);inp(C(0,"cost"),50);inp(C(0,"qty"),6);$("kdept").value="手芸等材料";$("kdept").dispatchEvent(new w.Event("change",{bubbles:true}));B("＋ 色違いの行",$("bulk"));inp(C(1,"color"),"赤");$("kgo").click();
// 在庫に入れるまでは下書き。商品の一覧には出ず、同じ番号を読めば数が増える
assert.equal($("box").hidden,false);assert.deepEqual(cells("花ボタン"),["0","6","6","新しい商品"]);assert.deepEqual(cells("花ボタン赤"),["0","","—","数がまだ"]);nav("商品");inp($("q"),"花ボタン");assert.equal($("list").querySelectorAll("[data-name]").length,0);nav("仕入れ");$("blist").querySelector("[data-d] td").click();scan("2900000000999");assert.equal(cells("花ボタン")[1],"7");inp(K("花ボタン赤").querySelector("input"),1);$("go").click();yes($);assert.deepEqual(cells("花ボタン"),["0","7","7","入れた"]);nav("商品");inp($("q"),"花ボタン");assert.equal($("list").querySelectorAll("[data-name]").length,2);
nav("仕入れ");const old=[...$("blist").querySelectorAll("tr[data-d]")].find(r=>/12月10日/.test(r.textContent));old.querySelector("td").click();assert.ok($("bfind").hidden&&$("go").hidden);assert.ok([...$("rows").querySelectorAll("input")].every(e=>e.readOnly));assert.ok(!P.querySelector("[data-act]"));assert.deepEqual(cells("かぎ針3号"),["2","3","5","入れた"]);console.log("OK");process.exit(0)

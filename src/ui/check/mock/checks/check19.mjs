// 棚卸し: メーカーごとに片づける。売れた商品: 日・月・年（TD-1704〜1708）
import {createRequire} from "node:module"; import fs from "node:fs"; import assert from "node:assert"; import {yes} from "../../yes.mjs";
const {Window}=await import(createRequire(process.cwd()+"/package.json").resolve("happy-dom").replace(/\.cjs$/,".js"));
const html=fs.readFileSync(process.argv[2],"utf8"); const m=html.match(/<script>([\s\S]*)<\/script>/);
const w=new Window(); w.document.write(html.replace(m[0],"")); new Function("window","document",m[1])(w,w.document);
const d=w.document,$=i=>d.getElementById(i),nav=n=>[...d.querySelectorAll("nav button")].find(b=>b.textContent===n).click(),inp=(e,v)=>{e.value=String(v);e.dispatchEvent(new w.Event("input",{bubbles:true}))},key=(e,k)=>e.dispatchEvent(new w.KeyboardEvent("keydown",{key:k,bubbles:true})),sel=(id,v)=>{$(id).value=v;$(id).dispatchEvent(new w.Event("change",{bubbles:true}))};
const N=()=>[...$("tlist").querySelectorAll("[data-name]")].map(r=>r.dataset.name),I=n=>[...$("tlist").children].find(r=>r.dataset.name===n).querySelector("input"),opt=n=>[...$("tmaker").options].find(o=>o.value===n).textContent,T=()=>[...$("trail").children].map(x=>x.textContent).join(" › ");
// 数えた日は聞かない。初めは、まだの商品だけが並ぶ
nav("棚卸し");assert.doesNotMatch($("take").textContent,/紙に/);assert.equal($("tleft").getAttribute("aria-pressed"),"true");assert.ok(!N().includes("かぎ針 3号")&&N().includes("ファスナー 20cm 白"));assert.match($("tnow").textContent,/^あと\d+品です。数え直す商品が1つあります。$/);
// メーカーで絞ると、あといくつかが出て、終わると済みになる
assert.equal(opt("竹針工房"),"竹針工房　あと2");sel("tmaker","竹針工房");assert.deepEqual(N(),["かぎ針 4号","かぎ針 5号"]);assert.equal(d.activeElement===I("かぎ針 4号"),true);inp(d.activeElement,1);key(d.activeElement,"Enter");assert.equal(opt("竹針工房"),"竹針工房　あと1");assert.equal(d.activeElement===I("かぎ針 5号"),true);inp(d.activeElement,2);key(d.activeElement,"Enter");assert.equal(opt("竹針工房"),"竹針工房　済み");$("tleft").click();assert.match($("tlist").textContent,/ここは全部数えました/);
// 今日もう売れた商品には、それを先に見せる
sel("tmaker","");I("綿テープ 2cm 生成り").focus();assert.match($("tpane").textContent,/今日、3本売れました。今、棚にある数を打ってください。/);I("コットン糸 黒").focus();assert.doesNotMatch($("tpane").textContent,/今日/);
// 読むと、絞り込みに関わらずその商品へ行き、打つと次を読める。数え終えた商品も直せる
sel("tmaker","はな服飾");inp($("tq"),"2900000000008");key($("tq"),"Enter");assert.equal(d.activeElement===I("かぎ針 3号"),true);inp(d.activeElement,3);key(d.activeElement,"Enter");assert.equal(d.activeElement===$("tq"),true);assert.equal($("tleft").getAttribute("aria-pressed"),"true");
inp($("tq"),"かぎ針 3");assert.match($("tlist").textContent,/もう数えた商品です/);
// 棚にあるのに登録がない商品は、登録して戻れる
inp($("tq"),"2900000000888");$("tlist").querySelector("[data-treg]").click();assert.equal(T(),"2026年の棚卸し › 1つずつ登録");assert.equal($("rjan").value,"2900000000888");for(const [i,v] of [["rname","貝ボタン"],["rcost",30],["rprice",80]])inp($(i),v);sel("rdept","手芸等材料");$("rgo").click();$("trail").querySelector("button").click();assert.ok(N().includes("貝ボタン"));
// 棚卸しの右に、売価と原価が出る
nav("棚卸し");I("コットン糸 黒").focus();assert.match($("tpane").textContent,/売価500円原価310円前回2玉メーカーみどり糸/);
// 在庫なしは、チェックを入れた商品だけ。入れなかった商品はまだのまま残り、後から直せる
const Z=n=>[...$("tlist").children].find(r=>r.dataset.name===n).querySelector(".chk"),left0=N().length;$("tzerob").click();assert.equal($("tlist").querySelectorAll('[aria-pressed="true"]').length,0);assert.ok($("tgo").hidden);assert.equal($("tlist").querySelector("input")===null,true);Z("コットン糸 生成り").click();Z("ファスナー 30cm 紺").click();sel("tmaker","みどり糸");Z("コットン糸 黒").click();Z("コットン糸 黒").click();sel("tmaker","");
assert.match($("tpane").textContent,/チェックした2商品コットン糸 生成りアプリでは1玉ファスナー 30cm 紺/);assert.equal($("twill").textContent,"2商品");$("tall").click();assert.equal(N().length,left0);assert.equal($("tgo").textContent,"在庫なしにする");$("tgo").click();yes($,1);$("tleft").click();assert.equal(N().length,left0-2);assert.ok(N().includes("コットン糸 黒"));$("tall").click();assert.equal(I("コットン糸 生成り").value,"0");inp(I("コットン糸 生成り"),1);I("コットン糸 生成り").focus();key(I("コットン糸 生成り"),"Enter");
nav("棚卸し");$("tzerob").click();Z("コットン糸 黒").click();assert.equal($("tzerob").textContent,"やめる");$("tzerob").click();assert.equal($("tzerob").textContent,"在庫なしをまとめて選ぶ");assert.ok(N().includes("コットン糸 黒"));assert.equal(I("コットン糸 黒").value,"");
// 売上: 会計ごとの一覧に、単価と数が出る。何種類か売れた会計は商品ごとに行が分かれ、合計は変わらない
nav("売上");const G=()=>[...$("slist").children].map(r=>[...r.children].map(c=>c.textContent)),num=t=>+t.replace("−","-").replace(/[^\d-]/g,""),B=(id,t)=>[...$(id).querySelectorAll("button")].find(b=>b.textContent.startsWith(t)).click(),H=()=>[...$("shead").children].map(x=>x.textContent),on=()=>["sday","smonth","smode","stime","sgoods"].filter(i=>$(i).getAttribute("aria-pressed")==="true").join();
const day=num($("swill").textContent.match(/[\d,]+円/)[0]);assert.deepEqual(H(),["時刻","商品","単価","数","支払い","金額","状態"]);assert.equal(on(),"sday,stime");assert.equal(G().reduce((n,r)=>n+num(r[5]),0),day);const two=G().findIndex(r=>r[0]==="11時32分");assert.deepEqual(G()[two].slice(0,6),["11時32分","かぎ針 3号","650円","1","現金","650円"]);assert.deepEqual(G()[two+1],["","ファスナー 20cm 白","150円","2","","300円",""]);
sel("ssort","yen");assert.equal(G()[0][1],"ウール毛糸 紺");sel("ssort","n");assert.equal(G()[0][3],"10");sel("ssort","t");
// 商品ごと: 同じ画面のまま、流れも紙のボタンも残る。並びは見方ごとに覚える
$("sgoods").click();assert.equal(on(),"sday,sgoods");assert.deepEqual(H(),["商品","JAN","単価","数","金額"]);assert.ok(!$("steps").hidden&&!$("sgo").hidden);assert.equal(G().reduce((n,r)=>n+num(r.at(-1)),0),day);const q=G().map(r=>num(r[3]));assert.deepEqual(q,[...q].sort((a,b)=>b-a));assert.ok(G().some(r=>r[0]==="綿テープ 2cm 生成り"&&r[1]==="2400000000012"&&r[2]==="220円"&&r[3]==="3"&&r[4]==="660円"));
// 期間を替えても、見方はそのまま
$("sprev").click();assert.equal(on(),"sday,sgoods");$("smonth").click();assert.equal(on(),"smonth,sgoods");assert.equal(H().at(-2),"前の月");const mo=G().reduce((n,r)=>n+num(r.at(-1)),0);assert.equal(num($("swill").textContent.match(/[\d,]+円/)[0]),mo);$("stime").click();assert.equal($("stime").textContent,"日ごと");assert.ok(!$("cal").hidden&&$("ssort").hidden);$("sgoods").click();
const top=G()[0],now=num(top[3]),was=num(top[4]);$("sprev").click();assert.equal(num(G().find(x=>x[0]===top[0])[3]),was);$("snext").click();$("slist").querySelector("td").click();assert.equal($("spane").querySelector("h2").textContent,top[0]);assert.match($("spane").textContent,new RegExp(`月ごとの数12月${now}\\D+11月${was}\\D`));
sel("ssort","name");inp($("sq"),"かぎ針");assert.ok(G().every(r=>r[0].startsWith("かぎ針")));$("sq").nextElementSibling.click();B("spane","この商品を見る");assert.equal(T(),"売上 › 商品");$("trail").querySelector("button").click();assert.equal(on(),"smonth,sgoods");assert.equal($("ssort").value,"name");
$("smode").click();assert.equal(on(),"smode,sgoods");assert.equal(H().at(-2),"前の年");$("stime").click();assert.equal($("stime").textContent,"月ごと");assert.match($("spane").textContent,/2026年の売上/);$("sday").click();assert.equal(on(),"sday,stime");
for(const m of d.querySelectorAll(".mk"))assert.ok(m.textContent.length<=10);console.log("OK");process.exit(0)

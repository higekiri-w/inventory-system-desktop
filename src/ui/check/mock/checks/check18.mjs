// 道筋と題名、探す欄の×、仕入れの始め方、売価の一括変更のリスト（TD-1702・1703）
import {createRequire} from "node:module"; import fs from "node:fs"; import assert from "node:assert";
const {Window}=await import(createRequire(process.cwd()+"/package.json").resolve("happy-dom").replace(/\.cjs$/,".js"));
const html=fs.readFileSync(process.argv[2],"utf8"); const m=html.match(/<script>([\s\S]*)<\/script>/);
const w=new Window(); w.document.write(html.replace(m[0],"")); new Function("window","document",m[1])(w,w.document);
const d=w.document,$=i=>d.getElementById(i),nav=n=>[...d.querySelectorAll("nav button")].find(b=>b.textContent===n).click(),inp=(e,v)=>{e.value=String(v);e.dispatchEvent(new w.Event("input",{bubbles:true}))},key=(e,k)=>e.dispatchEvent(new w.KeyboardEvent("keydown",{key:k,bubbles:true})),sel=(id,v)=>{$(id).value=v;$(id).dispatchEvent(new w.Event("change",{bubbles:true}))};
const B=(id,t)=>{const b=[...$(id).querySelectorAll("button")].find(b=>b.textContent.startsWith(t));assert.ok(b,t+": "+$(id).textContent);b.click()},T=()=>[...$("trail").children].map(x=>x.textContent).join(" › "),crumb=t=>[...$("trail").querySelectorAll("button")].find(b=>b.textContent===t).click(),up=()=>[...d.querySelectorAll("main")].filter(m=>!m.hidden).map(m=>m.id).join();
// どの画面にも題名が1つあり、サイドバーから入ると始めからになる
for(const b of [...d.querySelectorAll("nav button")]){b.click();assert.equal(d.querySelectorAll("#trail h1").length,1);assert.equal(d.querySelectorAll("main h1").length,0);assert.equal($("trail").children.length,1,b.textContent);assert.equal([...d.querySelectorAll("main")].filter(m=>!m.hidden).length,1);assert.equal(d.querySelectorAll("nav [aria-current]").length,1)}
nav("ホーム");assert.equal(T(),"ホーム");nav("商品");assert.equal(T(),"商品");assert.ok(!$("more").hidden&&$("bnewbox").hidden&&$("bnew").hidden);nav("商品を登録");assert.equal(T(),"商品を登録");assert.ok($("more").hidden);B("gpane","まとめて登録");assert.equal(T(),"商品を登録 › まとめて登録");
// 画面の中で移ると後ろに足され、戻ると絞り込みが残る
nav("商品");inp($("q"),"丸ゴム");$("nopen").click();sel("ndept","ゴム");$("nopen").click();B("gpane","在庫の履歴を見る");assert.equal(T(),"商品 › 在庫の履歴");$("wlist").querySelector("td").click();B("wpane","この会計を見る");assert.equal(T(),"商品 › 在庫の履歴 › 売上");crumb("在庫の履歴");assert.equal(up(),"hist");assert.equal($("wq").value,"丸ゴム 黒");assert.equal(T(),"商品 › 在庫の履歴");crumb("商品");assert.equal(up(),"goods");assert.equal($("q").value,"丸ゴム");assert.equal($("ndept").value,"ゴム");
// 探す言葉と絞り込みは、別々に消せる
const x=$("q").nextElementSibling;assert.equal(x.className,"clr");x.click();assert.equal($("q").value,"");assert.equal($("ndept").value,"ゴム");assert.equal(d.activeElement,$("q"));inp($("q"),"丸");$("nchips").querySelector("button").click();assert.equal($("ndept").value,"");assert.equal($("q").value,"丸");assert.equal(d.querySelectorAll('input[type="search"]').length,d.querySelectorAll(".sbox > .clr").length);
// 備考で見つかった商品には、その備考が出る
inp($("q"),"かぎ針 3号");B("gpane","備考を書く");inp($("gpane").querySelector("[data-note]"),"棚の奥");B("gpane","この備考にする");assert.equal($("list").querySelector(".hit"),null);inp($("q"),"棚の奥");assert.equal($("list").querySelector(".hit").textContent,"備考　棚の奥");
// 仕入れ: 青いボタンで相手を選ぶ。商品の登録は、商品の画面と同じ名前のボタン
nav("仕入れ");assert.ok(!$("bnewbox").hidden);$("bnewbox").click();B("dlg","やめる");assert.equal(up(),"boxes");$("bnewbox").click();B("dlist","さくら手芸");assert.equal(T(),"仕入れ › さくら手芸 12月22日");assert.equal($("bnew").textContent,$("more").textContent);$("bnew").click();assert.equal(T(),"仕入れ › さくら手芸 12月22日 › 商品を登録");crumb("さくら手芸 12月22日");assert.equal(up(),"box");crumb("仕入れ");assert.equal(up(),"boxes");
// 相手を選んだだけの仕入れは残らない。商品を足すと載り、在庫に入れる前なら消せて、戻せる
const D=()=>[...$("blist").querySelectorAll("tr[data-d]")].map(r=>r.textContent),n0=D().length;assert.ok(!D()[0].startsWith("さくら手芸12月22日"));$("bnewbox").click();B("dlist","さくら手芸");assert.ok($("bdel").hidden);inp($("bq"),"2900000000009");key($("bq"),"Enter");nav("仕入れ");assert.equal(D().length,n0+1);assert.match(D()[0],/^さくら手芸12月22日11/);
$("blist").querySelector("tr[data-d] td").click();$("bdel").click();assert.equal(up(),"boxes");assert.equal(D().length,n0);assert.equal($("bwill").textContent,"さくら手芸 12月22日の仕入れを消しました。");$("bundo").click();assert.equal(D().length,n0+1);assert.ok($("bundo").hidden);$("blist").querySelector("tr[data-d] td").click();$("rows").children[0].querySelector("td").click();B("pane","この商品を消す");nav("仕入れ");assert.equal(D().length,n0);
[...$("blist").querySelectorAll("tr[data-d]")].find(r=>/12月19日/.test(r.textContent)).querySelector("td").click();assert.ok($("bdel").hidden);
nav("ホーム");$("todo").querySelector('[data-go="box"]').click();assert.match(T(),/^ホーム › /);
// 売価の一括変更: 選ぶとリストに入る。色違いは1行で、分けられる
nav("売価の一括変更");const R=()=>[...$("xlist").children].map(r=>r.textContent),P=k=>$("xlist").children[k].querySelector("[data-f=price]"),C=k=>$("xlist").children[k].querySelector("[data-f=cost]"),st=k=>$("xlist").children[k].querySelector(".word").textContent;
assert.match(R()[0],/ここに並びます/);assert.ok($("xgo").hidden);assert.equal($("xhits").textContent,"");assert.ok($("xclear").hidden);inp($("xq"),"コットン糸");B("xhits","コットン糸");assert.match(R()[0],/^コットン糸5色 分ける500円×$/);assert.equal(d.activeElement,$("xq"));inp(P(0),"５５０");assert.equal(C(0).value,"341");assert.equal($("xwill").textContent,"5商品の売価を変えます");
$("xlist").querySelector("[data-split]").click();assert.equal(R().length,5);assert.equal(P(4).value,"550");$("xlist").children[4].querySelector("[data-del]").click();assert.equal(R().length,4);
// 一覧から選ぶ: 絞り直しても選んだものは残る。リストにあるものは出ない。Enter は、まだ打っていない次の行へ
const G=()=>[...$("pgrid").querySelectorAll("button")];$("xopenlist").click();assert.ok($("pickdlg").hasAttribute("open"));assert.ok($("pgo").disabled);assert.doesNotMatch($("pgrid").textContent,/コットン糸5色|コットン糸 赤/);inp($("pmaker"),"はな");G()[0].click();assert.equal(G()[0].getAttribute("aria-pressed"),"true");inp($("pmaker"),"竹針");const c0=G().length;$("pall").click();assert.equal($("pall").textContent,"この選択を外す");assert.match($("pgo").textContent,/^\d商品をリストに入れる$/);$("pstop").click();assert.equal(R().length,4);
$("xopenlist").click();assert.ok($("pgo").disabled);inp($("pmaker"),"竹針");$("pall").click();$("pgo").click();assert.ok(!$("pickdlg").hasAttribute("open"));const n=R().length;assert.equal(n,4+c0);assert.equal(d.activeElement,P(4));inp(P(4),700);key(P(4),"Enter");if(n>5)assert.equal(d.activeElement,P(5));for(let k=5;k<n;k++){inp(P(k),720);key(P(k),"Enter")}assert.equal(d.activeElement,$("xq"));
// 空にしても、次に足すまでは値段ごと戻せる
$("xclear").click();assert.match(R()[0],/ここに並びます/);$("xclear").click();assert.equal(R().length,n);assert.equal(P(4).value,"700");
// 読むとリストに入り、売価を打って Enter で次を読める。もうある商品はその行へ
inp($("xq"),"2900000000013");key($("xq"),"Enter");assert.equal(d.activeElement,P(n));assert.equal($("xq").value,"");inp(P(n),110);assert.equal(st(n),"今と同じ");inp(P(n),100);assert.equal(st(n),"下がる");inp(C(n),55);inp(P(n),"1234567");assert.match(st(n),/大きすぎる/);inp(P(n),"");inp($("xq"),"2900000000013");key($("xq"),"Enter");assert.equal(d.activeElement,P(n));inp($("xq"),"2900000000014");key($("xq"),"Enter");assert.match($("xhits").textContent,/藤色は、廃番の商品です/);assert.equal(R().length,n+1);inp($("xq"),"");
// 離れてもリストは残る。変えた行だけリストから消え、取り消すと戻る
nav("ホーム");assert.match($("todo").textContent,/売価の一括変更リストの\d商品を、まだ変えていません/);nav("売価の一括変更");assert.equal(R().length,n+1);assert.match($("xwill").textContent,/7商品の売価を変えます（まだの行が1つ残ります）/);$("xgo").click();assert.equal(R().length,1);assert.equal($("xdone").querySelectorAll("tbody tr").length,7);assert.match($("xdone").textContent,/コットン糸 赤500円550円/);B("xdone","取り消す");assert.equal(R().length,n+1);assert.equal(P(0).value,"550");$("xgo").click();B("xdone","続けて変える");
// 値札は在庫のある商品だけ。多ければ1行にまとまり、まとめて済む
nav("ホーム");assert.match($("todo").textContent,/値札\d商品の値札がまだ/);d.querySelector("[data-tags]").click();assert.ok([...$("list").querySelectorAll(".stock")].every(c=>parseFloat(c.textContent)>0));$("ggo").click();assert.match($("gwill").textContent,/商品の値札を替えました/);nav("ホーム");assert.doesNotMatch($("todo").textContent,/値札/);
// 話し合っていない機能は出さない。自動のバックアップは、店が PC を切る前
assert.doesNotMatch(d.body.textContent,/今は頼まない|発注した|足りないもの/);nav("バックアップ");assert.deepEqual([...$("utime").options].map(o=>parseInt(o.textContent)).filter(h=>h>=17),[]);
console.log("OK");process.exit(0)

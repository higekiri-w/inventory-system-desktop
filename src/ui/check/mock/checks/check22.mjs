// 返品・交換、Square への接続と商品を合わせる、使い始めの日・読み込み中・開けないとき（下絵 42）
import {createRequire} from "node:module"; import fs from "node:fs"; import assert from "node:assert"; import {yes} from "../../yes.mjs";
const {Window}=await import(createRequire(process.cwd()+"/package.json").resolve("happy-dom").replace(/\.cjs$/,".js"));
const html=fs.readFileSync(process.argv[2],"utf8"), m=html.match(/<script>([\s\S]*)<\/script>/), eq=assert.equal, has=assert.match, not=assert.doesNotMatch;
function start(scene=""){
  const w=new Window({url:"http://localhost/"+(scene&&"#"+scene)}); w.document.write(html.replace(m[0],"")); w.print=()=>{}; const errs=[];w.addEventListener("error",e=>errs.push(e.message)); new Function("window","document",m[1])(w,w.document);
  const d=w.document,$=i=>d.getElementById(i),T=i=>$(i).textContent, vis=()=>[...d.querySelectorAll("main")].filter(x=>!x.hidden).map(x=>x.id).join();
  const look=()=>{for(const x of d.querySelectorAll(".mk"))assert.ok(x.textContent.length<=10,x.textContent);for(const p of ["gpane","tpane","spane","cpane","lpane","upane","lwill"])assert.ok((T(p).match(/。/g)||[]).length<=(p==="cpane"&&$("clist").querySelector(".on")?.dataset.c==="reg"?4:2),p+": "+T(p));not(d.body.textContent.replace(m[1],""),/undefined|NaN/)};
  const nav=n=>{[...d.querySelectorAll("nav button")].find(b=>b.textContent===n).click();look()}, inp=(e,v)=>{e.value=String(v);e.dispatchEvent(new w.Event("input",{bubbles:true}))}, sel=(id,v)=>{$(id).value=v;$(id).dispatchEvent(new w.Event("change",{bubbles:true}))};
  const B=(id,t)=>{const b=[...$(id).querySelectorAll("button")].find(b=>b.textContent.startsWith(t));assert.ok(b,t+": "+T(id));b.click();look()}, big=n=>{nav("商品");$("ngone").value="all";[...$("list").children].find(r=>r.dataset.name===n)?.querySelector("td").click();return $("gpane").querySelector(".big").textContent};
  const conf=n=>{nav("設定");B("clist",n)};
  const key=()=>$("cpane").querySelector("[data-key]");
  return {w,d,$,T,nav,inp,sel,B,big,look,vis,conf,errs,key};
}
{ // 交換と返品: 在庫はもう直っていて、打ち直しを求めない。廃棄は1つで済み、取り消せる
  const {$,T,nav,B,big,sel,inp}=start(), row=t=>[...$("slist").children].filter(r=>r.textContent.includes(t)), no=n=>$("slist").querySelector(`[data-no="${n}"]`);
  nav("売上");const v=[...$("slist").querySelectorAll('[data-no="1041"]')].map(r=>[...r.children].map(c=>c.textContent));assert.deepEqual(v[0],["9時55分","ファスナー 20cm 紺","150円","−1","支払いなし","−150円","交換　戻った"]);assert.deepEqual(v[1],["","ファスナー 20cm 白","150円","1","","150円","渡した"]);
  eq($("swill").querySelector("b").textContent,"12,480円");no(1041).querySelector("td").click();has(T("spane"),/9時55分の交換.*0円戻った　ファスナー 20cm 紺−150円渡した　ファスナー 20cm 白150円元の会計12月19日在庫（直してあります）ファスナー 20cm 紺＋1本ファスナー 20cm 白−1本/);not(T("spane"),/確かめる/);
  inp($("sq"),"交換");eq($("slist").querySelectorAll('[data-no="1041"]').length,2);inp($("sq"),"");no(1041).querySelector("td").click();B("spane","売り物にできない");has(T("spane"),/廃棄にしました/);eq(big("ファスナー 20cm 紺"),"2本");nav("売上");no(1041).querySelector("td").click();B("spane","選び直す");eq(big("ファスナー 20cm 紺"),"3本");
  // 商品ごと・紙・履歴でも、数がそろう
  nav("売上");$("sgoods").click();has(row("ファスナー 20cm 紺")[0].textContent,/−1−150円/);nav("売上");$("sgo").click();has(T("paper"),/返品・交換（上の数と金額に入っています）.*9時55分交換で戻ったファスナー 20cm 紺−1本−150円交換で渡した/);has(T("paper"),/返金0円/);
  nav("売上");$("sprev").click();eq($("swill").querySelector("b").textContent,"18,350円");has(T("slist"),/返品　戻った/);$("sgo").click();has(T("paper"),/返金650円/);
  nav("在庫の履歴");sel("wkind","back");const h=[...$("wlist").children].map(r=>r.textContent);eq(h.length,3);has(h.join(),/返品で戻った＋1/);nav("ホーム");eq(T("hyest"),"昨日は18,350円でした。");
  // 新しい順は、時刻の順
  nav("売上");for(let k=0;k<4;k++){const t=[...$("slist").children].map(r=>r.children[0].textContent).filter(Boolean).map(x=>{const [a,b]=x.match(/\d+/g).map(Number);return a*60+b});assert.deepEqual(t,[...t].sort((a,b)=>b-a));$("sprev").click()}
}
{ // つなぐ: どの店かを確かめてからつなぐ。名前が違うものだけ聞き、結ぶだけでは値段を変えない
  const {d,$,T,nav,B,conf,vis,inp,key}=start(), L=()=>[...$("llist").children].map(r=>r.lastElementChild.textContent);
  conf("レジとのつながり");B("cpane","見本：初めてつなぐとき");nav("ホーム");has(T("todo"),/Squareにつなぐと、売上が自動で入ります/);$("todo").querySelector('[data-c="reg"]').click();eq(key().type,"password");B("cpane","確かめる");has(T("cpane"),/鍵を読み取れませんでした/);inp(key(),"見本の鍵");not(T("cpane"),/読み取れません/);B("cpane","確かめる");eq(d.activeElement.textContent,"この店につなぎますか");has(T("cpane"),/後から替えられません.*見本の手芸店.*本店/);inp(key(),"別の鍵");not(T("cpane"),/この店につなぎますか/);B("cpane","確かめる");B("cpane","この店につなぐ");
  eq(vis(),"link");assert.deepEqual(L(),["同じ商品ですか","同じ商品ですか","店にまだ","値段が違う"]);has(T("lwill"),/15商品は、名前とJANが同じなので結びました/);B("lpane","同じ商品");B("lpane","同じ商品");eq(L().filter(x=>x==="値段が違う").length,2);has(T("llist"),/丸ゴム 黒丸ゴム 黒120円110円値段が違う/);
  B("lpane","店の商品として登録");eq($("rname").value,"はさみ");eq($("rprice").value,"1250");$("rdept").value="手芸等材料";inp($("rcost"),700);$("rgo").click();[...$("trail").querySelectorAll("button")].at(-1).click();eq(vis(),"link");eq(L()[2],"登録した");
  nav("ホーム");has(T("todo"),/レジの商品2商品が、レジと違う/);$("todo").querySelector('[data-go="link"]').click();B("lpane","レジの120円にする");B("lpane","アプリの");has(T("lnow"),/全部合いました/);nav("ホーム");not(T("todo"),/レジと違う|つなぐと/);
  // 鍵が古い: ホームから直せ、同じ店かは聞かない。商品の対応は聞き直さない
  conf("レジとのつながり");B("cpane","見本：期限が切れたとき");nav("ホーム");has(T("hlink"),/つなぎ直してください.*つなぎ直す/);$("hlink").querySelector("button").click();has(T("cpane"),/つなぎ直しが必要です。.*本店/);inp(key(),"新しい鍵");B("cpane","つなぎ直す");eq(vis(),"config");has(T("cpane"),/^つながりました.*本店コピーした鍵が残っています。/);eq(key(),null);B("cpane","鍵を貼り直す");eq(key().value,"");not(T("cpane"),/つながって/);
}
{ // 値段の食い違いが多いとき: ホームは1行で、まとめて直して戻せる
  const {$,T,nav,B,conf,vis}=start();conf("見本の場面");B("cpane","レジと違う値段が多いとき");eq(vis(),"link");eq($("llist").children.length,6);nav("ホーム");eq($("todo").querySelectorAll('[data-go="link"]').length,1);not(T("todo"),/の売価レジと/);$("todo").querySelector('[data-go="link"]').click();$("lgo").click();yes($);has(T("lnow"),/全部合いました/);has(T("lpane"),/レジの6商品が変わりました/);B("lpane","取り消す");eq($("llist").children.length,6);
}
{ // 使い始めの日: どの画面も空で開け、することだけがホームに並び、済むと消える
  const {d,$,T,nav,B,vis,inp,errs}=start("empty");eq(vis(),"home");eq(T("htotal"),"0円");eq(T("hyest"),"");eq($("todo").children.length,3);has(T("todo"),/レジ.*商品.*取引先/);
  for(const n of [...d.querySelectorAll("nav button")].map(b=>b.textContent)){nav(n);eq(vis().split(",").length,1,n)}
  nav("商品");has(T("list"),/まだ商品がありません/);nav("売上");has(T("spane"),/会計はまだありません/);for(const b of ["smonth","smode","sgoods","sday"])$(b).click();nav("棚卸し");has(T("tnow"),/まだ商品がありません/);assert.ok($("tgo").hidden);nav("仕入れ");$("bnewbox").click();has(T("dlg"),/先に、仕入れ先を足します/);B("dlist","＋ 新しい問屋");eq(vis(),"vendor");inp($("vpane").querySelector("[data-vn]"),"さくら手芸");B("vpane","足す");nav("ホーム");eq($("todo").children.length,2);
  $("todo").querySelector('[data-go="bulk"]').click();const c=k=>$("klist").children[0].querySelector(`[data-c="${k}"]`);for(const [k,v] of [["name","はさみ"],["price",1250],["cost",700],["jan","2900000000202"]])inp(c(k),v);const s=c("dept");s.value="手芸等材料";s.dispatchEvent(new d.defaultView.Event("change",{bubbles:true}));$("kgo").click();yes($);nav("商品");eq($("list").children.length,1);$("list").querySelector("td").click();has(T("gpane"),/はさみ/);nav("棚卸し");has(T("tnow"),/あと1品/);nav("ホーム");eq($("todo").querySelectorAll('[data-go="config"]').length,1);assert.deepEqual(errs,[]);
}
{ // 開いている途中と、開けないとき
  const a=start("loading");eq(a.vis(),"boot");has(a.T("bootbox"),/開いています/);
  const {$,T,B,d}=start("broken");has(T("bootbox"),/データを開けません.*レジの会計は、このまま続けられます/);assert.ok(d.querySelector("nav").inert);B("bootbox","12月21日");has(T("bootbox"),/何が消えるかは数えられません.*売上は、レジから自動で受け取り直します/);B("bootbox","やめる");has(T("bootbox"),/もう一度開く/);
}
{ // 1日を通して見つけた穴: 品番で探せる、直接のメーカーが初めから入る、紙の前に最新の会計を受け取る
  const {d,$,T,nav,B,inp}=start(), key=(e,k)=>e.dispatchEvent(new d.defaultView.KeyboardEvent("keydown",{key:k,bubbles:true}));
  nav("商品");inp($("q"),"ct-04");eq($("list").children.length,1);has(T("gpane"),/コットン糸 黒.*CT-04/);
  nav("仕入れ");$("bnewbox").click();B("dlist","ひかり産業");inp($("bq"),"kh-08");key($("bq"),"Enter");has(T("rows"),/かぎ針/);inp($("bq"),"2900000000555");key($("bq"),"Enter");B("pane","＋ 新しい商品");eq($("kmaker").value,"ひかり産業");nav("仕入れ");$("bnewbox").click();B("dlist","さくら手芸");$("bnew").click();eq($("kmaker").value,"");
  nav("ホーム");const was=T("hlink");nav("売上");$("sgo").click();not(T("swill"),/14時05分まで/);nav("ホーム");assert.notEqual(T("hlink"),was);
}
{ // 少ない商品: 問屋ごとに分かれ、品番が出て、届いている商品は分かる。押せて、並びを変えられる
  const {d,$,T,nav,B,sel}=start();nav("ホーム");$("lowall").click();const L=()=>[...$("list").children],head=()=>L().filter(r=>r.className==="part").map(r=>r.textContent);
  assert.deepEqual(head(),["さくら手芸　2商品","みどり糸店　5商品"]);eq(L()[0].className,"part");has(L().find(r=>r.dataset.name==="コットン糸 赤").textContent,/CT-01[\s\S]*仕入れの途中/);const st=[];for(const r of L())r.dataset.name?st.at(-1).push(parseFloat(r.querySelector(".stock").textContent)):st.push([]);for(const v of st)assert.deepEqual(v,[...v].sort((a,b)=>a-b));
  L()[0].querySelector("td").click();L()[1].querySelector("td").click();has(T("gpane"),new RegExp(L()[1].dataset.name));has(T("nchips"),/並び：問屋ごと/);nav("取引先");[...$("vlist").children].find(r=>r.dataset.name==="はな服飾").querySelector("td").click();B("vpane","問屋なし");nav("ホーム");$("lowall").click();assert.deepEqual(head(),["みどり糸店　5商品","はな服飾（問屋なし）　2商品"]);nav("商品");eq($("gsort").value,"name");eq(head().length,0);
}
{ // 日報: 刷ったかどうかが、いつもホームに出る。会計がない日は出さない
  const {$,T,nav,B}=start();nav("ホーム");has(T("hpaper"),/^日報はまだです。売上へ$/);$("hpaper").querySelector("button").click();eq($("sales").hidden,false);$("sgo").click();$("sgo").click();$("sgo").click();has(T("hpaper"),/^✓ 日報は\d+時\d+分に刷りました。$/);
  nav("売上");$("slist").querySelector('[data-no="1044"] td').click();B("spane","在庫にない");nav("ホーム");has(T("hpaper"),/刷った後に、売上が変わりました/);eq(start("empty").T("hpaper"),"");
}
{ // 今回だけ安い原価: その数が売れたらホームに出て、金額を見て1回で戻せ、取り消せる
  const {d,$,T,nav,B,big,inp}=start(), row=()=>[...$("todo").children].find(l=>/の原価/.test(l.textContent));
  nav("ホーム");has(row().textContent,/綿テープ 2cm 生成りの原価安く仕入れた5本が売れました。今 130円、元は 150円150円に戻す/);row().querySelector("button").click();has(row().textContent,/元の150円に戻しました。取り消す/);big("綿テープ 2cm 生成り");has(T("gpane"),/原価（税抜）150円/);not(T("gpane"),/今回だけ/);nav("ホーム");eq(row(),undefined);
  const s=start();s.nav("ホーム");const r2=()=>[...s.$("todo").children].find(l=>/の原価/.test(l.textContent));r2().querySelector("button").click();r2().querySelector("button").click();has(r2().textContent,/150円に戻す/);s.big("綿テープ 2cm 生成り");has(s.T("gpane"),/原価（税抜）130円（今回だけ）元の原価150円.*原価を戻しますか/);s.B("gpane","130円のままにする");s.nav("ホーム");eq(r2(),undefined);
  // 仕入れで選ぶ: 安くなったときだけ出る。まだ売れていなければホームに出ない。選び直せる
  nav("仕入れ");$("blist").querySelector("[data-d] td").click();$("rows").children[3].querySelector("td").click();not(T("pane"),/今回だけ安い/);$("rows").children[2].querySelector("td").click();B("pane","原価が違う");inp($("pane").querySelector("[data-cost]"),250);B("pane","決める");has(T("pane"),/原価が60円下がった/);B("pane","今回だけ安い");has(T("pane"),/この分が売れたら、原価を310円に戻します/);$("go").click();yes($,1);big("コットン糸 白");has(T("gpane"),/原価（税抜）250円（今回だけ）元の原価310円/);not(T("gpane"),/原価を戻しますか/);nav("ホーム");eq(row(),undefined);
  nav("仕入れ");$("blist").querySelector("[data-d] td").click();$("rows").children[2].querySelector("td").click();B("pane","選び直す");B("pane","500円のまま売る");big("コットン糸 白");has(T("gpane"),/原価（税抜）250円/);not(T("gpane"),/今回だけ/);
}
console.log("OK");process.exit(0)

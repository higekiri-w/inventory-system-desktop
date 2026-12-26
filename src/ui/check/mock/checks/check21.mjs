// ばらして売る、紙、翌年に払う仕入れ、レジの値段、戻した後、保存の失敗（下絵 38、TD-1710）
import {createRequire} from "node:module"; import fs from "node:fs"; import assert from "node:assert"; import {yes} from "../../yes.mjs";
const {Window}=await import(createRequire(process.cwd()+"/package.json").resolve("happy-dom").replace(/\.cjs$/,".js"));
const html=fs.readFileSync(process.argv[2],"utf8"), m=html.match(/<script>([\s\S]*)<\/script>/);
const eq=assert.equal, has=assert.match, not=assert.doesNotMatch, BAG="Dカン 15mm 10個入り", ONE="Dカン 15mm";
function start(){
  const w=new Window(); w.document.write(html.replace(m[0],"")); let prints=0; w.print=()=>{prints++}; new Function("window","document",m[1])(w,w.document);
  const d=w.document,$=i=>d.getElementById(i),T=i=>$(i).textContent;
  const look=()=>{for(const x of d.querySelectorAll(".mk"))assert.ok(x.textContent.length<=10,x.textContent);for(const p of ["gpane","tpane","pane","upane","wpane","cpane","gwill","twill","uwill","will"])assert.ok((T(p).match(/。/g)||[]).length<=2,p+": "+T(p))};
  const nav=n=>{[...d.querySelectorAll("nav button")].find(b=>b.textContent===n).click();look()}, inp=(e,v)=>{e.value=String(v);e.dispatchEvent(new w.Event("input",{bubbles:true}))}, key=(e,k)=>e.dispatchEvent(new w.KeyboardEvent("keydown",{key:k,bubbles:true})), sel=(id,v)=>{$(id).value=v;$(id).dispatchEvent(new w.Event("change",{bubbles:true}))};
  const B=(id,t)=>{const b=[...$(id).querySelectorAll("button")].find(b=>b.textContent.startsWith(t));assert.ok(b,t+": "+T(id));b.click();look()};
  const open=n=>{nav("商品");[...$("list").children].find(r=>r.dataset.name===n).querySelector("td").click();look()}, big=n=>{open(n);return $("gpane").querySelector(".big").textContent};
  const count=()=>{nav("棚卸し");$("tall").click();for(const r of [...$("tlist").children]){const e=[...$("tlist").children].find(x=>x.dataset.name===r.dataset.name).querySelector("input"),n=r.dataset.name;e.focus();inp(e,big0(n));key(e,"Enter")}}, big0=n=>parseFloat([...$("tlist").children].find(x=>x.dataset.name===n).querySelectorAll(".ordered")[1].textContent);
  return {w,d,$,T,nav,inp,key,sel,B,open,big,look,count,prints:()=>prints};
}
{ // ばらす: 相手を登録した商品にだけ出る。1回で両方が動き、原価は変わらず、取り消すと両方戻る
  const {$,T,d,nav,inp,key,B,open,big}=start(), cut=k=>$("gpane").querySelector(`[data-cut="${k}"]`), got=p=>[...$(p).querySelectorAll(".got b")].map(x=>x.textContent).join();
  for(const n of ["かぎ針 3号",ONE,"コットン糸 白"]){open(n);not(T("gpane"),/ばらして/)}
  open(BAG);B("gpane","ばらしてDカン 15mmにする");eq(got("gpane"),ONE);assert.ok(d.activeElement===cut("n"));assert.ok($("ggo").hidden);assert.ok(!$("gpane").querySelector("[type=search],.text"));
  inp(cut("n"),9);has(T("gpane"),/在庫より多い/);inp(cut(0),10);assert.ok($("ggo").hidden);inp(cut("n"),1);has(T("gpane"),/袋をばらしてDカン 15mmを−＋個増やす/);inp(cut(0),"あ");has(T("gpane"),/数を打つ/);assert.ok($("ggo").hidden);inp(cut(0),10);
  eq($("gpane").querySelector(".big").textContent,"今の在庫3→ばらした後2袋");eq(T("gwill"),"−1袋Dカン 15mm ＋10個");$("ggo").click();eq(big(BAG),"2袋");eq(big(ONE),"12個");has(T("gpane"),/原価（税抜）55円/);
  // 前の数が先に入り、ばらす数につれて動く。自分で直した数は動かない
  open(BAG);B("gpane","ばらして");eq(cut("n").value,"1");eq(cut(0).value,"10");eq($("ggo").hidden,false);inp(cut("n"),2);eq(cut(0).value,"20");eq(T("gwill"),"−2袋Dカン 15mm ＋20個");inp(cut(0),18);inp(cut("n"),1);eq(cut(0).value,"18");B("gpane","やめる");
  nav("在庫の履歴");inp($("wq"),"Dカン");eq([...$("wlist").children].filter(r=>/ばらした/.test(r.textContent)).length,2);$("wlist").querySelector("td").click();B("wpane","この記録を取り消す");eq(big(BAG),"3袋");eq(big(ONE),"2個");open(BAG);B("gpane","ばらして");eq(cut(0).value,"");
  // 相手は登録で変える。何種類でも持て、増えた分だけ打てばよい
  B("gpane","増える商品を変える");eq(T("trail"),"商品登録の内容を直す");eq(got("rpane"),ONE);const pf=()=>$("rpane").querySelector("[data-pf]");assert.ok(d.activeElement===pf());inp(pf(),"10個入り");has(T("rphits"),/見つかりません/);inp(pf(),"2900000000013");key(pf(),"Enter");eq(got("rpane"),ONE+",丸ゴム 黒");B("rpane","決める");eq(T("rparts"),ONE+"、丸ゴム 黒");$("rgo").click();
  B("gpane","ばらして別の商品にする");inp(cut(1),4);eq(T("gwill"),"−1袋丸ゴム 黒 ＋4本");$("ggo").click();eq(big("丸ゴム 黒"),"16本");eq(big(ONE),"2個");
  open(BAG);B("gpane","登録の内容を直す");$("rparts").click();B("rpane","外す");B("rpane","外す");B("rpane","決める");eq(T("rparts"),"なし");$("rgo").click();not(T("gpane"),/ばらして/);
  // 新しい商品でも、登録のときに決められる。次の登録には残らない
  nav("商品を登録");B("gpane","1つずつ登録");for(const [i,v] of [["rjan","2900000000888"],["rname","とじ針 大袋"],["rcost",300],["rprice",600],["rqty",2]])inp($(i),v);$("rdept").value="手芸等材料";$("rparts").click();inp(pf(),"かぎ針 5");$("rphits").querySelector("button").click();$("rgo").click();has(T("rpane"),/登録しました/);B("rpane","別の商品を登録");eq(T("rparts"),"なし");open("とじ針 大袋");has(T("gpane"),/ばらしてかぎ針 5号にする/);
  // 最近の動き: 在庫の数のすぐ下に、新しい2件だけ。何度動かしても伸びず、続きは履歴で見る
  open("丸ゴム 黒");for(const v of [1,2,3]){B("gpane","廃棄・破損");inp($("gpane").querySelector("[data-job]"),v);$("ggo").click()}const rec=$("gpane").querySelector(".mv");eq(rec.previousElementSibling.className.trim(),"big");eq([...rec.nextElementSibling.children].map(x=>x.textContent).join(),"今日 廃棄・破損−3,今日 廃棄・破損−2");rec.querySelector("button").click();eq($("wq").value,"丸ゴム 黒");for(const n of ["とじ針 大袋",BAG,"コットン糸 白","綿テープ 2cm 生成り"]){open(n);const top=[...$("gpane").querySelectorAll(".mv + dl > div")].map(x=>x.textContent.replace("今日","12月22日"));$("gpane").querySelector(".mv button").click();let day="";const h=[...$("wlist").children].map(r=>{const c=[...r.children].map(x=>x.textContent);day=c[0]||day;return `${day} ${c[3]}${c[4]}`}).slice(0,2);eq(top.join(),h.join(),n)}
  // 状態は文字だけ。山吹の印は、決めることにだけ付く
  nav("商品");eq($("list").querySelectorAll(".tag").length,0);assert.ok([...$("list").querySelectorAll(".mk")].every(x=>/^(値札がまだ|レジと違う)$/.test(x.textContent)));has([...$("list").children].find(r=>r.dataset.name==="ファスナー 30cm 紺").textContent,/在庫なし$/);has([...$("list").children].find(r=>r.dataset.name==="コットン糸 青").textContent,/仕入れの途中$/);
}
{ // 棚卸し: 締め日の後に届いた分を引き、年内に入れ直せる。終えた後の紙は、後で在庫が動いても変わらない
  const {$,T,nav,B,open,inp,sel,count,prints}=start(), num=t=>+t.replace(/[^\d]/g,""), sum=()=>num($("tpane").querySelector(".big").textContent);
  nav("棚卸し");[...$("tlist").children].find(r=>r.dataset.name===BAG).querySelector("input").focus();has(T("tpane"),/翌年に払う分3袋箱のままの分も合わせた数を打ってください。/);
  count();$("tgo").click();const a=sum();has(T("tpane"),/数えた分[\d,]+円翌年に払う分−1,650円締め日の後に届いた仕入れDカン 15mm 10個入り3袋　みどり糸店 12月21日翌年年内/);eq((T("tpane").match(/12月/g)).length,1);
  B("tpane","年内");eq(sum(),a+1650);has(T("tpane"),/翌年に払う分0円/);B("tpane","翌年");eq(sum(),a);
  nav("取引先");$("vh").click();B("vpane","月末");nav("棚卸し");$("tgo").click();eq(sum(),a+1650);nav("取引先");$("vh").click();$("vlist").children[1].querySelector("td").click();B("vpane","12月分は翌年");nav("棚卸し");$("tgo").click();has(T("tpane"),/さくら手芸 12月19日/);nav("取引先");$("vh").click();B("vpane","20日");$("vlist").children[1].querySelector("td").click();B("vpane","月末");
  nav("棚卸し");$("tgo").click();eq(sum(),a);$("tgo").click();has(T("tpane"),/この額で終えました/);B("tpane","一覧の紙を見る");eq(T("trail").replace(/^.*棚卸し(?=棚)/,""),"棚卸しの一覧");
  const P=T("ppaper");has(P,/翌年に払うので、合計に入れていない仕入れ.*みどり糸店12月21日Dカン 15mm 10個入り3袋/);eq(num($("ppaper").querySelector(".sum").firstChild.textContent),a);not(P,/ファスナー 30cm 紺/);const rows=[...$("ppaper").querySelectorAll("tbody tr")].filter(r=>r.children.length===6);eq(Math.round(rows.reduce((n,r)=>n+parseFloat(r.lastChild.textContent.replace(/[,円]/g,"")),0)),a);
  nav("ホーム");has(T("todo"),/棚卸し一覧の紙を刷っていません/);open("はさみ"===""?"":"かぎ針 3号");B("gpane","廃棄・破損");inp($("gpane").querySelector("[data-job]"),1);$("ggo").click();nav("棚卸し");eq(sum(),a);B("tpane","一覧の紙を見る");$("pprint").click();eq(prints(),1);has(T("pwill"),/印刷へ送りました/);eq(T("pprint"),"もう一度刷る");nav("ホーム");not(T("todo"),/棚卸し/);
  // 月ごとの仕入れと廃棄
  nav("在庫の履歴");$("wpaper").click();has(T("ppaper"),/仕入れと廃棄　2026年12月/);has(T("ppaper"),/廃棄・破損.*12月22日かぎ針 3号1本400円400円合計400円/);not(T("ppaper"),/コットン糸 赤/);assert.ok($("pnext").disabled);$("pprev").click();has(T("ppaper"),/2026年11月.*11月28日さくら手芸.*この月はありません/);assert.ok($("pprev").disabled);$("pback").click();eq($("hist").hidden,false);
}
{ // レジの売価: 値札を替えるまで送らず、つながらない間は待ち、つながると届く
  const {$,T,nav,B,open,inp}=start(), price=(n,v)=>{open(n);B("gpane","売価を変える");inp($("gpane").querySelector("[data-job]"),v);$("ggo").click()}, link=()=>{nav("設定");B("clist","レジとのつながり")};
  price("かぎ針 3号",700);has(T("gpane"),/売価700円レジの売価650円のまま/);B("gpane","替えた");has(T("gpane"),/売価700円レジの売価700円/);has(T("gwill"),/レジも700円に変わりました/);
  link();B("cpane","見本：つながらない");price("かぎ針 3号",720);B("gpane","替えた");has(T("gpane"),/売価720円レジの売価700円のまま/);has([...$("list").children].find(r=>r.dataset.name==="かぎ針 3号").textContent,/レジにまだ/);nav("ホーム");has(T("hlink"),/1商品の新しい売価が、レジに届いていません/);link();has(T("cpane"),/届いていない売価1商品/);B("cpane","見本：つながった");open("かぎ針 3号");has(T("gpane"),/レジの売価720円/);
  // 在庫がなくて値札もない商品は、そのまま届く。仕入れの途中で替える値段は、値札を替えるまで届かない
  price("ファスナー 30cm 紺",200);B("gpane","替えた");nav("仕入れ");$("blist").querySelector("[data-d] td").click();$("rows").children[3].querySelector("td").click();B("pane","売価を変える");inp($("pane").querySelector("[data-price]"),160);open("ファスナー 20cm 紺");has(T("gpane"),/売価150円レジの売価150円/);nav("仕入れ");$("blist").querySelector("[data-d] td").click();$("rows").children[3].querySelector("td").click();B("pane","値札を替えた");has(T("pane"),/値札とレジを160円に替えました/);open("ファスナー 20cm 紺");has(T("gpane"),/レジの売価160円/);
  // 食い違い: どちらかを選ぶまで動かない
  nav("ホーム");has(T("todo"),/Dカン 15mmの売価レジと値段が違う/);open(ONE);B("gpane","レジの120円にする");has(T("gpane"),/売価120円.*値札を 120円に替える替えた/);nav("ホーム");not(T("todo"),/レジと値段が違う/);
  const s=start();s.open(ONE);s.B("gpane","アプリの100円にする");has(s.T("gpane"),/売価100円レジの売価100円/);not(s.T("gpane"),/値札を/);
}
{ // 戻した後: 数が戻り、入れ直すと決めた記録だけがもう一度入る
  const {$,T,nav,B,open,big,inp,count}=start(), pickB=k=>{nav("バックアップ");$("ulist").children[k].querySelector("td").click();B("upane","この時点に戻す")}, todo=()=>T("todo");
  open("かぎ針 3号");B("gpane","廃棄・破損");inp($("gpane").querySelector("[data-job]"),1);$("ggo").click();open(BAG);B("gpane","ばらして");inp($("gpane").querySelector('[data-cut="0"]'),10);$("ggo").click();
  nav("仕入れ");$("blist").querySelector("[data-d] td").click();$("go").click();yes($,1);eq(big("コットン糸 白"),"8玉");nav("棚卸し");$("tall").click();
  pickB(1);has(T("upane"),/売れた\d+件（自動で戻る）/);has(T("upane"),/仕入れ2件/);has(T("upane"),/ばらした1件/);B("upane","12月20日に戻す");has(T("uwill"),/売上は、レジから自動で受け取り直します/);
  eq(big("コットン糸 白"),"5玉");eq(big("かぎ針 3号"),"4本");eq(big(BAG),"0袋");eq(big(ONE),"2個");nav("仕入れ");not(T("blist"),/12月2[12]日/);
  nav("バックアップ");eq([...$("ulist").children].map(r=>r.children[0].textContent).join(),"12月22日,12月22日,12月22日,12月21日");nav("ホーム");has(todo(),/バックアップから戻した後入れ直すか決める記録が4件あります/);nav("バックアップ");const n=t=>[...$("ulist").children].find(r=>r.textContent.includes(t)).querySelector("td").click();
  n("みどり糸店");B("upane","入れ直す");n("廃棄");B("upane","入れない");n("ばらした");B("upane","入れ直す");nav("ホーム");has(todo(),/記録が1件あります/);nav("バックアップ");n("まだ");B("upane","入れ直す");has(T("unow"),/全部決めました/);
  n("廃棄");B("upane","選び直す");assert.ok($("ugo").hidden);B("upane","入れない");eq(big(BAG),"2袋");eq(big(ONE),"12個");eq(big("コットン糸 白"),"8玉");eq(big("かぎ針 3号"),"4本");nav("仕入れ");has(T("blist"),/12月22日[\s\S]*12月21日/);nav("バックアップ");has($("ulist").children[0].textContent,/戻す前の自動/);
}
{ // 保存の失敗: 打った内容が残り、もう一度保存でき、移る前に聞く
  const {$,T,d,nav,B,open,inp,key}=start(), arm=()=>{nav("バックアップ");B("upane","見本：次の保存に失敗する")}, job=()=>$("gpane").querySelector("[data-job]");
  assert.ok($("lost").hidden);arm();open("かぎ針 3号");B("gpane","在庫数を直す");inp(job(),9);$("ggo").click();eq($("lost").hidden,false);has(T("lost"),/^保存できませんでした。/);eq(job().value,"9");d.querySelector('nav [data-go="home"]').click();eq($("goods").hidden,false);eq($("lostgo").hidden,false);$("lostdo").click();assert.ok($("lost").hidden);eq($("gpane").querySelector(".big").textContent,"9本");
  arm();open("かぎ針 3号");B("gpane","在庫数を直す");inp(job(),5);$("ggo").click();d.querySelector('nav [data-go="home"]').click();$("lostgo").click();eq($("home").hidden,false);assert.ok($("lost").hidden);open("かぎ針 3号");eq($("gpane").querySelector(".big").textContent,"9本");
  arm();nav("棚卸し");const R=n=>[...$("tlist").children].find(r=>r.dataset.name===n),e=()=>R("コットン糸 黒").querySelector("input");e().focus();inp(e(),7);key(e(),"Enter");eq($("lost").hidden,false);assert.ok(d.activeElement===e());R("コットン糸 白").querySelector("input").focus();assert.ok(d.activeElement===e());eq(e().value,"7");$("lostdo").click();assert.ok($("lost").hidden);$("tall").click();eq(e().value,"7");
}
{ // マウスで押せる: .click() は pointer-events を通り抜けるので、どのボタンも none に当たらないことを見る
  const {d,$,nav,open}=start(), dead=[...html.match(/<style>([\s\S]*)<\/style>/)[1].matchAll(/([^{}]+)\{[^{}]*pointer-events: none/g)].map(x=>x[1].replace(/\/\*[\s\S]*?\*\//g,"").trim());assert.ok(dead.length>5);
  const press=()=>{for(const b of d.querySelectorAll("button,input,select"))for(const s of dead)assert.ok(!b.matches(s),`${b.textContent}: ${s}`)};
  for(const n of [...d.querySelectorAll("nav button")].map(b=>b.textContent)){nav(n);press()}open(BAG);press();$("gpane").querySelector("[data-act=cut]").click();press();
}
console.log("OK");process.exit(0)

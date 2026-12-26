// 外側の動き（下絵 46）: メニューの開け閉め、右の枠の幅（280〜480、一覧に 640、メニューを並べている間は 720）、売上の「今日」、幅が変わっても打った内容と focus が残ること
import {createRequire} from "node:module"; import fs from "node:fs"; import assert from "node:assert";
const {Window}=await import(createRequire(process.cwd()+"/package.json").resolve("happy-dom").replace(/\.cjs$/,".js"));
const html=fs.readFileSync(process.argv[2],"utf8"), m=html.match(/<script>([\s\S]*)<\/script>/), eq=assert.equal;
if(!html.includes('id: "grip"')){console.log("46 より前の下絵は見ない");process.exit(0)}
function start(W,scene=""){const w=new Window({width:W,height:700,url:"http://localhost/"+scene});w.document.write(html.replace(m[0],""));new Function("window","document",m[1])(w,w.document);const d=w.document,$=i=>d.getElementById(i);
  return {w,d,$,size:(W,H=700)=>{w.happyDOM.setViewport({width:W,height:H});w.dispatchEvent(new w.Event("resize"))},key:(k,t)=>(t??d.activeElement).dispatchEvent(new w.KeyboardEvent("keydown",{key:k,bubbles:true,cancelable:true})),nav:n=>[...d.querySelectorAll("nav button")].find(b=>b.textContent===n),cls:()=>["float","shut"].filter(c=>d.body.classList.contains(c)).join(),inp:(e,v)=>{e.value=v;e.dispatchEvent(new w.Event("input",{bubbles:true}))}}}
{ const {d,$,size,key,nav,cls}=start(1366); eq(cls(),"");
  $("menub").click();eq(cls(),"shut");size(1000);eq(cls(),"float,shut");size(1366);eq(cls(),"shut","手で畳んだ形が残る");$("menub").click();eq(cls(),"");size(1000);eq(cls(),"float,shut");size(1366);eq(cls(),"","自動で畳んだ分は、広げれば戻る");
  size(960);nav("商品").click();eq(d.activeElement,$("q"));$("menub").click();eq(cls(),"float");eq(d.activeElement,nav("商品"));key("Escape");eq(cls(),"float,shut");eq(d.activeElement,$("menub"));
  $("menub").click();nav("仕入れ").click();eq(cls(),"float,shut");eq($("boxes").hidden,false);$("menub").click();$("blist").querySelector("[data-d] td").click();eq(cls(),"float,shut");eq(d.activeElement,$("bq"));
  $("menub").click();size(1366);eq(cls(),"","重ねて開いたまま広げたら、並べて開く"); }
{ const {w,d,$,size,nav,key}=start(1920), now=()=>+$("grip").getAttribute("aria-valuenow"), ev=(t,x)=>$("grip").dispatchEvent(new w.MouseEvent(t,{clientX:x,button:0,bubbles:true})), drag=(a,b)=>{ev("pointerdown",a);ev("pointermove",b);ev("pointerup",b)};
  nav("商品").click();eq(now(),360);drag(1560,1530);eq(now(),390);drag(1530,100);eq(now(),480,"上限");drag(1440,1919);eq(now(),280,"下限");ev("pointermove",1000);eq(now(),280,"離した後は動かない");ev("dblclick",0);eq(now(),280,"2 度押しでは戻さない");
  $("grip").focus();for(let k=0;k<20;k++)key("ArrowLeft");eq(now(),480);key("ArrowRight");eq(now(),464);nav("売上").click();eq(now(),464,"全部の画面で同じ幅");eq($("grip").parentElement,$("sales"));
  size(1366);eq(now(),450,"メニューを並べている間は、一覧に 720 を残す");size(960);eq(now(),320,"一覧に 640 を残す");drag(640,100);eq(now(),320);size(1920);eq(now(),464,"広げたら、選んだ幅に戻る");size(960);drag(640,700);eq(now(),280);size(1920);eq(now(),280); }
{ const {d,$,size,nav,inp}=start(1366);
  nav("商品").click();$("list").querySelector("td").click();$("gpane").querySelector("[data-act=count]").click();const e=d.activeElement;assert.ok("job" in e.dataset);inp(e,"7");for(const W of [1280,1279,1100,960,1366]){size(W,600);eq(d.activeElement,e);eq(e.value,"7");eq($("ggo").hidden,false)}
  nav("仕入れ").click();$("blist").querySelector("[data-d] td").click();const q=$("rows").querySelectorAll("input")[2];q.focus();inp(q,"9");for(const W of [1100,960,1366]){size(W,600);eq(d.activeElement,q);eq(q.value,"9")}
  nav("商品").focus();size(1000);eq(d.activeElement,$("menub"),"畳まれるメニューに居たら、ボタンへ移す"); }
{ const {d,$,nav,inp}=start(1366), T=()=>$("stoday"), first=()=>$("stitle").textContent;nav("売上").click();const t=first();eq(T().textContent,"今日");eq(T().disabled,true);
  for(let k=0;k<5;k++)$("sprev").click();assert.notEqual(first(),t);eq(T().disabled,false);T().click();eq(first(),t);eq(T().disabled,true);eq(d.activeElement,$("sprev"));
  $("sgoods").click();$("sprev").click();inp($("sq"),"糸");T().click();eq($("sgoods").getAttribute("aria-pressed"),"true","見方はそのまま");eq($("sq").value,"糸");eq(first(),t);
  nav("売上").click();$("smonth").click();eq(T().textContent,"今月");eq(T().disabled,true);$("sprev").click();$("sprev").click();T().click();eq($("cmonth").value,"12");eq(T().disabled,true);$("smode").click();eq(T().textContent,"今年");$("sprev").click();eq(T().disabled,false);T().click();eq($("cyear").value,"2026"); }
eq(start(1366,"#broken").$("menub").hidden,true);
console.log("OK");process.exit(0)

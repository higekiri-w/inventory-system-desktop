// 言葉の量: 目印は10文字まで、右の欄と下の帯はそれぞれ2文まで
import {createRequire} from "node:module"; import fs from "node:fs"; import assert from "node:assert"; import {yes} from "../../yes.mjs";
const {Window}=await import(createRequire(process.cwd()+"/package.json").resolve("happy-dom").replace(/\.cjs$/,".js"));
const html=fs.readFileSync(process.argv[2],"utf8"); const m=html.match(/<script>([\s\S]*)<\/script>/);
const w=new Window(); w.document.write(html.replace(m[0],"")); new Function("window","document",m[1])(w,w.document);
const d=w.document,$=i=>d.getElementById(i); const inp=(e,v)=>{e.value=String(v);e.dispatchEvent(new w.Event("input",{bubbles:true}))};
const nav=n=>[...d.querySelectorAll("nav button")].find(b=>b.textContent===n).click(); let long="",most=0,seen=0;
const look=()=>{seen++;for(const x of d.querySelectorAll(".mk")){assert.ok(x.textContent.length<=10,x.textContent);if(x.textContent.length>long.length)long=x.textContent}
 for(const p of ["pane","gpane","tpane","will","bwill","gwill","twill"]){const t=$(p).textContent,n=(t.match(/。/g)||[]).length;assert.ok(n<=2,p+": "+t);most=Math.max(most,n)}};
const acts=(row,pane)=>{const n=()=>[...$(pane).querySelectorAll("[data-act]")].map(b=>b.dataset.act).filter(a=>!["undo","reprice","back","stop","stay","zero","drop","noedit","gone","noteno"].includes(a));
 row();look();for(const a of n()){row();$(pane).querySelector(`[data-act=${a}]`)?.click();look();$(pane).querySelector("[data-act=undo],[data-act=reprice],[data-act=stop],[data-act=noedit]")?.click();look()}};
nav("仕入れ");look();$("blist").querySelector("[data-d] td").click();look();
for(let k=0;k<4;k++)acts(()=>$("rows").children[k].querySelector("td").click(),"pane");
$("go").click();yes($,1);look();nav("ホーム");look();nav("商品");look();for(const n of [...$("list").children].map(r=>r.dataset.name))acts(()=>[...$("list").children].find(r=>r.dataset.name===n).querySelector("td").click(),"gpane");
nav("棚卸し");$("tall").click();for(const n of [...$("tlist").children].map(r=>r.dataset.name)){const e=[...$("tlist").children].find(r=>r.dataset.name===n).querySelector("input");e.focus();look();inp(e,99999);look();inp(e,2);look()}
$("tq").focus();$("tgo").click();look();$("tgo").click();look();
console.log(`場面 ${seen}、いちばん長い目印「${long}」、文は多くて${most}`);console.log("OK");process.exit(0)

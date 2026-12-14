// Seerfar 关键词前 100 商品分析（在浏览器里 Seerfar 页面上执行，只读取页面已显示的表格）
// 用法：打开 https://www.seerfar.cn/admin/product-search?keyword=<URL 编码的俄语关键词>
//       等表格加载完（每页 100 行），把本文件内容粘贴到页面里执行，再调用：
//       JSON.stringify(window.__deep(inc, exc))
//   inc：标题必须匹配的正则（字符串，不区分大小写），null 表示不过滤；用于圈定真正的细分，如 'электр'
//   exc：标题需要排除的正则，如 'ручн|механич'（排除手动款）
// 输出：seg=[inc,exc,细分链接数,细分占前100销量%]；priceQ=P10/P25/P50/P75/P90；bandTop=[价格带起点, 销量占比%]；
//       top=按月销前 10（小细分取前 1/4）的标杆画像；ord=排名后 60% 的普通款画像；cbProf=跨境卖家画像；
//       lift=[标题词, 标杆前列出现率%, 其余出现率%]（标杆共性）；topRows / cbTop=代表性 SKU；
//       newLinks=[上架 ≤180 天的链接数, 占链接数%, 占销量%]（判断生命周期用）。
window.__deep=(inc,exc)=>{
const hs=Array.from(document.querySelectorAll('thead th')).map(t=>t.innerText.trim());
const ix=n=>hs.indexOf(n);
const num=s=>{if(!s)return null;const m=s.replace(/\s/g,'').replace(/,/g,'').match(/-?[\d.]+/);return m?+m[0]:null};
const all=Array.from(document.querySelectorAll('tbody tr')).map(tr=>{const c=Array.from(tr.querySelectorAll('td')).map(td=>td.innerText.replace(/\s+/g,' ').trim());
 const t=c[ix('Product / SKU')]||'';const sku=(t.match(/\d{9,11}/)||[''])[0];const title=t.replace(/\d{9,11}.*$/,'').trim();
 const sv=(c[ix('Sales Volume')]||'');const la=c[ix('Launch Age')]||'';
 return {sku,title,price:num(c[ix('Price')]),sales:num(sv.split(' ')[0]),sg:num((sv.match(/[+-][\d,.]+%/)||[''])[0]),gm:num(c[ix('Gross Margin')]),vtc:num(c[ix('View-to-cart rate')]),disc:num(c[ix('Average discount')]),promo:num(c[ix('Share of promotion expenses')]),ret:num(c[ix('Return/cancellation rate')]),var:num(c[ix('Variations')]),nr:num(c[ix('NO. Ratings')]),rt:num(c[ix('Ratings')]),launch:(la.match(/\d{4}-\d\d-\d\d/)||[''])[0],w:num(c[ix('Weight')]),st:(c[ix('Seller type')]||'').startsWith('Cross')?'C':'D',ff:c[ix('Fulfillment')]||''}});
const allTot=all.reduce((a,r)=>a+(r.sales||0),0);const rows=all.filter(r=>(!inc||new RegExp(inc,'i').test(r.title))&&(!exc||!new RegExp(exc,'i').test(r.title)));
const med=a=>{a=a.filter(x=>x!=null&&!isNaN(x)).sort((x,y)=>x-y);if(!a.length)return null;const n=a.length;return n%2?a[(n-1)/2]:(a[n/2-1]+a[n/2])/2};
const q=(a,p)=>{a=a.filter(x=>x!=null).sort((x,y)=>x-y);return a[Math.min(a.length-1,Math.floor(p*(a.length-1)))]};
const age=d=>d?Math.round((Date.now()-Date.parse(d))/864e5):null;
const bySales=[...rows].sort((a,b)=>(b.sales||0)-(a.sales||0));
const top=bySales.slice(0,Math.min(10,Math.ceil(rows.length/4))),ord=bySales.slice(Math.max(top.length,Math.floor(rows.length*0.4)));
const prof=g=>({price:med(g.map(r=>r.price)),sales:med(g.map(r=>r.sales)),rt:med(g.map(r=>r.rt)),nr:med(g.map(r=>r.nr)),w:med(g.map(r=>r.w)),var:med(g.map(r=>r.var)),vtc:med(g.map(r=>r.vtc)),ret:med(g.map(r=>r.ret)),disc:med(g.map(r=>r.disc)),promo:med(g.map(r=>r.promo)),gm:med(g.map(r=>r.gm)),age:med(g.map(r=>age(r.launch))),cb:Math.round(100*g.filter(r=>r.st==='C').length/g.length),ff:Object.entries(g.reduce((o,r)=>(o[r.ff]=(o[r.ff]||0)+1,o),{})).map(e=>e.join(':')).join(',')});
const tot=rows.reduce((a,r)=>a+(r.sales||0),0);
const p50=med(rows.map(r=>r.price));const bw=p50<1500?250:p50<4000?500:1000;const bands={};
rows.forEach(r=>{if(r.price==null)return;const b=Math.floor(r.price/bw)*bw;bands[b]=(bands[b]||0)+(r.sales||0)});
const bandTop=Object.entries(bands).map(([b,s])=>[+b,Math.round(100*s/tot)]).sort((a,b)=>b[1]-a[1]).slice(0,5);
const tok=s=>Array.from(new Set(s.toLowerCase().replace(/[^a-zа-яё0-9 ]/g,' ').split(/\s+/).filter(w=>w.length>=3||/\d/.test(w))));
const k=Math.max(5,Math.min(20,Math.ceil(rows.length/3)));const t20=bySales.slice(0,k),rest=bySales.slice(k);const cnt=g=>{const o={};g.forEach(r=>tok(r.title).forEach(w=>o[w]=(o[w]||0)+1));return o};
const ct=cnt(t20),cr=cnt(rest);
const lift=Object.keys(ct).map(w=>[w,Math.round(100*ct[w]/t20.length),Math.round(100*(cr[w]||0)/Math.max(1,rest.length))]).filter(x=>x[1]>=20).sort((a,b)=>(b[1]-b[2])-(a[1]-a[2])).slice(0,14);
const cb=bySales.filter(r=>r.st==='C');
const cbTop=cb.slice(0,6).map(r=>[r.sku,r.title.slice(0,60),r.price,r.sales,r.sg,r.nr,r.rt,r.ret,r.gm,r.w,r.ff,r.launch]);
const topRows=top.map(r=>[r.sku,r.title.slice(0,55),r.price,r.sales,r.nr,r.rt,r.st,r.ff,r.var]);
const young=rows.filter(r=>{const a=age(r.launch);return a!=null&&a<=180});
return {newLinks:[young.length,Math.round(100*young.length/Math.max(1,rows.length)),Math.round(100*young.reduce((x,r)=>x+(r.sales||0),0)/Math.max(1,tot))],seg:[inc,exc,rows.length,Math.round(100*tot/allTot)],kw:(document.querySelector('input[placeholder=Keyword]')||{}).value,n:rows.length,totSales:tot,top10share:Math.round(100*top.reduce((a,r)=>a+(r.sales||0),0)/tot),priceQ:[q(rows.map(r=>r.price),.1),q(rows.map(r=>r.price),.25),p50,q(rows.map(r=>r.price),.75),q(rows.map(r=>r.price),.9)],bw,bandTop,top:prof(top),ord:prof(ord),cbProf:prof(cb),cbN:cb.length,cbSalesShare:Math.round(100*cb.reduce((a,r)=>a+(r.sales||0),0)/tot),lift,topRows,cbTop}};

use crate::error::CoreResult;
use crate::models::{
    EconomicsConfig, HtmlExportResult, RecRunDetailResponse, ResearchReportView,
};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

/// Generates a standalone, zero-external-dependency UTF-8 HTML report combining:
/// 1) Market Insight (9 sections)
/// 2) Full Discovery Queue (all products, local filter/decisions, funnel & rejected hot)
/// 3) Associated Deep Research Reports (multi-product comparison + live 4-tier cost calculator)
pub fn render_run_html_report(
    detail: &RecRunDetailResponse,
    insight: Option<&Value>,
    reports: &[ResearchReportView],
    economics: &EconomicsConfig,
) -> CoreResult<String> {
    let payload = json!({
        "run_date": detail.run_date,
        "requested": detail.requested,
        "actual_count": detail.actual_count,
        "outcome_label": detail.outcome.as_ref().map(|o| o.summary(detail.actual_count, detail.requested)),
        "outcome_message": detail.outcome.as_ref().and_then(|o| o.message.as_deref()),
        "status": detail.status,
        "items": detail.items,
        "funnel": detail.funnel,
        "rejected_hot": detail.rejected_hot,
        "notes": detail.notes,
        "insight": insight,
        "reports": reports,
        "economics": economics,
    });

    // Escape `</` so embedded JSON can never close the <script> tag prematurely.
    let safe_json = serde_json::to_string(&payload)?.replace("</", "<\\/");
    let title = format!(
        "Ozon 选品报告 · {}（{} 个推荐，{} 份深度调研）",
        detail.run_date,
        detail.items.len(),
        reports.len()
    );

    let html = HTML_TEMPLATE
        .replace("__TITLE__", &escape_html(&title))
        .replace("__RUN_DATE__", &escape_html(&detail.run_date))
        .replace("__DATA_JSON__", &safe_json);

    Ok(html)
}

pub fn write_run_html_report(
    detail: &RecRunDetailResponse,
    insight: Option<&Value>,
    reports: &[ResearchReportView],
    economics: &EconomicsConfig,
    output_dir: &Path,
) -> CoreResult<HtmlExportResult> {
    use std::io::Write;
    crate::workspace::private_dir(output_dir)?;
    let date = chrono::NaiveDate::parse_from_str(&detail.run_date, "%Y-%m-%d")
        .map_err(|_| crate::error::CoreError::Validation("报告日期无效".into()))?;
    let mut file_name = format!("Ozon选品报告_{date}.html");
    let mut file_path = output_dir.join(&file_name);
    if file_path.try_exists()? {
        file_name = format!("Ozon选品报告_{date}_{}.html", uuid::Uuid::new_v4().simple());
        file_path = output_dir.join(&file_name);
    }
    let html = render_run_html_report(detail, insight, reports, economics)?;
    let mut tmp = tempfile::NamedTempFile::new_in(output_dir)?;
    tmp.write_all(html.as_bytes())?;
    tmp.persist_noclobber(&file_path).map_err(|e| e.error)?;
    let size_bytes = fs::metadata(&file_path)?.len();

    Ok(HtmlExportResult {
        file_path: file_path.to_string_lossy().to_string(),
        file_name,
        dir_path: output_dir.to_string_lossy().to_string(),
        size_bytes,
        item_count: detail.items.len(),
        report_count: reports.len(),
    })
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

const HTML_TEMPLATE: &str = r##"<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>__TITLE__</title>
<style>
:root{color-scheme:dark;--bg:#1b2838;--deep:#171a21;--panel:#16202d;--panel2:#213245;--ink:#c7d5e0;--hi:#ffffff;--dim:#8f98a0;--sky:#66c0f4;--green:#a4d007;--amber:#e5a33a;--red:#ef5350;--line:rgba(102,192,244,.18)}
*{box-sizing:border-box;min-width:0}
html,body{margin:0;background:var(--bg);color:var(--ink);font:15px/1.55 "PingFang SC","Microsoft YaHei","Noto Sans SC",system-ui,sans-serif;overflow-x:clip}
a{color:var(--sky);text-decoration:none}a:hover{text-decoration:underline}
button{font:inherit;cursor:pointer}
.wrap{max-width:1240px;margin:0 auto;padding-inline:max(3vw,16px)}
.top{background:var(--deep);border-bottom:1px solid #000}
.top .wrap{display:flex;flex-wrap:wrap;align-items:center;justify-content:space-between;gap:8px 20px;padding-block:14px}
.top h1{margin:0;font-size:clamp(20px,2.8vw,28px);font-weight:900;color:var(--hi)}
.top p{margin:3px 0 0;color:var(--dim);font-size:13px}
.tabs{display:flex;gap:6px;flex-wrap:wrap}
.tab{min-height:38px;padding:0 16px;border:0;border-radius:4px 4px 0 0;background:#2a3f5a;color:var(--ink);font-size:14px;font-weight:600}
.tab.on{background:var(--sky);color:#0b1b2b}
.pips{display:flex;gap:5px;flex-wrap:wrap;max-width:520px}
.pip{width:20px;height:7px;border-radius:2px;background:#2a3f5a;border:0;padding:0}
.pip.on{background:var(--sky)}.pip.want{background:var(--green)}.pip.watch{background:var(--amber)}.pip.skip{background:#4b5563}
.sec{margin-top:28px}.sec h3{margin:0 0 6px;font-size:20px;font-weight:800;color:var(--hi)}
.lead{margin:0 0 12px;color:var(--dim);font-size:13.5px}
.kpis{display:grid;grid-template-columns:repeat(4,minmax(0,1fr));gap:10px}
@media(max-width:860px){.kpis{grid-template-columns:repeat(2,minmax(0,1fr))}}
.kpi{background:var(--panel);border-radius:4px;padding:14px 16px;border-top:3px solid var(--sky)}
.kpi b{display:block;font-size:clamp(22px,2.6vw,30px);font-weight:900;color:var(--hi);line-height:1.15}
.kpi span{display:block;font-size:13.5px;margin-top:4px}.kpi a{font-size:12px;color:var(--dim)}
.two{display:grid;grid-template-columns:minmax(0,1.15fr) minmax(0,.85fr);gap:16px}
@media(max-width:860px){.two{grid-template-columns:minmax(0,1fr)}}
.g2{display:grid;grid-template-columns:minmax(0,1fr) minmax(0,1fr);gap:14px}
@media(max-width:860px){.g2{grid-template-columns:minmax(0,1fr)}}
.gr{display:grid;grid-template-columns:minmax(0,10em) minmax(0,1fr) 4.2em 4.5em;gap:7px 10px;align-items:center;font-size:13.5px}
.gr .h{color:var(--dim);font-size:12.5px}.gr .t{height:12px;background:#0e141b;border-radius:2px;overflow:hidden}.gr .t i{display:block;height:100%;background:var(--green)}
.gr .n,.gr .x{text-align:right;font-variant-numeric:tabular-nums;white-space:nowrap}
.cal{display:grid;gap:6px}.cal div{display:grid;grid-template-columns:6.8em minmax(0,1fr);gap:10px;background:var(--panel);padding:9px 12px;border-radius:3px;font-size:13.5px}.cal b{color:var(--hi)}
.env{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:10px}
@media(max-width:760px){.env{grid-template-columns:minmax(0,1fr)}}
.ev{background:var(--panel);border-radius:4px;padding:14px 16px;border-left:3px solid var(--amber)}.ev.good{border-left-color:var(--green)}
.ev h4{margin:0 0 6px;color:var(--hi);font-size:15px}.ev p{margin:0 0 6px;font-size:13.5px}.ev .so{font-size:12px;color:var(--dim)}
.dirs{display:grid;grid-template-columns:repeat(auto-fit,minmax(220px,1fr));gap:10px}
.dir{background:var(--panel2);border-radius:4px;padding:14px 16px;display:flex;flex-direction:column;gap:8px}
.dir h4{margin:0;color:var(--hi);font-size:15px}.dir .go{align-self:flex-start;padding:5px 10px;border:0;border-radius:3px;background:rgba(102,192,244,.2);color:var(--sky);font-size:13px}
.tbl{width:100%;border-collapse:collapse;font-size:13.5px}
.tbl th{text-align:left;font-weight:600;color:var(--dim);padding:6px 8px 6px 0;border-bottom:1px solid var(--line)}
.tbl td{padding:7px 8px 7px 0;border-bottom:1px solid rgba(255,255,255,.05);vertical-align:top}
.tbl td.n,.tbl th.n{text-align:right;white-space:nowrap;font-variant-numeric:tabular-nums}
.scroll{overflow-x:auto}
.stage{padding-block:22px 16px}
.grid{display:grid;grid-template-columns:minmax(0,44fr) minmax(0,56fr);gap:18px}
@media(max-width:860px){.grid{grid-template-columns:minmax(0,1fr)}}
.cap{position:relative;border-radius:6px;overflow:hidden;min-height:340px;background:#0e141b;border:1px solid rgba(255,255,255,.08);display:flex;flex-direction:column;justify-content:space-between}
.cap img{position:absolute;inset:0;width:100%;height:100%;object-fit:contain;background:#0e141b}
.cap .tier{position:relative;z-index:2;align-self:flex-start;margin:12px;padding:4px 10px;border-radius:4px;font-weight:700;font-size:13px;background:rgba(0,0,0,.72);color:var(--hi)}
.cap .foot{position:relative;z-index:2;display:flex;justify-content:space-between;align-items:flex-end;gap:12px;padding:14px;background:linear-gradient(transparent,rgba(0,0,0,.85))}
.cap .price{font-size:26px;font-weight:900;color:var(--hi)}.cap .price small{display:block;font-size:12px;font-weight:400;color:#d5dde5}
.tags{display:flex;flex-wrap:wrap;gap:6px;margin-top:10px}
.tag{font-size:12.5px;padding:3px 9px;border-radius:3px;background:rgba(102,192,244,.14);color:var(--sky)}.tag.warn{background:rgba(229,163,58,.16);color:var(--amber)}
.box{background:var(--panel);border:1px solid rgba(255,255,255,.06);border-radius:5px;padding:14px 16px;margin-bottom:12px}
.box h3,.bx h4{margin:0 0 8px;font-size:14.5px;font-weight:700;color:var(--hi)}
.bx{background:var(--panel2);border-radius:5px;padding:14px 16px}
.why{margin:0;padding:0;list-style:none}.why li{position:relative;padding-left:18px;margin:5px 0;font-size:14px}
.why li::before{content:"";position:absolute;left:3px;top:.58em;width:7px;height:7px;border-radius:50%;background:var(--green)}.why.risk li::before{background:var(--amber)}
.stats{display:grid;grid-template-columns:repeat(auto-fit,minmax(115px,1fr));gap:8px}
.stat{background:var(--panel2);border-radius:4px;padding:9px 11px}.stat b{display:block;font-size:19px;font-weight:800;color:var(--hi)}.stat span{font-size:12px;color:var(--dim)}
.up{color:var(--green)!important}.down{color:var(--red)!important}.mid{color:var(--amber)!important}
.dims{display:grid;gap:6px}.dim{display:grid;grid-template-columns:5.2em minmax(0,1fr) 2.2em;align-items:center;gap:8px;font-size:13.5px}
.bar{height:9px;background:#0e141b;border-radius:3px;overflow:hidden}.bar i{display:block;height:100%;background:var(--sky)}.bar i.lo{background:var(--amber)}
.actions{display:flex;flex-wrap:wrap;gap:8px;margin-bottom:12px}
.btn{min-height:38px;padding:0 14px;border:0;border-radius:4px;color:var(--hi);background:rgba(102,192,244,.2);font-size:13.5px;font-weight:600}
.btn:hover{background:rgba(102,192,244,.34)}.btn.add{background:#5c7e10}.btn.add.on{background:#75b022}.btn.watch.on{background:#9a6b16}.btn.skip{background:#8b312d}.btn.next{margin-left:auto;background:#1a7fe0}
.thumbs{display:flex;gap:8px;overflow-x:auto;padding:6px 0 12px}
.th{flex:0 0 138px;height:84px;border:0;padding:0;border-radius:4px;overflow:hidden;background:#0e141b;color:var(--hi);text-align:left;position:relative;opacity:.75;border:1px solid rgba(255,255,255,.08)}
.th img{position:absolute;inset:0;width:100%;height:100%;object-fit:cover;opacity:.55}.th.cur{opacity:1;border:2px solid var(--sky)}
.th span{position:absolute;left:0;right:0;bottom:0;padding:5px 7px;font-size:12px;font-weight:700;background:linear-gradient(transparent,rgba(0,0,0,.85));white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.th small{position:absolute;top:5px;right:5px;font-size:11px;padding:1px 5px;border-radius:3px;background:rgba(0,0,0,.7)}
.asm{display:grid;grid-template-columns:repeat(auto-fit,minmax(145px,1fr));gap:10px;background:var(--panel);padding:14px 16px;border-radius:5px;margin-top:12px}
.asm label,.pin label{display:flex;flex-direction:column;gap:4px;font-size:12.5px;color:var(--dim)}
.asm input,.asm select,.pin input{min-height:36px;font:inherit;font-size:14.5px;background:#0e141b;color:var(--hi);border:1px solid #2a3f5a;border-radius:4px;padding:0 10px;width:100%}
.pc{margin-top:22px;background:var(--panel);border-radius:6px;padding:18px;border-top:3px solid var(--sky)}
.pc.go{border-top-color:var(--green)}.pc.watch{border-top-color:var(--amber)}.pc.no{border-top-color:var(--red)}
.v-go{color:var(--green)}.v-try{color:var(--sky)}.v-watch{color:var(--amber)}.v-no{color:var(--red)}
.pin{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:8px;margin-bottom:10px}
.cost div{display:grid;grid-template-columns:minmax(0,1fr) 7em;gap:8px;padding:4px 0;border-bottom:1px solid rgba(255,255,255,.05);font-size:13.5px}
.cost div span:last-child{text-align:right;font-variant-numeric:tabular-nums}
.cost .tot{border-top:1px solid var(--line);border-bottom:0;padding-top:8px;font-weight:800;color:var(--hi);font-size:15px}
.cost .tot span:last-child{color:var(--green)}.cost .tot.neg span:last-child{color:var(--red)}
.warn-box{margin:8px 0;padding:8px 10px;border-radius:4px;background:rgba(229,163,58,.14);border:1px solid rgba(229,163,58,.4);color:var(--amber);font-size:12.5px}
.bands{display:grid;gap:6px;font-size:13.5px}.bands div{display:grid;grid-template-columns:8.5em minmax(0,1fr) 3.2em;gap:8px;align-items:center}.bands i{display:block;height:11px;background:var(--sky);border-radius:2px}
.ru{font-size:14px;color:var(--hi);background:#0e141b;padding:10px 12px;border-radius:4px;overflow-wrap:anywhere}
.funnel{display:grid;grid-template-columns:repeat(auto-fit,minmax(145px,1fr));gap:8px;margin-top:10px}
.fs{background:var(--panel);border-radius:4px;padding:12px 14px}.fs b{display:block;font-size:24px;color:var(--hi)}.fs span{font-size:12.5px;color:var(--dim)}
.rej{display:grid;grid-template-columns:repeat(auto-fit,minmax(250px,1fr));gap:10px;margin-top:10px}
.rj{background:var(--panel);border-left:3px solid var(--red);padding:12px 14px;border-radius:3px}.rj h4{margin:0 0 4px;color:var(--hi);font-size:14.5px}.rj p{margin:3px 0;font-size:13px}
.note{font-size:12.5px;color:var(--dim);margin:8px 0 0}
.hide{display:none!important}
</style>
</head>
<body>
<header class="top">
  <div class="wrap">
    <div>
      <h1>Ozon 智能选品离线报告 · __RUN_DATE__</h1>
      <p id="subhead">离线单文件版 · 支持微信/飞书转发，双击即看</p>
    </div>
    <div class="pips" id="pips"></div>
  </div>
  <div class="wrap" style="padding-top:0">
    <nav class="tabs">
      <button class="tab" id="t-insight" data-tab="insight">市场大盘</button>
      <button class="tab" id="t-queue" data-tab="queue">选品候选池</button>
      <button class="tab" id="t-table" data-tab="table">全览清单</button>
      <button class="tab" id="t-deep" data-tab="deep">深度调研</button>
    </nav>
  </div>
</header>

<section id="v-insight" class="wrap" style="padding-block:24px 42px"></section>
<section id="v-queue" class="wrap stage"></section>
<section id="v-table" class="wrap" style="padding-block:22px 42px"></section>
<section id="v-deep" class="wrap" style="padding-block:22px 48px"></section>

<script id="report-data" type="application/json">__DATA_JSON__</script>
<script>
(function(){
const D = JSON.parse(document.getElementById('report-data').textContent);
const ITEMS = D.items || [];
const REPORTS = D.reports || [];
const INSIGHT = D.insight || null;
const ECON = D.economics || {};
const TIER_MAP = {main:['主推','#a4d007'],early:['提前布局','#66c0f4'],secondary:['次推','#e5a33a'],watch:['观察','#9ca3af']};
const DEC_MAP = {candidate:'候选池',watch:'观察池',research:'已深度调研',pass:'已淘汰'};
const DN = {demand:'需求规模',trend:'增长趋势',comp:'竞争空间',proof:'先例验证',after:'售后风险',window:'时间窗口',ship:'物流合规'};
const LV = {
  eco: {xs:[3.37,0.0281],bu:[25.83,0.0191],sm:[17.97,0.0281],bg:[40.44,0.0191]},
  std: {xs:[3.37,0.0393],bu:[25.83,0.0281],sm:[17.97,0.0393],bg:[40.44,0.0281]}
};
const esc = s => String(s==null?'':s).replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const fmt = n => n==null||isNaN(n)?'—':Number(n).toLocaleString('en-US');
const $ = id => document.getElementById(id);

const outcome = D.status === 'partial' ? '部分完成 · ' : D.status === 'failed' ? '选品失败 · ' : '';
const summary = D.outcome_label || `推荐 ${D.actual_count} 款 · 目标 ${D.requested} 款`;
$('subhead').textContent = `选品日期 ${D.run_date} · ${outcome}${summary}${outcome && D.outcome_message ? ' · '+D.outcome_message : ''} · ${REPORTS.length} 份深度调研报告`;
const reentry = p => p.resurfaced_reason ? `<div class="note" style="color:var(--hi)">${esc(p.resurfaced_reason)}</div>` : '';
$('t-queue').textContent = `选品候选池（${ITEMS.length}）`;
$('t-table').textContent = `全览清单（${ITEMS.length}）`;
$('t-deep').textContent = `深度调研（${REPORTS.length}）`;
if(!INSIGHT) $('t-insight').classList.add('hide');

const lsKey = 'ozon_offline_dec_' + D.run_date;
let localDec = {};
try { localDec = JSON.parse(localStorage.getItem(lsKey) || '{}'); } catch(e) {}
ITEMS.forEach(it => { if(!localDec[it.product_key] && it.current_decision) localDec[it.product_key] = it.current_decision==='candidate'?'want':it.current_decision==='pass'?'skip':it.current_decision; });
const saveDec = () => { try { localStorage.setItem(lsKey, JSON.stringify(localDec)); } catch(e){} };

let curIdx = 0;
let activeTab = INSIGHT ? 'insight' : 'queue';

function switchTab(t){
  activeTab = t;
  ['insight','queue','table','deep'].forEach(k=>{
    $('v-'+k).classList.toggle('hide', k!==t);
    $('t-'+k).classList.toggle('on', k===t);
  });
  $('pips').style.visibility = t==='queue' ? 'visible' : 'hidden';
  if(t==='queue') renderQueue();
  if(t==='table') renderTable();
}

function renderInsight(){
  const el = $('v-insight');
  if(!INSIGHT){ el.innerHTML = '<p class="note">本批次未附带市场大盘洞察。</p>'; return; }
  const kpis = (INSIGHT.kpis||[]).map((k,i)=>`<div class="kpi" style="${i===3?'border-top-color:var(--amber)':''}"><b>${esc(k.value)}</b><span>${esc(k.label)}</span>${k.source_url?`<a href="${esc(k.source_url)}" target="_blank" rel="noopener">来源 · ${esc(k.source_date||'')}</a>`:''}</div>`).join('');
  const growth = INSIGHT.growth||[];
  const maxG = Math.max(100, ...growth.map(g=>Number(g.sales_growth_pct)||0));
  const growHtml = '<span class="h">类目</span><span class="h">销量环比</span><span class="h n">环比</span><span class="h x">跨境占比</span>' + growth.map(g=>`<span>${esc(g.category_zh)}</span><span class="t"><i style="width:${Math.min(100,Math.max(4,(Number(g.sales_growth_pct)||0)/maxG*100)).toFixed(1)}%"></i></span><span class="n">+${fmt(g.sales_growth_pct)}%</span><span class="x">${g.cross_border_pct!=null?Number(g.cross_border_pct).toFixed(1)+'%':'—'}</span>`).join('');
  const calHtml = (INSIGHT.calendar||[]).map(c=>`<div><b>${esc(c.date)}</b><span><strong>${esc(c.event)}</strong>：${esc(c.implication)}</span></div>`).join('');
  const topCat = (INSIGHT.top_categories||[]).map(c=>`<tr><td>${esc(c.category_zh)}</td><td class="n">${(Number(c.revenue_rub||0)/1e8).toFixed(1)} 亿 ₽</td><td class="n">${c.growth_pct>0?'+':''}${c.growth_pct}%</td><td class="n">${Number(c.cross_border_pct||0).toFixed(1)}%</td><td class="n">${fmt(c.sellers)}</td><td class="n">${c.return_rate_pct!=null?Number(c.return_rate_pct).toFixed(1)+'%':'—'}</td></tr>`).join('');
  const envHtml = (INSIGHT.environment||[]).map(e=>`<div class="ev ${e.tone==='good'?'good':''}"><h4>${esc(e.topic)} · ${esc(e.stage||'')}</h4><p>${esc(e.fact)}</p><p style="color:var(--hi)">对利润影响：${esc(e.impact)}</p><p class="so">${e.source_url?`<a href="${esc(e.source_url)}" target="_blank" rel="noopener">查看来源（${esc(e.source_date||'')}）</a>`:esc(e.source_date||'')}</p></div>`).join('');
  const dirHtml = (INSIGHT.directions||[]).map(d=>{
    const pks = d.product_keys||[];
    const firstIdx = ITEMS.findIndex(x=>pks.includes(x.product_key));
    const names = pks.map(pk=>{const it=ITEMS.find(x=>x.product_key===pk);return it?(it.title_zh||it.sku):pk}).join('、');
    return `<div class="dir"><h4>${esc(d.theme)}</h4><p style="margin:0;font-size:13px">${esc(names||'—')}</p>${firstIdx>=0?`<button class="go" data-jump-idx="${firstIdx}">去选品队列查看 →</button>`:''}</div>`;
  }).join('');
  const watchHtml = (INSIGHT.watch_signals||[]).map(s=>`<li style="margin:6px 0">${esc(s)}</li>`).join('');
  const bgHtml = Array.isArray(INSIGHT.platform_background) && INSIGHT.platform_background.length
    ? `<div class="box"><h3>平台背景</h3><ul style="margin:0;padding-left:18px">${INSIGHT.platform_background.map(x=>`<li style="margin:5px 0">${esc(x)}</li>`).join('')}</ul></div>` : '';
  el.innerHTML = `
    <h2 style="margin:0;font-size:clamp(22px,3vw,34px);color:var(--hi);line-height:1.18">${esc(INSIGHT.headline)}</h2>
    <p class="lead" style="margin-top:8px;max-width:78ch">${esc(INSIGHT.subline)}</p>
    <div class="kpis">${kpis}</div>
    <div class="sec two">
      <div class="box"><h3>增长最快的跨境友好类目</h3><div class="gr">${growHtml}</div></div>
      <div class="box"><h3>未来 4 个月俄语区消费日历</h3><div class="cal">${calHtml}</div></div>
    </div>
    ${topCat?`<div class="sec box"><h3>全站营收 Top 5 大类目（对照：为什么新跨境更适合中小轻小类目）</h3><div class="scroll"><table class="tbl"><thead><tr><th>类目</th><th class="n">30天营收</th><th class="n">环比</th><th class="n">跨境占比</th><th class="n">出单卖家</th><th class="n">退货/取消率</th></tr></thead><tbody>${topCat}</tbody></table></div></div>`:''}
    <div class="sec"><h3>外部环境：直接影响利润的四件事</h3><div class="env">${envHtml}</div></div>
    <div class="sec"><h3>本轮重点选品方向</h3><div class="dirs">${dirHtml}</div></div>
    <div class="sec two">
      <div class="box"><h3>观察清单（出现以下信号立即调整）</h3><ul style="margin:0;padding-left:18px">${watchHtml}</ul></div>
      ${bgHtml || `<div class="box"><h3>快速开始</h3><p class="lead">看完大盘方向后，点击下方按钮进入本期 ${ITEMS.length} 个标杆商品逐张筛选或直接查看 ${REPORTS.length} 份深度调研。</p><button class="btn next" style="margin:0" data-tab="queue">进入选品候选池 →</button></div>`}
    </div>`;
}

function renderPips(){
  $('pips').innerHTML = ITEMS.map((it,i)=>`<button class="pip ${i===curIdx?'on':''} ${localDec[it.product_key]||''}" title="${esc(it.title_zh||it.title_ru)}" data-idx="${i}"></button>`).join('');
}

function renderQueue(){
  renderPips();
  const el = $('v-queue');
  if(!ITEMS.length){ el.innerHTML = '<div class="box">暂无推荐商品。</div>'; return; }
  const done = curIdx >= ITEMS.length;
  const thumbs = `<div class="thumbs">${ITEMS.map((it,i)=>{
    const t = TIER_MAP[it.tier]||['观察','#9ca3af'];
    const img = (it.image_urls&&it.image_urls[0])||'';
    const dm = {want:'已候选',watch:'观察中',skip:'已跳过',research:'已调研'}[localDec[it.product_key]];
    return `<button class="th ${i===curIdx?'cur':''}" data-idx="${i}">${img?`<img src="${esc(img)}" alt="">`:''}<small style="color:${dm?'#fff':t[1]}">${esc(dm||t[0])}</small><span>${i+1}. ${esc(it.title_zh||it.title_ru)}</span></button>`;
  }).join('')}</div>`;

  if(done){
    const want = ITEMS.filter(x=>localDec[x.product_key]==='want'||localDec[x.product_key]==='research');
    const watch = ITEMS.filter(x=>localDec[x.product_key]==='watch');
    const skip = ITEMS.filter(x=>localDec[x.product_key]==='skip'||!localDec[x.product_key]);
    const col = (h,arr,c)=>`<div class="box"><h3 style="color:${c}">${h}（${arr.length}）</h3>${arr.length?`<ul style="margin:0;padding-left:18px">${arr.map(p=>`<li style="margin:4px 0">${esc(p.title_zh||p.title_ru)} · ${fmt(p.price_rub)} ₽ · 上限 ¥${p.purchase_ceiling_cny!=null?p.purchase_ceiling_cny.toFixed(1):'—'}</li>`).join('')}</ul>`:'<p class="note">无</p>'}</div>`;
    el.innerHTML = `<h2 style="color:var(--hi)">已完成本轮 ${ITEMS.length} 个商品浏览</h2>
      <div class="g2" style="grid-template-columns:repeat(3,minmax(0,1fr))">${col('候选 / 调研',want,'var(--green)')}${col('观察',watch,'var(--amber)')}${col('跳过 / 未处理',skip,'var(--dim)')}</div>
      <div class="actions"><button class="btn add" id="btn-copy-summary">复制候选清单</button><button class="btn" data-idx="0">从第 1 张重新看</button><span class="note" id="copy-tip"></span></div>${thumbs}${renderFunnelFooter()}`;
    return;
  }

  const p = ITEMS[curIdx];
  const t = TIER_MAP[p.tier]||['观察','#9ca3af'];
  const kw = p.core_keyword||{};
  const img = (p.image_urls&&p.image_urls[0])||'';
  const repIdx = REPORTS.findIndex(r=>r.product_key===p.product_key);
  const precs = p.precedents||[];
  const lts = p.long_tail||[];
  const scores = p.scores||{};
  const dec = localDec[p.product_key]||'';

  el.innerHTML = `
    <div style="display:flex;flex-wrap:wrap;justify-content:space-between;align-items:baseline;gap:8px;margin-bottom:12px">
      <h2 style="margin:0;font-size:clamp(22px,3vw,32px);color:var(--hi)">${esc(p.title_zh||p.title_ru)}</h2>
      <span class="note" style="margin:0">核心词：<b style="color:var(--hi)">${esc(kw.ru||'—')}</b>${kw.zh?`（${esc(kw.zh)}）`:''} · <a href="${esc(p.ozon_url||('https://www.ozon.ru/product/'+p.sku+'/'))}" target="_blank" rel="noopener">打开 Ozon 原链接 ↗</a></span>
    </div>
    <div class="grid">
      <div>
        <div class="cap">
          ${img?`<img src="${esc(img)}" alt="${esc(p.title_zh||p.title_ru)}">`:''}
          <div class="tier">${curIdx+1} / ${ITEMS.length} · <span style="color:${t[1]}">${t[0]}</span> · 综合 ${Number(p.total_score||0).toFixed(2)} / 5</div>
          <div class="foot">
            <div class="price">${fmt(p.price_rub)} ₽<small>近30天月销 ${fmt(p.sales_30d)} 单（${p.sales_growth_pct>0?'+':''}${fmt(p.sales_growth_pct)}%）· 评分 ${p.rating??'—'}（${fmt(p.reviews)} 评）</small></div>
            <div style="text-align:right"><div style="font-size:12px;color:#d5dde5">采购价上限</div><div style="font-size:22px;font-weight:900;color:${(p.purchase_ceiling_cny||0)>0?'var(--green)':'var(--red)'}">${p.purchase_ceiling_cny!=null?'¥'+Number(p.purchase_ceiling_cny).toFixed(1):'—'}</div></div>
          </div>
        </div>
        ${reentry(p)}
    <div class="tags">${(p.tags||[]).map(x=>`<span class="tag">${esc(x)}</span>`).join('')}${(p.warn_tags||[]).map(x=>`<span class="tag warn">${esc(x)}</span>`).join('')}</div>
        <div class="box" style="margin-top:12px"><h3>跨境同款先例</h3>${precs.length?`<div class="scroll"><table class="tbl"><thead><tr><th>先例 SKU</th><th class="n">售价</th><th class="n">月销</th><th class="n">增速</th><th class="n">评价</th></tr></thead><tbody>${precs.map(r=>`<tr><td><a href="https://www.ozon.ru/product/${esc(r.sku)}/" target="_blank" rel="noopener">${esc(r.sku)}</a></td><td class="n">${fmt(r.price_rub)} ₽</td><td class="n">${fmt(r.sales_30d)}</td><td class="n">${r.growth_pct!=null?(r.growth_pct>0?'+':'')+fmt(r.growth_pct)+'%':'—'}</td><td class="n">${fmt(r.reviews)}</td></tr>`).join('')}</tbody></table></div>`:'<p class="note" style="margin:0">主推标杆本身为代表性跨境新链接（无额外合并同款）。</p>'}</div>
        <div class="box"><h3>长尾词机会</h3>${lts.length?`<div class="scroll"><table class="tbl"><thead><tr><th>长尾词（俄语 / 中文）</th><th class="n">月搜索</th><th class="n">环比</th></tr></thead><tbody>${lts.map(l=>`<tr><td>${esc(l.ru)}${l.zh?`<div class="note" style="margin:0">${esc(l.zh)}</div>`:''}</td><td class="n">${fmt(l.monthly_searches)}</td><td class="n ${(l.growth_pct||0)>=30?'up':(l.growth_pct||0)<0?'down':''}">${l.growth_pct!=null?(l.growth_pct>0?'+':'')+Number(l.growth_pct).toFixed(1)+'%':'—'}</td></tr>`).join('')}</tbody></table></div>`:'<p class="note" style="margin:0">暂无长尾词补充。</p>'}</div>
      </div>
      <div>
        <div class="actions">
          <button class="btn add ${dec==='want'?'on':''}" data-act="want">${dec==='want'?'✓ 已加入候选':'加入候选'}</button>
          <button class="btn watch ${dec==='watch'?'on':''}" data-act="watch">${dec==='watch'?'✓ 观察中':'加入观察'}</button>
          <button class="btn skip ${dec==='skip'?'on':''}" data-act="skip">不感兴趣</button>
          ${repIdx>=0?`<button class="btn" data-jump-rep="${esc(p.product_key)}">查看深度调研 →</button>`:''}
          <button class="btn next" data-act="next">${curIdx===ITEMS.length-1?'查看本轮汇总':'下一个'} →</button>
        </div>
        <div class="box"><h3>为什么推荐给你</h3><ul class="why">${(p.reasons||[]).map(r=>`<li>${esc(r)}</li>`).join('')}</ul></div>
        <div class="box"><h3>核心词数据（近 30 天）</h3><div class="stats">
          <div class="stat"><b>${fmt(kw.monthly_searches)}</b><span>月搜索量</span></div>
          <div class="stat"><b class="${(kw.search_growth_pct||0)>=30?'up':(kw.search_growth_pct||0)<0?'down':'mid'}">${kw.search_growth_pct!=null?(kw.search_growth_pct>0?'+':'')+Number(kw.search_growth_pct).toFixed(1)+'%':'—'}</b><span>搜索环比</span></div>
          <div class="stat"><b class="${(kw.market_space||0)>=100?'up':(kw.market_space||0)<30?'down':'mid'}">${fmt(kw.market_space)}</b><span>市场空间</span></div>
          <div class="stat"><b class="${(kw.concentration_pct||100)<=35?'up':(kw.concentration_pct||0)>=45?'down':'mid'}">${kw.concentration_pct!=null?Number(kw.concentration_pct).toFixed(1)+'%':'—'}</b><span>转化集中度</span></div>
          <div class="stat"><b class="${(kw.return_rate_pct||99)<=12?'up':(kw.return_rate_pct||0)>20?'down':'mid'}">${kw.return_rate_pct!=null?Number(kw.return_rate_pct).toFixed(1)+'%':'—'}</b><span>退货/取消率</span></div>
          <div class="stat"><b>${kw.avg_price_rub!=null?fmt(kw.avg_price_rub)+' ₽':'—'}</b><span>关键词均价</span></div>
        </div></div>
        <div class="box"><h3>7 维评分拆解</h3><div class="dims">${Object.keys(DN).map(k=>{const v=Number(scores[k]||0);return `<div class="dim"><span>${DN[k]}</span><div class="bar"><i class="${v<=2?'lo':''}" style="width:${v*20}%"></i></div><span style="text-align:right">${v}</span></div>`}).join('')}</div></div>
        <div class="box"><h3>风险与注意事项</h3><ul class="why risk">${(p.risks||[]).map(r=>`<li>${esc(r)}</li>`).join('')}</ul>${p.est&&p.est.assumptions_note?`<p class="note">${esc(p.est.assumptions_note)}</p>`:''}</div>
      </div>
    </div>
    <h4 style="margin:12px 0 4px;font-size:13px;color:var(--dim)">队列快选条（点击任意商品跳转，← → 键切换）</h4>
    ${thumbs}
    ${renderFunnelFooter()}`;
}

function renderFunnelFooter(){
  const f = D.funnel||{};
  const rej = D.rejected_hot||[];
  const notes = D.notes||[];
  return `<div class="sec box">
    <h3>本轮筛选过程与已否决热门品</h3>
    ${notes.length?`<ul style="margin:6px 0 12px;padding-left:18px;font-size:13.5px">${notes.map(n=>`<li style="margin:4px 0">${esc(n)}</li>`).join('')}</ul>`:''}
    <div class="funnel">
      <div class="fs"><b>${fmt(f.categories)}</b><span>命中跨境友好类目</span></div>
      <div class="fs"><b>${fmt(f.products)}</b><span>初筛跨境新链接</span></div>
      <div class="fs"><b>${fmt(f.reviewed)}</b><span>逐条复核商品</span></div>
      <div class="fs"><b>${fmt(f.candidates)}</b><span>保留有效候选</span></div>
      <div class="fs"><b>${fmt(f.keywords_checked)}</b><span>核查核心词数</span></div>
      <div class="fs"><b>${fmt(f.selected||ITEMS.length)}</b><span>最终入选推荐</span></div>
    </div>
    ${rej.length?`<h4 style="margin:18px 0 6px;color:var(--hi)">已否决的高风险热门品</h4><div class="rej">${rej.map(r=>`<div class="rj"><h4>${esc(r.category)}</h4><p style="color:var(--dim)">${esc(r.evidence)}</p><p>${esc(r.reason)}</p></div>`).join('')}</div>`:''}
  </div>`;
}

function renderTable(){
  const rows = ITEMS.map((p,i)=>{
    const t = TIER_MAP[p.tier]||['观察','#9ca3af'];
    const rep = REPORTS.find(r=>r.product_key===p.product_key);
    const dec = DEC_MAP[p.current_decision] || ({want:'已候选',watch:'观察中',skip:'已跳过'}[localDec[p.product_key]]) || '待决策';
    return `<tr>
      <td class="n">${i+1}</td>
      <td><a href="#" data-jump-idx="${i}" style="font-weight:700">${esc(p.title_zh||p.title_ru)}</a>${reentry(p)}<div class="note" style="margin:0">${esc(p.core_keyword&&p.core_keyword.ru||'')}</div></td>
      <td style="color:${t[1]};font-weight:700;white-space:nowrap">${t[0]}</td>
      <td class="n">${Number(p.total_score||0).toFixed(2)}</td>
      <td class="n">${fmt(p.price_rub)} ₽</td>
      <td class="n">${fmt(p.sales_30d)}</td>
      <td class="n">${p.weight_g!=null?fmt(p.weight_g)+' g':'—'}</td>
      <td class="n" style="color:${(p.purchase_ceiling_cny||0)>0?'var(--green)':'var(--red)'};font-weight:700">${p.purchase_ceiling_cny!=null?'¥'+Number(p.purchase_ceiling_cny).toFixed(1):'—'}</td>
      <td>${esc(dec)}${rep?` · <a href="#" data-jump-rep="${esc(p.product_key)}">${esc(rep.verdict_label)}</a>`:''}</td>
    </tr>`;
  }).join('');
  $('v-table').innerHTML = `<div class="box"><h3>全部 ${ITEMS.length} 个推荐商品总览</h3><div class="scroll"><table class="tbl"><thead><tr><th class="n">#</th><th>商品</th><th>档位</th><th class="n">综合分</th><th class="n">售价</th><th class="n">月销</th><th class="n">重量</th><th class="n">采购上限</th><th>状态 / 调研结论</th></tr></thead><tbody>${rows}</tbody></table></div></div>`;
}

const calcState = {};
function getInputs(){
  const num = (id,d)=>{const el=$(id); if(!el) return d; const v=parseFloat(el.value); return isNaN(v)?d:v;};
  return {ads:num('a-ads',ECON.ads_pct||8)/100, fx:num('a-fx',ECON.payout_fx_pct||2)/100, m:num('a-m',ECON.target_margin_pct||15)/100, rate:num('a-rate',ECON.fx_rub_per_cny||12.44), lv:($('a-lv')&&$('a-lv').value)||'eco'};
}
function calcReport(idx){
  const r = REPORTS[idx], rep = r.report||{}, ec = rep.economics||{};
  const st = calcState[idx] || {P: ec.price_rub||1290, G: Math.round((ec.weight_g||400)+Math.max((ec.weight_g||400)*0.1,30)), C: ec.reference_cost_cny||0};
  calcState[idx] = st;
  const A = getInputs();
  const P = st.P, g = st.G, ret = ((ec.assumptions&&ec.assumptions.return_rate_pct)||12)/100;
  const comm = P<=1500 ? 0.12 : 0.15;
  const T = LV[A.lv];
  let grp, t;
  if(P<=1500 && g<=500){grp='Extra Small';t=T.xs}
  else if(P<=1500){grp='Budget';t=T.bu}
  else if(P<=7000 && g<=2000){grp='Small';t=T.sm}
  else {grp='Big';t=T.bg}
  const logCny = t[0] + t[1]*g;
  const logRub = logCny * A.rate;
  const platRub = Math.max(15, Math.min(200, P*0.02));
  const rows = [
    [`平台佣金 ${(comm*100).toFixed(0)}%`, P*comm],
    [`广告推广 ${(A.ads*100).toFixed(0)}%`, P*A.ads],
    [`收款与换汇 ${(A.fx*100).toFixed(1)}%`, P*A.fx],
    [`目标净利润 ${(A.m*100).toFixed(0)}%`, P*A.m],
    [`跨境物流（${grp}）`, logRub],
    ['平台物流服务费 2%', platRub],
    [`退货损耗（退货率 ${(ret*100).toFixed(1)}%）`, ret*(logRub + 0.1*P)]
  ];
  const netForPurchase = P - rows.reduce((a,x)=>a+x[1],0);
  const ceilCny = netForPurchase / A.rate;
  const actualProfitCny = st.C>0 ? (P - (P*(comm+A.ads+A.fx) + logRub + platRub + ret*(logRub+0.1*P)))/A.rate - st.C : null;
  const actualMargin = (actualProfitCny!=null && P>0) ? (actualProfitCny*A.rate/P*100) : null;
  const jumpWarn = (g>500 && g<=650) ? '⚠️ 包装重量已越过 500 g 临界线，运费跳档明显，建议压缩包材至 ≤ 500 g'
    : (P>1500 && P<=1750) ? '⚠️ 售价已越过 1,500 ₽ 临界线（佣金 12%→15% 且物流跳档），建议测试 1,490 ₽' : '';
  return {P,g,C:st.C,grp,rows,ceilCny,actualProfitCny,actualMargin,jumpWarn};
}
function sparkSvg(pts){
  if(!pts||!pts.length) return '<p class="note">暂无 24 个月趋势数据</p>';
  const vals = pts.map(x=>Number(x[1])||0);
  const mx = Math.max(1, ...vals), n = vals.length, W=560, H=110;
  const x = i => 10 + (n===1?W/2:i*(W-20)/(n-1)), y = v => H-12-(v/mx)*(H-24);
  const poly = vals.map((v,i)=>x(i).toFixed(1)+','+y(v).toFixed(1)).join(' ');
  return `<svg viewBox="0 0 ${W} ${H}" style="width:100%;height:110px;display:block"><polygon points="10,${H-12} ${poly} ${W-10},${H-12}" fill="rgba(102,192,244,.15)"/><polyline points="${poly}" fill="none" stroke="#66c0f4" stroke-width="2"/><circle cx="${x(n-1)}" cy="${y(vals[n-1])}" r="4" fill="#a4d007"/></svg><div style="display:flex;justify-content:space-between;font-size:12px;color:var(--dim)"><span>${esc(pts[0][0])}</span><span>峰值 ${mx.toFixed(1)}k</span><span>${esc(pts[n-1][0])}：${vals[n-1].toFixed(1)}k</span></div>`;
}
function renderDeepCosts(){
  REPORTS.forEach((r,idx)=>{
    const c = calcReport(idx);
    const el = $('cost-'+idx);
    if(el){
      el.innerHTML = (c.jumpWarn?`<div class="warn-box">${c.jumpWarn}</div>`:'')
        + `<div><span>计划售价</span><span>${fmt(Math.round(c.P))} ₽</span></div>`
        + c.rows.map(x=>`<div><span>− ${esc(x[0])}</span><span>${fmt(Math.round(x[1]))} ₽</span></div>`).join('')
        + `<div class="tot ${c.ceilCny<0?'neg':''}"><span>可承受采购价上限</span><span>${c.ceilCny<0?'无法盈利（¥'+c.ceilCny.toFixed(1)+'）':'≤ ¥'+c.ceilCny.toFixed(1)}</span></div>`
        + (c.actualProfitCny!=null?`<div class="tot ${c.actualProfitCny<0?'neg':''}"><span>按拿货价 ¥${c.C} 预估单件净利</span><span>¥${c.actualProfitCny.toFixed(1)}（${c.actualMargin.toFixed(1)}%）</span></div>`:'');
    }
    const td = $('sum-ceil-'+idx);
    if(td) td.textContent = c.ceilCny<0 ? '无法盈利' : '≤ ¥'+c.ceilCny.toFixed(1);
  });
}
function renderDeep(){
  const el = $('v-deep');
  if(!REPORTS.length){ el.innerHTML = '<div class="box">本批次暂无关联深度调研报告。</div>'; return; }
  const sumRows = REPORTS.map((r,idx)=>{
    const rep = r.report||{}, it = ITEMS.find(x=>x.product_key===r.product_key);
    const name = (it&&(it.title_zh||it.title_ru)) || (rep.segment&&rep.segment.keyword_zh) || r.product_key;
    const invN = (rep.inventory_match||[]).length;
    return `<tr><td><a href="#rep-${esc(r.product_key)}" style="font-weight:700">${esc(name)}</a></td><td class="v-${esc(r.verdict)}" style="font-weight:700">${esc(r.verdict_label)}</td><td>${esc(rep.lifecycle&&rep.lifecycle.stage_label||'—')}</td><td class="n">${fmt(rep.economics&&rep.economics.price_rub)} ₽</td><td class="n" id="sum-ceil-${idx}">—</td><td>${invN?`命中 ${invN} 款`:'无同款'}</td><td>${esc(rep.stocking&&rep.stocking.first_batch||'—')}</td></tr>`;
  }).join('');

  const cards = REPORTS.map((r,idx)=>{
    const rep = r.report||{}, it = ITEMS.find(x=>x.product_key===r.product_key), c = calcReport(idx);
    const name = (it&&(it.title_zh||it.title_ru)) || (rep.segment&&rep.segment.keyword_zh) || r.product_key;
    const wis = rep.why_it_sells||{}, lc = rep.lifecycle||{}, pr = rep.pricing||{}, st = rep.stocking||{}, li = rep.listing||{};
    const inv = rep.inventory_match||[];
    return `<article class="pc ${esc(r.verdict)}" id="rep-${esc(r.product_key)}">
      <header style="display:flex;flex-wrap:wrap;justify-content:space-between;gap:8px;align-items:baseline">
        <h3 style="margin:0;font-size:22px;color:var(--hi)">${esc(name)}</h3>
        <span class="v-${esc(r.verdict)}" style="font-weight:800;font-size:16px">${esc(r.verdict_label)} · ${esc(lc.stage_label||'')}</span>
      </header>
      <p style="margin:8px 0 14px;font-size:15px;color:var(--hi)">${esc(r.one_liner)}</p>
      <div class="g2">
        <div class="bx"><h4>标杆 Top 10 vs 普通款对比</h4><p class="note" style="margin:0 0 6px">${esc(rep.segment&&rep.segment.definition||'')}</p><table class="tbl"><thead><tr><th>指标</th><th class="n">标杆</th><th class="n">普通款</th></tr></thead><tbody>${(wis.compare||[]).map(row=>`<tr><td>${esc(row[0])}</td><td class="n"><b style="color:var(--hi)">${esc(row[1])}</b></td><td class="n">${esc(row[2])}</td></tr>`).join('')}</tbody></table></div>
        <div class="bx"><h4>标杆共性与差异</h4><ul class="why">${(wis.common_points||[]).map(x=>`<li>${esc(x)}</li>`).join('')}</ul><ul class="why risk" style="margin-top:8px">${(wis.differences||[]).map(x=>`<li>${esc(x)}</li>`).join('')}</ul></div>
        <div class="bx"><h4>实时成本与采购价上限试算器</h4>
          <div class="pin">
            <label>计划售价 ₽<input type="number" data-ridx="${idx}" data-field="P" value="${c.P}" step="10"></label>
            <label>包装重量 g<input type="number" data-ridx="${idx}" data-field="G" value="${c.g}" step="10"></label>
            <label>1688 拿货价 ¥<input type="number" data-ridx="${idx}" data-field="C" value="${c.C}" step="1"></label>
          </div>
          <div class="cost" id="cost-${idx}"></div>
        </div>
        <div class="bx"><h4>近 24 个月搜索趋势与生命周期</h4>${sparkSvg(lc.trend_24m)}<ul style="margin:8px 0 0;padding-left:18px;font-size:13px">${(lc.evidence||[]).map(x=>`<li style="margin:4px 0">${esc(x)}</li>`).join('')}</ul></div>
        <div class="bx"><h4>价格带销量分布</h4><div class="bands">${(pr.bands||[]).map(b=>`<div><span>${fmt(b[0])}–${fmt(b[0]+(pr.band_width||500))} ₽</span><i style="width:${Math.min(100,b[1])}%"></i><span style="text-align:right">${b[1]}%</span></div>`).join('')}</div><p style="margin:8px 0 0;font-size:13.5px">${esc(pr.advice||'')}</p></div>
        <div class="bx"><h4>自有货盘匹配与备货建议</h4>
          ${inv.length?`<ul class="why">${inv.map(m=>`<li><b>${esc(m.sku_code)}</b>（${esc(m.suggestion)}）：${esc(m.name_cn)} · 参考价 ¥${m.reference_price_cny??'—'} · ${esc(m.reason)}</li>`).join('')}</ul>`:'<p class="note" style="margin:0 0 8px">自有货盘暂无同款，需外部采购。</p>'}
          <p style="margin:6px 0 0;font-size:13.5px"><b>首批建议：</b>${esc(st.first_batch||'—')} · <b>补货周期：</b>${esc(st.reorder_cycle||'—')}</p>
          ${st.battery_note?`<div class="warn-box">${esc(st.battery_note)}</div>`:''}
        </div>
        <div class="bx" style="grid-column:1/-1"><h4>上架交接包（俄语标题 + 卖点 + 主图拍摄）</h4>
          <div class="g2">
            <div><div class="ru" id="title-ru-${idx}">${esc(li.title_ru||'')}</div><p class="note">${esc(li.title_zh||'')}</p><button class="btn" style="margin-top:6px" data-copy-id="title-ru-${idx}">复制俄语标题</button></div>
            <div><p style="margin:0 0 6px;font-size:13.5px"><b>必写卖点：</b>${esc((li.must_have_points||[]).join('；'))}</p><p style="margin:0;font-size:13.5px"><b>主图要点：</b>${esc((li.main_image_points||[]).join('；'))}</p></div>
          </div>
        </div>
      </div>
    </article>`;
  }).join('');

  el.innerHTML = `
    <h2 style="margin:0;color:var(--hi)">深度调研多品横评与实时成本试算（共 ${REPORTS.length} 品）</h2>
    <div class="asm" id="asm">
      <label>广告推广 %<input id="a-ads" type="number" value="${ECON.ads_pct||8}" step="1"></label>
      <label>收款换汇 %<input id="a-fx" type="number" value="${ECON.payout_fx_pct||2}" step="0.5"></label>
      <label>目标净利 %<input id="a-m" type="number" value="${ECON.target_margin_pct||15}" step="1"></label>
      <label>汇率 ₽/¥<input id="a-rate" type="number" value="${ECON.fx_rub_per_cny||12.44}" step="0.01"></label>
      <label>物流线路<select id="a-lv"><option value="eco">经济型（24–29 天）</option><option value="std">标准型（约 19 天）</option></select></label>
    </div>
    <div class="box" style="margin-top:14px"><div class="scroll"><table class="tbl"><thead><tr><th>商品</th><th>结论</th><th>生命周期</th><th class="n">建议售价</th><th class="n">实时采购上限</th><th>货盘匹配</th><th>首批建议</th></tr></thead><tbody>${sumRows}</tbody></table></div></div>
    ${cards}`;
  renderDeepCosts();
}

document.addEventListener('click', e=>{
  const tab = e.target.closest('[data-tab]');
  if(tab){ switchTab(tab.dataset.tab); window.scrollTo({top:0}); return; }
  const ji = e.target.closest('[data-jump-idx]');
  if(ji){ e.preventDefault(); curIdx = Number(ji.dataset.jumpIdx)||0; switchTab('queue'); window.scrollTo({top:0}); return; }
  const jr = e.target.closest('[data-jump-rep]');
  if(jr){ e.preventDefault(); switchTab('deep'); const target = document.getElementById('rep-'+jr.dataset.jumpRep); if(target) target.scrollIntoView({behavior:'smooth'}); return; }
  const pi = e.target.closest('[data-idx]');
  if(pi){ curIdx = Number(pi.dataset.idx)||0; renderQueue(); window.scrollTo({top:0}); return; }
  const act = e.target.closest('[data-act]');
  if(act){
    const a = act.dataset.act, p = ITEMS[curIdx];
    if(a==='next'){ curIdx = Math.min(ITEMS.length, curIdx+1); renderQueue(); return; }
    if(p){ localDec[p.product_key] = localDec[p.product_key]===a ? '' : a; saveDec(); if(a==='skip') curIdx = Math.min(ITEMS.length, curIdx+1); renderQueue(); }
    return;
  }
  const cp = e.target.closest('[data-copy-id]');
  if(cp){ const t = document.getElementById(cp.dataset.copyId); if(t && navigator.clipboard){ navigator.clipboard.writeText(t.textContent).then(()=>{ cp.textContent='✓ 已复制'; setTimeout(()=>cp.textContent='复制俄语标题',1800); }); } return; }
  if(e.target && e.target.id==='btn-copy-summary'){
    const lines = ITEMS.filter(p=>localDec[p.product_key]==='want'||localDec[p.product_key]==='watch').map(p=>`[${localDec[p.product_key]==='want'?'候选':'观察'}] ${p.title_zh||p.title_ru}｜${fmt(p.price_rub)} ₽｜月销 ${fmt(p.sales_30d)}｜采购上限 ¥${p.purchase_ceiling_cny!=null?p.purchase_ceiling_cny.toFixed(1):'—'}｜${p.ozon_url||''}`);
    navigator.clipboard && navigator.clipboard.writeText(lines.join('\n')||'暂无选中商品').then(()=>{ $('copy-tip').textContent='已复制 '+lines.length+' 条'; });
  }
});
document.addEventListener('input', e=>{
  if(e.target.closest('#asm')){ renderDeepCosts(); return; }
  if(e.target.dataset && e.target.dataset.ridx != null){
    const idx = Number(e.target.dataset.ridx), f = e.target.dataset.field, v = parseFloat(e.target.value);
    if(!isNaN(v)){ calcState[idx][f] = v; renderDeepCosts(); }
  }
});
document.addEventListener('keydown', e=>{
  if(activeTab!=='queue' || e.target.closest('input,textarea,select')) return;
  if(e.key==='ArrowRight'){ curIdx = Math.min(ITEMS.length, curIdx+1); renderQueue(); }
  if(e.key==='ArrowLeft'){ curIdx = Math.max(0, curIdx-1); renderQueue(); }
});

renderInsight();
renderDeep();
switchTab(activeTab);
})();
</script>
</body>
</html>
"##;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{DimensionScores, ExploreCardItem};

    #[test]
    fn test_render_offline_html_escapes_script_and_contains_sections() {
        let detail = RecRunDetailResponse {
            run_id: "run_20261214".to_string(),
            run_date: "2026-12-14".to_string(),
            outcome: None,
            requested: 30,
            actual_count: 1,
            skill_version: "2.1".to_string(),
            status: "partial".to_string(),
            items: vec![ExploreCardItem {
                run_date: None,
                product_key: "ozon:5834404163".to_string(),
                sku: "5834404163".to_string(),
                ozon_url: Some("https://www.ozon.ru/product/5834404163/".to_string()),
                title_ru: "Проектор </script> звездного неба".to_string(),
                title_zh: Some("星空投影夜灯".to_string()),
                category: Some("Night Light".to_string()),
                image_urls: vec![],
                cached_images: vec![],
                is_watchlisted: false,
                watch_days: None,
                watch_overdue: false,
                delta_sales_pct: None,
                delta_price_rub: None,
                delta_sellers: None,
                delta_rating: None,
                price_rub: Some(1490.0),
                price_cny: Some(120.0),
                sales_30d: Some(1967),
                sales_growth_pct: Some(144.0),
                revenue_30d_rub: Some(3289349.0),
                rating: Some(4.7),
                reviews: Some(263),
                launch_date: Some("2026-09-18".to_string()),
                weight_g: Some(350.0),
                seller_type: Some("cross_border".to_string()),
                fulfillment: Some("realFBS".to_string()),
                gross_margin_pct: Some(53.0),
                purchase_ceiling_cny: Some(54.5),
                tier: "main".to_string(),
                total_score: 4.2,
                scores: Some(DimensionScores {
                    demand: 4.0,
                    trend: 4.0,
                    comp: 5.0,
                    proof: 5.0,
                    after: 2.0,
                    window: 5.0,
                    ship: 4.0,
                }),
                core_keyword: None,
                long_tail: vec![],
                reasons: vec!["月销 1,967 单".to_string()],
                risks: vec!["退货 16.6%".to_string()],
                precedents: vec![],
                est: None,
                resurfaced_reason: None,
                feedback_adjustments: vec![],
                tags: vec!["常青礼品".to_string()],
                warn_tags: vec!["退货 16.6%".to_string()],
                current_decision: None,
                current_decision_reason: None,
                has_research_report: false,
                latest_verdict: None,
                latest_verdict_label: None,
                data_incomplete: false,
            }],
            funnel: None,
            rejected_hot: vec![],
            notes: vec!["测试说明".to_string()],
            insight: Some(json!({"headline": "测试大盘标题", "subline": "测试副标题", "kpis": []})),
        };

        let html = render_run_html_report(
            &detail,
            detail.insight.as_ref(),
            &[],
            &EconomicsConfig::default(),
        )
        .unwrap();

        assert!(html.contains("Ozon 选品报告 · 2026-12-14"));
        assert!(html.contains(r#""status":"partial""#));
        assert!(html.contains("星空投影夜灯"));
        // Verify raw </script> inside JSON was safely escaped
        assert!(!html.contains("Проектор </script>"));
        assert!(html.contains(r"Проектор <\/script>"));
    }
}

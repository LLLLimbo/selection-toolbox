// Seerfar 关键词 24 个月搜索趋势（在 Seerfar 关键词详情页里执行）
// 页面：https://www.seerfar.cn/admin/keyword-detail?keyword=<URL 编码的俄语关键词>&platform=OZON
// 原理：这一页是单页应用。本脚本只「旁听」页面自己发出的请求，并记录响应内容；
//       不会自己发请求，也不会读取或复制鉴权信息。
// 用法：
//   1. 打开上面的页面，把本文件内容粘贴到页面里执行（会安装一个只读钩子）。
//   2. 用页面顶部的关键词输入框依次搜索要看的关键词（核心词 + 1–2 个长尾词），每次等图表加载完成。
//   3. 调用 JSON.stringify(window.__trend()) 读取全部结果：
//      { <关键词>: { months: [[ 'YYYY-MM', 月搜索量(千次) ], ...], yoy_pct, last3_vs_prev3_pct, peak_month, trough_month } }
(() => {
  if (window.__kdHooked) return;
  window.__kdHooked = true;
  window.__kd = window.__kd || {};
  const open = XMLHttpRequest.prototype.open;
  const send = XMLHttpRequest.prototype.send;
  XMLHttpRequest.prototype.open = function (m, url) { this.__url = url; return open.apply(this, arguments); };
  XMLHttpRequest.prototype.send = function (body) {
    this.addEventListener('load', () => {
      try {
        if (!String(this.__url || '').includes('keyword/detail/search')) return;
        const data = JSON.parse(this.responseText).data;
        let q = null;
        try { q = JSON.parse(body || '{}').keyword; } catch (e) { /* 忽略 */ }
        q = q || (document.querySelector('input[placeholder*="eyword"]') || {}).value || ('kw' + Object.keys(window.__kd).length);
        window.__kd[q] = data;
      } catch (e) { /* 忽略非 JSON 响应 */ }
    });
    return send.apply(this, arguments);
  };
})();

window.__trend = () => {
  const out = {};
  for (const [kw, data] of Object.entries(window.__kd || {})) {
    const list = ((data || {}).trend || {}).searchVolumeTrendList || (data || {}).searchVolumeTrendList || [];
    const byMonth = {};
    list.forEach(p => {
      const d = String(p.date || p.time || p.week || p.x || '');
      const v = Number(p.searchVolume ?? p.value ?? p.y ?? 0);
      const m = d.slice(0, 7);
      if (/^\d{4}-\d{2}$/.test(m)) byMonth[m] = (byMonth[m] || 0) + v;
    });
    const months = Object.keys(byMonth).sort().map(m => [m, Math.round(byMonth[m] / 100) / 10]);
    const val = i => (months.at(i) || [null, null])[1];
    const n = months.length;
    const sum = (a, b) => months.slice(a, b).reduce((x, r) => x + r[1], 0);
    const yoy = n >= 13 && val(-13) ? Math.round(100 * (val(-1) / val(-13) - 1)) : null;
    const l3 = n >= 6 ? sum(n - 3, n) : null, p3 = n >= 6 ? sum(n - 6, n - 3) : null;
    const sorted = [...months].sort((a, b) => b[1] - a[1]);
    out[kw] = {
      months,
      yoy_pct: yoy,
      last3_vs_prev3_pct: p3 ? Math.round(100 * (l3 / p3 - 1)) : null,
      peak_month: (sorted[0] || [null])[0],
      trough_month: (sorted.at(-1) || [null])[0],
      note: '最后一个月可能未满，比较同比时注意'
    };
  }
  return out;
};

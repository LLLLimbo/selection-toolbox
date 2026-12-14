// Seerfar 商品表抽取（在 Seerfar 的 Product Research 页面里执行，只读取页面已经显示的表格）
// 用法：表格加载完成后，把本文件内容粘贴到页面里执行，再调用：
//       JSON.stringify(window.__rows())
// 返回当前页每一行的结构化数据。列按表头名称匹配，列顺序变化不影响结果；
// 某一列不存在时，对应字段为 null。
window.__rows = () => {
  const heads = Array.from(document.querySelectorAll('thead th')).map(th => th.innerText.trim());
  const col = name => heads.findIndex(h => h === name || h.startsWith(name));
  const num = s => {
    if (!s) return null;
    const m = s.replace(/\s/g, '').replace(/,/g, '').match(/-?[\d.]+/);
    return m ? +m[0] : null;
  };
  const pct = s => {
    const m = (s || '').replace(/,/g, '').match(/[+-]?[\d.]+%/);
    return m ? parseFloat(m[0]) : null;
  };
  const C = {
    product: col('Product / SKU'), category: col('Categories'), price: col('Price'),
    sales: col('Sales Volume'), revenue: col('Revenue'), gm: col('Gross Margin'),
    vtc: col('View-to-cart rate'), ret: col('Return/cancellation rate'),
    reviews: col('NO. Ratings'), rating: col('Ratings'), launch: col('Launch Age'),
    weight: col('Weight'), seller: col('Seller type'), ff: col('Fulfillment')
  };
  return Array.from(document.querySelectorAll('tbody tr')).map(tr => {
    const tds = Array.from(tr.querySelectorAll('td'));
    const txt = i => (i >= 0 && tds[i]) ? tds[i].innerText.replace(/\s+/g, ' ').trim() : '';
    const cell = C.product >= 0 ? tds[C.product] : tr;
    const raw = txt(C.product);
    const sku = (raw.match(/\d{8,12}/) || [null])[0];
    const link = cell && cell.querySelector('a[href*="ozon.ru"]');
    const imgs = Array.from((cell || tr).querySelectorAll('img'))
      .map(img => img.currentSrc || img.src || img.getAttribute('data-src'))
      .filter(u => u && /^https?:/.test(u));
    const sv = txt(C.sales);
    const la = txt(C.launch);
    return {
      sku,
      product_key: sku ? 'ozon:' + sku : null,
      title_ru: raw.replace(/\d{8,12}.*$/, '').trim() || null,
      ozon_url: link ? link.href : (sku ? 'https://www.ozon.ru/product/' + sku + '/' : null),
      image_urls: Array.from(new Set(imgs)),
      category: txt(C.category) || null,
      price_rub: num(txt(C.price)),
      sales_30d: num(sv.split(' ')[0]),
      sales_growth_pct: pct(sv),
      revenue_30d_rub: num(txt(C.revenue).split(' ')[0]),
      gross_margin_pct: num(txt(C.gm)),
      view_to_cart_pct: num(txt(C.vtc)),
      return_rate_pct: num(txt(C.ret)),
      reviews: num(txt(C.reviews)),
      rating: num(txt(C.rating)),
      launch_date: (la.match(/\d{4}-\d\d-\d\d/) || [null])[0],
      weight_g: num(txt(C.weight)),
      seller_type: txt(C.seller).startsWith('Cross') ? 'cross_border' : (txt(C.seller) ? 'local' : null),
      fulfillment: txt(C.ff) || null
    };
  }).filter(r => r.sku);
};

(color => {
  const found = [...document.querySelectorAll('.result')].filter(r => r.querySelector('.result__a'));
  if (!found.length) return;
  const add = (tag, text, css) => { const e = document.createElement(tag); e.textContent = text; e.style.cssText = css; return e; };
  const page = add('div', '', 'padding:16px;white-space:pre-wrap;overflow-wrap:anywhere');
  found.forEach((r, n) => {
    const a = r.querySelector('.result__a');
    const link = add('a', '[' + (n + 1) + '] ' + a.textContent.trim(), 'color:#fff');
    link.href = a.href;
    page.append(link, add('div', ' :  ' + (r.querySelector('.result__url')?.textContent.trim() || '') + '\n :  ' + (r.querySelector('.result__snippet')?.textContent.trim() || '') + '\n', ''));
  });
  document.head.querySelectorAll('style,link[rel=stylesheet]').forEach(e => e.remove());
  document.body.replaceChildren(page);
  document.body.style.cssText = 'margin:0;background:#0c1014;font:14px monospace;color:' + color;
})

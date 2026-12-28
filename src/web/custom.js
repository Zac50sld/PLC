(async () => {
  const root = document.documentElement;
  const E = (t, p = {}, ...k) => { const e = Object.assign(document.createElement(t), p); e.append(...k); return e; };
  const B = (text, fn) => E('button', { className: 'btn', textContent: text, onclick: fn });
  const vacio = () => ({ vars: {}, iconos: {}, altos: {}, cerradas: {}, css: '', html: '', js: '' });
  const safe = new URLSearchParams(location.search).has('seguro');
  let cfg = vacio();
  try { Object.assign(cfg, await (await fetch('/api/config')).json()); } catch (e) { console.warn(e); }
  const css = E('style'), mine = E('div', { id: 'mi-html' });
  document.head.append(css);
  document.querySelector('main').prepend(mine);
  let timer;
  const save = () => { clearTimeout(timer); timer = setTimeout(async () => {
    const r = await fetch('/api/config', { method: 'POST', body: JSON.stringify(cfg) }).catch(() => null);
    if (!r || !r.ok) alert('No se pudo guardar la personalización');
  }, 400); };
  const apply = () => {
    root.removeAttribute('style');
    for (const [k, v] of Object.entries(cfg.vars)) root.style.setProperty(k, v);
    css.textContent = safe ? '' : cfg.css;
    mine.innerHTML = safe ? '' : cfg.html;
    document.querySelectorAll('.card').forEach(paintCard);
  };

  // Tarjetas plegables y redimensionables del panel derecho
  const paintCard = (c) => {
    const k = c.dataset.key;
    c.firstChild.textContent = (cfg.iconos[k] ?? icon(k)) + ' ' + k;
    c.classList.toggle('cerrada', !!cfg.cerradas[k]);
    c.lastChild.style.height = cfg.altos[k] || '';
  };
  const icon = (k) => ({ 'Sim': '▶️', 'Ent': '🔘', 'Sal': '💡', 'Enl': '🔗', 'Tem': '⏱️', 'Mem': '🧠' }[k.slice(0, 3)] || '🧩');
  const panel = document.querySelector('#live');
  const cards = () => panel.querySelectorAll(':scope > h2').forEach((h) => {
    const body = E('div');
    while (h.nextSibling && h.nextSibling.nodeName !== 'H2' && !h.nextSibling.classList?.contains('card')) body.append(h.nextSibling);
    const c = E('section', { className: 'card' });
    const k = c.dataset.key = h.textContent;
    h.replaceWith(c); c.append(h, body);
    h.onclick = () => { cfg.cerradas[k] = !cfg.cerradas[k]; paintCard(c); save(); };
    body.onpointerup = () => { if (body.style.height && body.style.height !== cfg.altos[k]) { cfg.altos[k] = body.style.height; save(); } };
    paintCard(c);
  });
  new MutationObserver(cards).observe(panel, { childList: true });
  cards();

  // Bordes arrastrables para el ancho de las columnas
  [['--nav-w', (x) => x, 'left'], ['--live-w', (x) => innerWidth - x, 'right']].forEach(([v, width, side]) => {
    const g = E('div', { className: 'grip' });
    const place = () => { g.style[side] = `calc(var(${v}) - 3px)`; };
    place(); document.body.append(g);
    g.onpointerdown = (e) => {
      g.setPointerCapture(e.pointerId);
      g.onpointermove = (m) => { cfg.vars[v] = Math.max(160, Math.min(700, width(m.clientX))) + 'px'; root.style.setProperty(v, cfg.vars[v]); };
      g.onpointerup = () => { g.onpointermove = null; save(); };
    };
  });

  // API para el código propio
  const api = {
    estado: async () => (await fetch('/api/state')).json(),
    poner: (a, v) => fetch('/api/set?' + new URLSearchParams({ a, v: v ? 1 : 0 }), { method: 'POST' }),
    cada: (ms, fn) => setInterval(async () => fn(await api.estado()), ms),
    caja: mine,
  };
  const run = () => { if (safe || !cfg.js) return; try { new Function('api', cfg.js)(api); } catch (e) { alert('Error en tu JS: ' + e.message); } };

  // Ventana de personalización
  const studio = E('div', { id: 'studio', hidden: true });
  const body = E('div');
  const set = (k, v) => { cfg.vars[k] = v; root.style.setProperty(k, v); save(); };
  const current = (k) => getComputedStyle(root).getPropertyValue(k).trim();
  const simple = () => {
    body.replaceChildren();
    const colors = { '--bg': 'Fondo', '--side': 'Paneles laterales', '--card': 'Tarjetas', '--fg': 'Letras', '--muted': 'Letras suaves', '--accent': 'Color principal', '--line': 'Bordes', '--wire': 'Cables', '--on': 'Energía' };
    for (const [k, n] of Object.entries(colors)) body.append(E('label', {}, n, E('input', { type: 'color', value: current(k), oninput: (e) => set(k, e.target.value) })));
    const sizes = [['--nav-w', 'Menú', 160, 500, 'px', 250], ['--live-w', 'Panel de simulación', 260, 700, 'px', 390], ['--zoom', 'Zoom del ladder', 0.5, 2, '', 1], ['--font-size', 'Tamaño de letra', 11, 22, 'px', 14], ['--radius', 'Redondeo', 0, 24, 'px', 10]];
    for (const [k, n, min, max, u, d] of sizes) body.append(E('label', {}, n, E('input', { type: 'range', min, max, step: u ? 1 : 0.1, value: parseFloat(current(k)) || d, oninput: (e) => set(k, e.target.value + u) })));
    const font = E('select', { onchange: (e) => set('--font', e.target.value) });
    ["'Inter','Segoe UI',system-ui,sans-serif", 'Georgia,serif', 'ui-monospace,Consolas,monospace', 'Verdana,sans-serif'].forEach((f) => font.append(E('option', { value: f, textContent: f.split(',')[0].replaceAll("'", '') })));
    font.value = current('--font');
    body.append(E('label', {}, 'Tipografía', font), E('b', { textContent: 'Iconos (escribí un emoji)' }));
    document.querySelectorAll('.card').forEach((c) => {
      const k = c.dataset.key;
      body.append(E('label', {}, k, E('input', { size: 4, value: cfg.iconos[k] ?? icon(k), oninput: (e) => { cfg.iconos[k] = e.target.value; paintCard(c); save(); } })));
    });
  };
  const advanced = () => {
    let lang = 'css';
    const area = E('textarea', { spellcheck: false });
    const show = (l) => { lang = l; area.value = cfg[l]; area.placeholder = { css: '.card { border-color: hotpink; }', html: '<h2>Mi tablero</h2>\n<p id="luz"></p>', js: "api.cada(500, s => api.caja.querySelector('#luz').textContent = 'Scans: ' + s.scans);" }[l]; };
    area.oninput = () => { cfg[lang] = area.value; };
    const go = () => { save(); if (lang === 'js') setTimeout(() => location.reload(), 700); else apply(); };
    area.onkeydown = (e) => {
      if (e.key === 'Tab') { e.preventDefault(); area.setRangeText('  ', area.selectionStart, area.selectionEnd, 'end'); cfg[lang] = area.value; }
      if (e.key === 'Enter' && e.ctrlKey) go();
    };
    body.replaceChildren(E('div', { className: 'bar' }, B('CSS', () => show('css')), B('HTML', () => show('html')), B('JS', () => show('js')), B('▶ Aplicar (Ctrl+Enter)', go)), area,
      E('div', { className: 'small', textContent: 'JS: api.estado(), api.poner("%I0.0", 1), api.cada(ms, fn), api.caja. Si algo se rompe, abrí la página con ?seguro al final de la dirección.' }));
    show('css');
  };
  const exportar = () => { const a = E('a', { download: 'mi-tema-plc.json', href: URL.createObjectURL(new Blob([JSON.stringify(cfg, null, 2)], { type: 'application/json' })) }); a.click(); };
  const file = E('input', { type: 'file', accept: '.json', hidden: true, onchange: async () => {
    try {
      const n = Object.assign(vacio(), JSON.parse(await file.files[0].text()));
      if ((n.js || n.html) && !confirm('Este tema trae código que puede controlar el simulador y modificar tu proyecto. ¿Confiás en quien te lo pasó? Cancelar importa solo la apariencia.')) n.js = n.html = '';
      cfg = n; save(); setTimeout(() => location.reload(), 700);
    } catch (e) { alert('Ese archivo no es un tema válido'); }
  } });
  studio.append(E('div', { className: 'bar' }, B('🎨 Simple', simple), B('🐧 Programación', advanced), B('⬇ Exportar', exportar), B('⬆ Importar', () => file.click()),
    B('↺ Restaurar', () => { if (confirm('¿Borrar toda tu personalización?')) { cfg = vacio(); save(); setTimeout(() => location.reload(), 700); } })), body, file);
  const gear = B('⚙️ Personalizar', () => { studio.hidden = !studio.hidden; if (!studio.hidden) simple(); });
  gear.id = 'gear';
  document.body.append(studio, gear);
  apply();
  run();
})();

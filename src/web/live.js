(() => {
  const $ = (s, r = document) => r.querySelector(s);
  const el = (t, props = {}, ...kids) => {
    const e = document.createElement(t);
    Object.assign(e, props);
    kids.forEach((k) => e.append(k));
    return e;
  };
  const post = (path, params = {}) =>
    fetch(path + '?' + new URLSearchParams(params), { method: 'POST' }).catch(() => {});
  const panel = $('#live');
  let info = null;
  let ui = null;
  const latched = {};

  // --- edición ---------------------------------------------------------------------
  const PALETTE = [
    ['NormalContact', 'Contacto normalmente abierto  \u2524 \u251c', 'addr'],
    ['NegatedContact', 'Contacto normalmente cerrado  \u2524/\u251c', 'addr'],
    ['RisingEdge', 'Flanco de subida', 'addr'],
    ['FallingEdge', 'Flanco de bajada', 'addr'],
    ['Coil', 'Bobina  ( )', 'addr'],
    ['NegatedCoil', 'Bobina negada  (/)', 'addr'],
    ['SetCoil', 'Bobina Set  (S)', 'addr'],
    ['ResetCoil', 'Bobina Reset  (R)', 'addr'],
    ['Comparison', 'Comparación  [ %MW0 > 5 ]', 'expr'],
    ['Operation', 'Operación  [ %MW0 := 5 ]', 'expr'],
    ['Timer', 'Temporizador  %TM  (2\u00d72)', 'blk'],
    ['Counter', 'Contador  %C  (2\u00d74)', 'blk'],
    ['Drum', 'Tambor  %DR  (2\u00d72)', 'blk'],
    ['Line', 'Cable horizontal', 'none'],
  ];
  const BLK_PREFIX = { Timer: '%TM', Counter: '%C', Drum: '%DR' };
  const BASE_LABEL = { OneMilliSecond: '1 ms', TenMilliSeconds: '10 ms', OneHundredMilliSeconds: '100 ms', OneSecond: '1 s', OneMinute: '1 min' };
  const SIZE = { Timer: [2, 2], Counter: [2, 4], Drum: [2, 2], Comparison: [2, 1], Operation: [2, 1] };
  const COLS = 11, CW = 96, CH = 64, PL = 24, PT = 12;
  const ed = { on: false, tool: 'select', desc: '', expr: '', sel: null };
  try { Object.assign(ed, JSON.parse(sessionStorage.getItem('smbpEd') || '{}')); } catch (e) { /* sin almacenamiento */ }
  const saveEd = () => {
    try { sessionStorage.setItem('smbpEd', JSON.stringify(ed)); } catch (e) { /* sin almacenamiento */ }
  };
  const rungSvgs = [];

  // --- coloreado de los rungs según la energía de cada nodo ---------------------
  const WIDE = { Timer: 2, Counter: 2, Drum: 2, Comparison: 2, Operation: 2 };
  const ACTIONS = new Set(['Coil', 'SetCoil', 'ResetCoil', 'NegatedCoil', 'Operation']);
  const rungs = [];
  document.querySelectorAll('article.rung').forEach((a) => {
    const m = /^pou-(\d+)-rung-(\d+)$/.exec(a.id);
    if (!m) return;
    const svgEl = a.querySelector('svg.rung-svg');
    if (svgEl) rungSvgs.push({ pi: +m[1], ri: +m[2], svg: svgEl });
    const list = [];
    a.querySelectorAll('g.el-g').forEach((g) => {
      const kind = g.dataset.kind, row = +g.dataset.row, col = +g.dataset.col;
      const w = WIDE[kind] || 1, oc = col + w - 1;
      const xL = 24 + col * 96, xR = 24 + (col + w) * 96;
      // El cuerpo (contacto, bobina, caja) se pinta si le llega energía y conduce.
      const body = ACTIONS.has(kind)
        ? (col > 0 ? row + ',' + (col - 1) : '*')
        : row + ',' + oc;
      list.push([g, body]);
      // Cada tramo de cable se pinta según el nodo al que pertenece.
      g.querySelectorAll('line.w').forEach((l) => {
        const x1 = +l.getAttribute('x1'), x2 = +l.getAttribute('x2');
        if (l.getAttribute('y1') !== l.getAttribute('y2')) return;
        const r = Math.round((+l.getAttribute('y1') - 44) / 64);
        let node = r + ',' + oc;
        if (Math.abs(x1 - xL) < 1 && Math.abs(x2 - xR) > 1) node = col > 0 ? r + ',' + (col - 1) : '*';
        list.push([l, node]);
      });
    });
    // Tramos verticales y puntos de unión: se ubican por su posición en la grilla.
    a.querySelectorAll('line.w').forEach((l) => {
      if (l.getAttribute('x1') === l.getAttribute('x2')) {
        const oc = Math.round((+l.getAttribute('x1') - 24) / 96) - 1;
        const r = Math.round((+l.getAttribute('y1') - 44) / 64);
        list.push([l, r + ',' + oc]);
      }
    });
    a.querySelectorAll('circle.dot').forEach((c) => {
      const oc = Math.round((+c.getAttribute('cx') - 24) / 96) - 1;
      const r = Math.round((+c.getAttribute('cy') - 44) / 64);
      list.push([c, r + ',' + oc]);
    });
    rungs.push([m[1] + '-' + m[2], list]);
  });

  function paint(st) {
    for (const [key, list] of rungs) {
      const on = new Set(st.rungs[key] || []);
      for (const [e, node] of list) {
        const v = node === '*' || (node !== null && on.has(node));
        if (e._on !== v) { e._on = v; e.classList.toggle('on', v); }
      }
    }
  }

  // --- panel ----------------------------------------------------------------------
  const label = (a, s) => {
    const d = el('div', {}, a);
    if (s) d.append(el('span', { className: 'sym', textContent: s }));
    return d;
  };

  const SVGNS = 'http://www.w3.org/2000/svg';
  const elAt = (pi, ri, row, col) =>
    ((info.layout || {})[pi + '-' + ri] || []).find((e) => {
      const [w, h] = SIZE[e[2]] || [1, 1];
      return row >= e[0] && row < e[0] + h && col >= e[1] && col < e[1] + w;
    });
  const rungLabel = (pi, ri) => 'POU ' + (info.pous[pi] || pi) + ' \u00b7 rung ' + ri;

  async function editCall(params) {
    ui.msg.textContent = '';
    try {
      const r = await fetch('/api/edit?' + new URLSearchParams(params), { method: 'POST' });
      const j = await r.json();
      if (!r.ok) { ui.msg.textContent = '\u26a0 ' + (j.error || 'error'); return false; }
      saveEd();
      location.reload();
      return true;
    } catch (e) {
      ui.msg.textContent = '\u26a0 sin conexi\u00f3n con el servidor';
      return false;
    }
  }

  async function saveCall(mode) {
    if (mode === 'overwrite' && !confirm('Se reemplaza el archivo original (la primera vez se crea una copia .bak). \u00bfSeguir?')) return;
    try {
      const r = await fetch('/api/save?mode=' + mode, { method: 'POST' });
      const j = await r.json();
      ui.msg.textContent = r.ok ? '\u2714 Guardado en: ' + j.path : '\u26a0 ' + (j.error || 'error');
    } catch (e) {
      ui.msg.textContent = '\u26a0 sin conexi\u00f3n con el servidor';
    }
  }

  function onCell(pi, ri, row, col) {
    const e = elAt(pi, ri, row, col);
    const base = { pou: pi, rung: ri, row, col };
    if (ed.tool === 'erase') {
      if (e) editCall({ op: 'delete', ...base }); else ui.msg.textContent = 'No hay nada para borrar ah\u00ed.';
      return;
    }
    if (ed.tool === 'vlink') { editCall({ op: 'vlink', ...base }); return; }
    if (ed.tool.startsWith('place:')) {
      const kind = ed.tool.slice(6);
      const need = (PALETTE.find((x) => x[0] === kind) || [])[2];
      const p = { op: 'place', ...base, kind };
      if (need === 'addr') p.desc = ed.desc;
      if (need === 'blk' && ed.desc.toUpperCase().startsWith(BLK_PREFIX[kind])) p.desc = ed.desc;
      if (need === 'expr') p.expr = ed.expr;
      editCall(p);
      return;
    }
    ed.sel = { pi, ri, row, col };
    saveEd();
    buildOverlay();
    showProps();
  }

  function clearOverlay() {
    document.querySelectorAll('g.ed').forEach((g) => g.remove());
    rungSvgs.forEach((r) => {
      if (r.vb0) { r.svg.setAttribute('viewBox', r.vb0); r.svg.setAttribute('height', r.h0); r.svg.setAttribute('width', r.w0); }
    });
  }

  function buildOverlay() {
    clearOverlay();
    document.body.classList.toggle('editing', ed.on);
    if (!ed.on) return;
    rungSvgs.forEach((r) => {
      const els = (info.layout || {})[r.pi + '-' + r.ri] || [];
      const rows = Math.max(1, ...els.map((e) => e[0] + (SIZE[e[2]] || [1, 1])[1])) + 1;
      const svg = r.svg;
      if (!r.vb0) { r.vb0 = svg.getAttribute('viewBox'); r.h0 = svg.getAttribute('height'); r.w0 = svg.getAttribute('width'); }
      const vb = r.vb0.split(' ').map(Number);
      const h = Math.max(vb[3], PT + 8 + rows * CH);
      const w = Math.max(vb[2], 2 * PL + COLS * CW);
      svg.setAttribute('viewBox', '0 0 ' + w + ' ' + h);
      svg.setAttribute('height', h);
      svg.setAttribute('width', w);
      const g = document.createElementNS(SVGNS, 'g');
      g.setAttribute('class', 'ed');
      for (let row = 0; row < rows; row++) {
        for (let col = 0; col < COLS; col++) {
          const rc = document.createElementNS(SVGNS, 'rect');
          rc.setAttribute('x', PL + col * CW);
          rc.setAttribute('y', PT + row * CH);
          rc.setAttribute('width', CW);
          rc.setAttribute('height', CH);
          const sel = ed.sel && ed.sel.pi === r.pi && ed.sel.ri === r.ri && ed.sel.row === row && ed.sel.col === col;
          rc.setAttribute('class', 'cell' + (sel ? ' sel' : ''));
          rc.addEventListener('click', () => onCell(r.pi, r.ri, row, col));
          g.append(rc);
        }
      }
      svg.append(g);
    });
  }

  function blockForm(box, e) {
    const kind = e[2], addr = e[3], fb = info.fb || {};
    const cfgMsg = (t) => box.append(el('div', { className: 'small', textContent: t }));
    if (kind === 'Timer' || kind === 'Counter') {
      const c = ((kind === 'Timer' ? fb.tm : fb.ct) || []).find((x) => x.a === addr);
      if (!c) { cfgMsg(addr + ' no tiene configuraci\u00f3n en el proyecto.'); return; }
      const pre = el('input', { type: 'number', min: 0, max: kind === 'Timer' ? 9999 : 65535, value: c.preset });
      box.append(el('h2', { textContent: 'Configuraci\u00f3n de ' + addr }), el('div', {}, el('label', {}, 'Preset ', pre)));
      const p = { op: 'blockcfg', addr };
      let ty, bs;
      if (kind === 'Timer') {
        ty = el('select');
        ['TON', 'TOF', 'TP'].forEach((v) => ty.append(el('option', { value: v, textContent: v, selected: v === c.type })));
        const bases = (fb.bases || []).slice();
        if (c.base && !bases.includes(c.base)) bases.push(c.base);
        bs = el('select');
        bases.forEach((v) => bs.append(el('option', { value: v, textContent: BASE_LABEL[v] || v, selected: v === c.base })));
        box.append(el('div', {}, el('label', {}, 'Tipo ', ty), ' ', el('label', {}, 'Base ', bs)));
      }
      const ok = el('button', { className: 'btn', textContent: 'Guardar configuraci\u00f3n' });
      ok.onclick = () => editCall({ ...p, preset: pre.value, ...(ty ? { type: ty.value, base: bs.value } : {}) });
      box.append(el('div', { className: 'bar' }, ok));
      return;
    }
    const c = (fb.dr || []).find((x) => x.a === addr);
    if (!c) { cfgMsg(addr + ' no tiene configuraci\u00f3n en el proyecto.'); return; }
    const n = el('input', { type: 'number', min: 1, max: 16, value: c.steps || 2 });
    const okn = el('button', { className: 'btn', textContent: 'Cambiar pasos' });
    okn.onclick = () => editCall({ op: 'drumcfg', addr, steps: n.value });
    box.append(el('h2', { textContent: 'Tambor ' + addr }), el('div', { className: 'bar' }, el('label', {}, 'Pasos ', n), okn));
    const nextBit = c.bits.reduce((m, b) => Math.max(m, b.i + 1), 0);
    const rows = c.bits.slice();
    if (nextBit <= 15) rows.push({ i: nextBit, out: '', steps: [] });
    const tbl = el('table');
    const head = el('tr', {}, el('th', { textContent: 'Salida' }));
    for (let s = 0; s < (c.steps || 2); s++) head.append(el('th', { textContent: s }));
    tbl.append(head);
    rows.forEach((b) => {
      const out = el('input', { type: 'text', value: b.out, placeholder: '%M10', size: 7 });
      out.onchange = () => editCall({ op: 'drumcfg', addr, bit: b.i, out: out.value.trim() });
      const tr = el('tr', {}, el('td', {}, out));
      for (let s = 0; s < (c.steps || 2); s++) {
        const st = b.steps[s] || 0;
        const cb = el('input', { type: 'checkbox', checked: st === 1, disabled: st === 2 });
        cb.onchange = () => editCall({ op: 'drumcfg', addr, bit: b.i, step: s, on: cb.checked ? 1 : 0 });
        tr.append(el('td', {}, cb));
      }
      tbl.append(tr);
    });
    box.append(tbl, el('div', { className: 'small', textContent: 'La \u00faltima fila es una salida nueva: escrib\u00ed su bit (%Q o %M) y marc\u00e1 en qu\u00e9 pasos se activa.' }));
  }

  function showProps() {
    const box = ui.props;
    box.replaceChildren();
    if (!ed.sel) {
      box.append(el('div', { className: 'small', textContent: 'Con \u00abSeleccionar\u00bb, toc\u00e1 una celda del ladder para ver y cambiar sus datos.' }));
      return;
    }
    const { pi, ri, row, col } = ed.sel;
    const e = elAt(pi, ri, row, col);
    box.append(el('div', { className: 'small', textContent: rungLabel(pi, ri) + ' \u00b7 celda (fila ' + row + ', col ' + col + ')' }));
    if (e) {
      const kind = e[2];
      const pal = PALETTE.find((x) => x[0] === kind);
      box.append(el('div', {}, el('b', { textContent: kind })));
      const d = el('input', { type: 'text', value: e[3], placeholder: 'direcci\u00f3n' });
      const x = el('input', { type: 'text', value: e[4], placeholder: 'expresi\u00f3n' });
      if (pal && pal[2] === 'addr') box.append(el('label', {}, 'Direcci\u00f3n ', d));
      if (pal && pal[2] === 'expr') box.append(el('label', {}, 'Expresi\u00f3n ', x));
      const l = el('input', { type: 'checkbox', checked: !!e[5] });
      const rr = el('input', { type: 'checkbox', checked: !!e[6] });
      box.append(el('div', {}, el('label', {}, l, ' recibe por la izquierda  '), el('label', {}, rr, ' sale por la derecha')));
      const apply = el('button', { className: 'btn', textContent: 'Aplicar' });
      apply.onclick = () => {
        const p = { op: 'set', pou: pi, rung: ri, row: e[0], col: e[1], left: l.checked ? 1 : 0, right: rr.checked ? 1 : 0 };
        if (pal && pal[2] === 'addr') p.desc = d.value;
        if (pal && pal[2] === 'expr') p.expr = x.value;
        editCall(p);
      };
      const del = el('button', { className: 'btn', textContent: 'Borrar elemento' });
      del.onclick = () => editCall({ op: 'delete', pou: pi, rung: ri, row: e[0], col: e[1] });
      box.append(el('div', { className: 'bar' }, apply, del));
      if (BLK_PREFIX[kind]) blockForm(box, e);
    } else {
      box.append(el('div', { className: 'small', textContent: 'Celda vac\u00eda.' }));
    }
    const delr = el('button', { className: 'btn', textContent: 'Borrar este rung' });
    delr.onclick = () => { if (confirm('\u00bfBorrar el rung completo?')) editCall({ op: 'delrung', pou: pi, rung: ri }); };
    const addr = el('button', { className: 'btn', textContent: '+ Rung al final del POU' });
    addr.onclick = () => editCall({ op: 'addrung', pou: pi });
    box.append(el('div', { className: 'bar' }, addr, delr));
  }

  function buildEditor() {
    ui.msg = el('div', { className: 'small msg' });
    ui.dirty = el('span', { className: 'small dirty' });
    const tog = el('button', { className: 'btn' + (ed.on ? ' active' : ''), textContent: '\u270e Modo edici\u00f3n' });
    tog.onclick = () => { ed.on = !ed.on; saveEd(); build(); buildOverlay(); if (ed.on) showProps(); };
    panel.append(el('div', { className: 'bar', style: 'margin-top:8px' }, tog, ui.dirty));
    if (!ed.on) return;
    const toolBtn = (id, text) => {
      const b = el('button', { className: 'btn' + (ed.tool === id ? ' active' : ''), textContent: text });
      b.onclick = () => { ed.tool = id; saveEd(); build(); buildOverlay(); showProps(); };
      return b;
    };
    panel.append(ui.msg,
      el('h2', { textContent: 'Herramientas' }),
      el('div', { className: 'bar' }, toolBtn('select', 'Seleccionar'), toolBtn('vlink', 'Conector vertical \u2195'), toolBtn('erase', 'Borrar')),
      el('div', { className: 'small', textContent: 'Conector vertical: toc\u00e1 una celda para unirla con la de abajo (o separarla si ya est\u00e1 unida). As\u00ed se arman los paralelos.' }),
      el('h2', { textContent: 'Bloques' }));
    const list = el('div', { className: 'palette' });
    PALETTE.forEach(([kind, text]) => list.append(toolBtn('place:' + kind, text)));
    panel.append(list);
    const d = el('input', { type: 'text', value: ed.desc, placeholder: '%I0.0, %Q0.1, %M5...' });
    d.oninput = () => { ed.desc = d.value; saveEd(); };
    const x = el('input', { type: 'text', value: ed.expr, placeholder: '%MW0 > 5' });
    x.oninput = () => { ed.expr = x.value; saveEd(); };
    panel.append(
      el('div', {}, el('label', {}, 'Direcci\u00f3n para contactos, bobinas y bloques (en TM, C y DR, vac\u00edo = la siguiente libre) ', d)),
      el('div', {}, el('label', {}, 'Expresi\u00f3n para comparaciones y operaciones ', x)),
      el('div', { className: 'small', textContent: 'Eleg\u00ed un bloque y toc\u00e1 una celda del ladder para colocarlo (si ya hab\u00eda un cable, lo reemplaza).' }),
      el('h2', { textContent: 'Elemento seleccionado' }));
    ui.props = el('div');
    panel.append(ui.props);
    const undo = el('button', { className: 'btn', textContent: '\u21b6 Deshacer' });
    undo.onclick = () => editCall({ op: 'undo' });
    const copy = el('button', { className: 'btn', textContent: 'Guardar copia' });
    copy.onclick = () => saveCall('copy');
    const over = el('button', { className: 'btn', textContent: 'Guardar sobre el original' });
    over.onclick = () => saveCall('overwrite');
    panel.append(el('h2', { textContent: 'Archivo' }), el('div', { className: 'bar' }, undo, copy, over),
      el('div', { className: 'small', textContent: 'La copia se guarda junto al original como nombre_editado.smbp. Las instrucciones IL del rung no se recalculan: abr\u00ed el resultado en Machine Expert Basic para comprobarlo.' }));
    showProps();
  }

  function build() {
    panel.innerHTML = '';
    ui = { inLeds: [], outLeds: [], inRows: [], ainVals: [], aoutVals: [], linksKey: '' };

    ui.play = el('button', { className: 'btn', textContent: '⏸ Pausar' });
    ui.play.onclick = () => post('/api/ctl', { cmd: ui.paused ? 'play' : 'pause' });
    const reset = el('button', { className: 'btn', textContent: '↺ Reiniciar' });
    reset.onclick = () => post('/api/ctl', { cmd: 'reset' });
    const speed = el('select');
    [1, 5, 20, 100].forEach((v) => speed.append(el('option', { value: v, textContent: 'x' + v })));
    speed.onchange = () => post('/api/ctl', { cmd: 'speed', v: speed.value });
    ui.speed = speed;
    ui.time = el('div', { className: 'small' });
    panel.append(el('h2', { textContent: 'Simulación en vivo' }),
      el('div', { className: 'bar' }, ui.play, reset, speed), ui.time);
    if (info.edit) buildEditor();

    // Entradas
    const tin = el('table');
    tin.append(el('tr', {}, el('th', { textContent: '' }), el('th', { textContent: 'Entrada' }),
      el('th', { textContent: 'Pulso' }), el('th', { textContent: 'Fijo' })));
    info.inputs.forEach((p, i) => {
      const led = el('span', { className: 'led' });
      const btn = el('button', { className: 'btn', textContent: 'Pulsar' });
      const chk = el('input', { type: 'checkbox' });
      const set = (v) => post('/api/set', { a: p.a, v: v ? 1 : 0 });
      btn.addEventListener('pointerdown', (e) => {
        e.preventDefault();
        if (btn.setPointerCapture) btn.setPointerCapture(e.pointerId);
        btn.classList.add('down');
        if (!latched[p.a]) set(1);
      });
      const up = () => {
        btn.classList.remove('down');
        if (!latched[p.a]) set(0);
      };
      btn.addEventListener('pointerup', up);
      btn.addEventListener('pointercancel', up);
      chk.addEventListener('change', () => { latched[p.a] = chk.checked; set(chk.checked); });
      ui.inLeds.push(led);
      tin.append(el('tr', {}, el('td', {}, led), el('td', { title: p.c }, label(p.a, p.s)),
        el('td', {}, btn), el('td', {}, chk)));
    });
    panel.append(el('h2', { textContent: 'Entradas' }), tin,
      el('div', { className: 'small', textContent: 'Pulsar: dura mientras lo mantengas apretado. Fijo: queda activada hasta que lo destildes.' }));

    // Entradas y salidas analógicas
    if ((info.ain || []).length) {
      const ta = el('table');
      info.ain.forEach((p) => {
        const num = el('span', { className: 'small', textContent: String(p.min) });
        const lo = p.min, hi = p.max;
        const sl = el('input', { type: 'range', min: lo, max: hi, step: hi - lo > 2000 ? 10 : 1, value: lo });
        sl.oninput = () => post('/api/analog', { a: p.a, v: sl.value });
        ui.ainVals.push(num);
        ta.append(el('tr', {}, el('td', {}, label(p.a, p.s)), el('td', {}, sl), el('td', {}, num)));
      });
      panel.append(el('h2', { textContent: 'Entradas analógicas' }), ta,
        el('div', { className: 'small', textContent: 'Valor crudo dentro del rango configurado en el .smbp (si no está, 0 a 10000).' }));
    }
    if ((info.aout || []).length) {
      const tq = el('table');
      info.aout.forEach((p) => {
        const num = el('span', { textContent: '0' });
        ui.aoutVals.push(num);
        tq.append(el('tr', {}, el('td', {}, label(p.a, p.s)), el('td', {}, num), el('td', { className: 'small', textContent: p.min + ' a ' + p.max })));
      });
      panel.append(el('h2', { textContent: 'Salidas analógicas' }), tq);
    }

    // Salidas
    const tout = el('table');
    info.outputs.forEach((p) => {
      const led = el('span', { className: 'led' });
      ui.outLeds.push(led);
      tout.append(el('tr', {}, el('td', {}, led), el('td', { title: p.c }, label(p.a, p.s))));
    });
    panel.append(el('h2', { textContent: 'Salidas' }), tout);

    // Enlaces salida -> entrada
    const so = el('select'), si = el('select');
    info.outputs.forEach((p) => so.append(el('option', { value: p.a, textContent: p.a + (p.s ? ' · ' + p.s : '') })));
    info.inputs.forEach((p) => si.append(el('option', { value: p.a, textContent: p.a + (p.s ? ' · ' + p.s : '') })));
    const add = el('button', { className: 'btn', textContent: 'Conectar' });
    add.onclick = () => post('/api/link', { out: so.value, in: si.value });
    ui.links = el('div');
    panel.append(el('h2', { textContent: 'Enlaces salida → entrada' }),
      el('div', { className: 'bar' }, so, el('span', { textContent: '→' }), si, add), ui.links,
      el('div', { className: 'small', textContent: 'La entrada se activa cuando la salida está en 1 (con un scan de retraso, como en un cableado real).' }));

    ui.timers = el('div');
    ui.mem = el('div');
    ui.errors = el('div', { className: 'small' });
    panel.append(el('h2', { textContent: 'Temporizadores y contadores' }), ui.timers,
      el('h2', { textContent: 'Memoria (bits en 1 y palabras ≠ 0)' }), ui.mem,
      el('h2', { textContent: 'Avisos del simulador' }), ui.errors);
  }

  function render(st) {
    if (info.edit && st.rev !== info.rev) { location.reload(); return; }
    if (ui.dirty) ui.dirty.textContent = st.dirty ? '\u25cf cambios sin guardar' : '';
    ui.paused = st.paused;
    ui.play.textContent = st.paused ? '▶ Seguir' : '⏸ Pausar';
    ui.speed.value = String(st.speed);
    ui.time.textContent = 't = ' + (st.t / 1000).toFixed(2) + ' s · ' + st.scans + ' scans';
    st.in.forEach((v, i) => {
      ui.inLeds[i].classList.toggle('on', !!v[2]);
      ui.inLeds[i].title = v[0] ? 'forzada a mano' : v[1] ? 'por enlace' : '';
    });
    st.out.forEach((v, i) => ui.outLeds[i].classList.toggle('on', !!v));
    (st.ain || []).forEach((v, i) => { if (ui.ainVals[i]) ui.ainVals[i].textContent = String(v); });
    (st.aout || []).forEach((v, i) => { if (ui.aoutVals[i]) ui.aoutVals[i].textContent = String(v); });
    const key = JSON.stringify(st.links);
    if (key !== ui.linksKey) {
      ui.linksKey = key;
      ui.links.innerHTML = '';
      st.links.forEach(([o, i]) => {
        const x = el('button', { className: 'btn', textContent: '✕' });
        x.onclick = () => post('/api/unlink', { out: o, in: i });
        ui.links.append(el('div', { className: 'link' }, el('span', { textContent: o + ' → ' + i }), x));
      });
    }
    const tt = el('table');
    st.tm.forEach(([a, v, p, q]) => tt.append(el('tr', {}, el('td', { textContent: a }),
      el('td', { textContent: 'V=' + v + ' / P=' + p }), el('td', {}, el('span', { className: 'led' + (q ? ' on' : '') })))));
    st.ct.forEach(([a, v, p, d]) => tt.append(el('tr', {}, el('td', { textContent: a }),
      el('td', { textContent: 'V=' + v + ' / P=' + p }), el('td', {}, el('span', { className: 'led' + (d ? ' on' : '') })))));
    ui.timers.replaceChildren(tt);
    const mt = el('table');
    st.mem.forEach(([k, v]) => {
      const s = info.symbols[k.split(':')[0]];
      mt.append(el('tr', {}, el('td', {}, label(k, s)), el('td', { textContent: String(v) })));
    });
    ui.mem.replaceChildren(mt);
    ui.errors.textContent = st.errors.length ? st.errors.join(' | ') : 'ninguno';
    paint(st);
  }

  async function poll() {
    try {
      const r = await fetch('/api/state', { cache: 'no-store' });
      render(await r.json());
    } catch (e) {
      if (ui) ui.time.textContent = 'sin conexión con el servidor';
    }
    setTimeout(poll, 120);
  }

  fetch('/api/info').then((r) => r.json()).then((i) => { info = i; build(); buildOverlay(); poll(); });
})();

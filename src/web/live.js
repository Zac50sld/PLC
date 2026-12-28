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
  const analogText = (value, p) => {
    if (!Number.isFinite(p.vmin) || !Number.isFinite(p.vmax) || p.max === p.min) return String(value);
    const volts = p.vmin + (value - p.min) * (p.vmax - p.vmin) / (p.max - p.min);
    return `${value} (${volts.toFixed(2)} V)`;
  };
  const panel = $('#live');
  let info = null;
  let ui = null;
  const latched = {};
  const pressing = {};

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
    ['Expr', 'Comparaci\u00f3n / Operaci\u00f3n  [ cmp | op ]', 'expr'],
    ['Timer', 'Temporizador (TM)', 'addr'],
    ['Counter', 'Contador (C)', 'addr'],
    ['Drum', 'Tambor (DR)', 'addr'],
  ];
  const COILS = new Set(['Coil', 'NegatedCoil', 'SetCoil', 'ResetCoil']);
  const EXPR_KINDS = new Set(['Comparison', 'Operation', 'Expr']);
  const SIZE = { Timer: [2, 2], Counter: [2, 4], Drum: [2, 2], Comparison: [2, 1], Operation: [2, 1], Expr: [2, 1] };
  const firstSvg = document.querySelector('svg.rung-svg');
  const COLS = 11;
  const CW = +(firstSvg?.dataset.cellW || 96);
  const CH = +(firstSvg?.dataset.cellH || 64);
  const PL = +(firstSvg?.dataset.padL || 24);
  const PT = +(firstSvg?.dataset.padT || 12);
  const CY = PT + CH / 2;
  const ed = { on: false, tool: 'select', sel: null };
  try { Object.assign(ed, JSON.parse(sessionStorage.getItem('smbpEd') || '{}')); } catch (e) { /* sin almacenamiento */ }
  if (ed.tool === 'vlink' || ed.tool === 'place:Line') ed.tool = 'wire';
  if (ed.tool === 'place:Comparison' || ed.tool === 'place:Operation') ed.tool = 'place:Expr';
  delete ed.desc;
  delete ed.expr;
  const saveEd = () => {
    try { sessionStorage.setItem('smbpEd', JSON.stringify(ed)); } catch (e) { /* sin almacenamiento */ }
  };
  const setFocusProp = (v) => {
    try {
      if (v) sessionStorage.setItem('smbpFocusProp', '1');
      else sessionStorage.removeItem('smbpFocusProp');
    } catch (e) { /* sin almacenamiento */ }
  };
  const consumeFocusProp = () => {
    try {
      const v = sessionStorage.getItem('smbpFocusProp') === '1';
      sessionStorage.removeItem('smbpFocusProp');
      return v;
    } catch (e) { return false; }
  };
  const normAddr = (raw) => {
    const t = String(raw || '').trim();
    if (!t) return '';
    const up = t.toUpperCase();
    return up.startsWith('%') ? up : '%' + up;
  };
  const showMsg = (text, isErr = false) => {
    if (!ui || !ui.msg) return;
    ui.msg.textContent = text;
    ui.msg.classList.toggle('err', !!isErr);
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
      const xL = PL + col * CW, xR = PL + (col + w) * CW;
      // El cuerpo (contacto, bobina, caja) se pinta si le llega energía y conduce.
      const body = ACTIONS.has(kind)
        ? (col > 0 ? row + ',' + (col - 1) : '*')
        : row + ',' + oc;
      list.push([g, body]);
      // Cada tramo de cable se pinta según el nodo al que pertenece.
      g.querySelectorAll('line.w').forEach((l) => {
        const x1 = +l.getAttribute('x1'), x2 = +l.getAttribute('x2');
        if (l.getAttribute('y1') !== l.getAttribute('y2')) return;
        const r = Math.round((+l.getAttribute('y1') - CY) / CH);
        let node = r + ',' + oc;
        if (Math.abs(x1 - xL) < 1 && Math.abs(x2 - xR) > 1) node = col > 0 ? r + ',' + (col - 1) : '*';
        list.push([l, node]);
      });
    });
    // Tramos verticales y puntos de unión: se ubican por su posición en la grilla.
    a.querySelectorAll('line.w').forEach((l) => {
      if (l.getAttribute('x1') === l.getAttribute('x2')) {
        const oc = Math.round((+l.getAttribute('x1') - PL) / CW) - 1;
        const r = Math.round((+l.getAttribute('y1') - CY) / CH);
        list.push([l, r + ',' + oc]);
      }
    });
    a.querySelectorAll('circle.dot').forEach((c) => {
      const oc = Math.round((+c.getAttribute('cx') - PL) / CW) - 1;
      const r = Math.round((+c.getAttribute('cy') - CY) / CH);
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
    showMsg('');
    try {
      const r = await fetch('/api/edit?' + new URLSearchParams(params), { method: 'POST' });
      const j = await r.json();
      if (!r.ok) { showMsg('\u26a0 ' + (j.error || 'error'), true); return false; }
      saveEd();
      location.reload();
      return true;
    } catch (e) {
      showMsg('\u26a0 sin conexi\u00f3n con el servidor', true);
      return false;
    }
  }

  document.addEventListener('keydown', (event) => {
    if (!info || !info.edit || !ed.on || !(event.ctrlKey || event.metaKey) || event.altKey) return;
    const target = event.target;
    if (target && (target.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(target.tagName))) return;
    const key = event.key.toLowerCase();
    const op = key === 'z' && event.shiftKey ? 'redo' : key === 'z' ? 'undo' : key === 'y' ? 'redo' : null;
    if (!op) return;
    event.preventDefault();
    editCall({ op });
  });

  async function saveCall(mode) {
    if (mode === 'overwrite' && !confirm('Se reemplaza el archivo original (la primera vez se crea una copia .bak). \u00bfSeguir?')) return;
    try {
      const r = await fetch('/api/save?mode=' + mode, { method: 'POST' });
      const j = await r.json();
      showMsg(r.ok ? '\u2714 Guardado en: ' + j.path : '\u26a0 ' + (j.error || 'error'), !r.ok);
    } catch (e) {
      showMsg('\u26a0 sin conexi\u00f3n con el servidor', true);
    }
  }

  function onCell(pi, ri, row, col) {
    const e = elAt(pi, ri, row, col);
    const base = { pou: pi, rung: ri, row, col };
    if (ed.tool === 'erase') {
      if (e) editCall({ op: 'delete', ...base }); else showMsg('No hay nada para borrar ah\u00ed.');
      return;
    }
    if (ed.tool === 'wire') {
      return;
    }
    if (ed.tool.startsWith('place:')) {
      const kind = ed.tool.slice(6);
      const w = (SIZE[kind] || [1, 1])[0];
      const targetCol = Math.min(col, COLS - w);
      ed.sel = { pi, ri, row, col: targetCol };
      ed.tool = 'select';
      setFocusProp(true);
      saveEd();
      editCall({ op: 'place', ...base, col: targetCol, kind });
      return;
    }
    ed.sel = { pi, ri, row, col };
    saveEd();
    buildOverlay();
    showProps();
  }

  let wireDrag = null;

  function cellFromEvent(svg, rows, event) {
    const rect = svg.getBoundingClientRect();
    const vb = svg.viewBox.baseVal;
    const x = (event.clientX - rect.left) * (vb.width / Math.max(1, rect.width));
    const y = (event.clientY - rect.top) * (vb.height / Math.max(1, rect.height));
    const col = Math.max(0, Math.min(COLS - 1, Math.floor((x - PL) / CW)));
    const row = Math.max(0, Math.min(rows - 1, Math.floor((y - PT) / CH)));
    return { row, col };
  }

  function addWireStep(drag, r1, c1, r2, c2) {
    let r = r1, c = c1;
    const pushH = (row, col, left, right) => {
      const key = row + ',' + col;
      const prev = drag.hMap.get(key) || { row, col, left: false, right: false };
      prev.left = prev.left || left;
      prev.right = prev.right || right;
      drag.hMap.set(key, prev);
    };
    const pushV = (row, col) => {
      const e = elAt(drag.pi, drag.ri, row, col);
      const oc = e ? e[1] + (SIZE[e[2]] || [1, 1])[0] - 1 : col;
      const key = row + ',' + oc;
      if (!drag.vMap.has(key)) drag.vMap.set(key, { row, col: oc });
    };
    while (r !== r2 || c !== c2) {
      const dr = r2 - r;
      const dc = c2 - c;
      if (Math.abs(dc) >= Math.abs(dr)) {
        const nc = c + Math.sign(dc);
        if (nc > c) {
          pushH(r, c, false, true);
          pushH(r, nc, true, false);
        } else {
          pushH(r, c, true, false);
          pushH(r, nc, false, true);
        }
        c = nc;
      } else {
        const nr = r + Math.sign(dr);
        pushV(Math.min(r, nr), c);
        r = nr;
      }
    }
  }

  function renderWirePreview(drag) {
    drag.preview.replaceChildren();
    drag.hMap.forEach(({ row, col }) => {
      const ln = document.createElementNS(SVGNS, 'line');
      ln.setAttribute('class', 'wire-preview');
      ln.setAttribute('x1', PL + col * CW);
      ln.setAttribute('y1', CY + row * CH);
      ln.setAttribute('x2', PL + (col + 1) * CW);
      ln.setAttribute('y2', CY + row * CH);
      drag.preview.append(ln);
    });
    drag.vMap.forEach(({ row, col }) => {
      const x = PL + (col + 1) * CW;
      const ln = document.createElementNS(SVGNS, 'line');
      ln.setAttribute('class', 'wire-preview');
      ln.setAttribute('x1', x);
      ln.setAttribute('y1', CY + row * CH);
      ln.setAttribute('x2', x);
      ln.setAttribute('y2', CY + (row + 1) * CH);
      drag.preview.append(ln);
      [row, row + 1].forEach((rr) => {
        const dot = document.createElementNS(SVGNS, 'circle');
        dot.setAttribute('class', 'wire-node');
        dot.setAttribute('cx', x);
        dot.setAttribute('cy', CY + rr * CH);
        dot.setAttribute('r', '4');
        drag.preview.append(dot);
      });
    });
  }

  function clearOverlay() {
    wireDrag = null;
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
      g.setAttribute('class', 'ed' + (ed.tool === 'wire' ? ' wiring' : ''));
      for (let row = 0; row < rows; row++) {
        for (let col = 0; col < COLS; col++) {
          const rc = document.createElementNS(SVGNS, 'rect');
          rc.setAttribute('x', PL + col * CW);
          rc.setAttribute('y', PT + row * CH);
          rc.setAttribute('width', CW);
          rc.setAttribute('height', CH);
          const sel = ed.sel && ed.sel.pi === r.pi && ed.sel.ri === r.ri && ed.sel.row === row && ed.sel.col === col;
          rc.setAttribute('class', 'cell' + (sel ? ' sel' : ''));
          if (ed.tool !== 'wire') {
            rc.addEventListener('click', () => onCell(r.pi, r.ri, row, col));
          }
          g.append(rc);
        }
      }
      if (ed.tool === 'wire') {
        const preview = document.createElementNS(SVGNS, 'g');
        g.append(preview);
        const startDrag = (event) => {
          if (event.button !== 0 && event.pointerType === 'mouse') return;
          event.preventDefault();
          const start = cellFromEvent(svg, rows, event);
          wireDrag = {
            pi: r.pi,
            ri: r.ri,
            rows,
            lastRow: start.row,
            lastCol: start.col,
            hMap: new Map(),
            vMap: new Map(),
            preview,
            pointerId: event.pointerId,
          };
          if (g.setPointerCapture) g.setPointerCapture(event.pointerId);
        };
        const moveDrag = (event) => {
          if (!wireDrag || wireDrag.pointerId !== event.pointerId) return;
          const cur = cellFromEvent(svg, rows, event);
          if (cur.row !== wireDrag.lastRow || cur.col !== wireDrag.lastCol) {
            addWireStep(wireDrag, wireDrag.lastRow, wireDrag.lastCol, cur.row, cur.col);
            wireDrag.lastRow = cur.row;
            wireDrag.lastCol = cur.col;
            renderWirePreview(wireDrag);
          }
        };
        const endDrag = (event) => {
          if (!wireDrag || wireDrag.pointerId !== event.pointerId) return;
          const drag = wireDrag;
          wireDrag = null;
          const segs = [];
          drag.hMap.forEach(({ row, col, left, right }) => segs.push(`h:${row}:${col}:${left ? 1 : 0}:${right ? 1 : 0}`));
          drag.vMap.forEach(({ row, col }) => segs.push(`v:${row}:${col}`));
          drag.preview.replaceChildren();
          if (segs.length) {
            editCall({ op: 'wire', pou: drag.pi, rung: drag.ri, segs: segs.join(';') });
          } else {
            showMsg('Manten\u00e9 pulsado y arrastr\u00e1: hacia el costado para cable horizontal, hacia abajo/arriba para vertical.');
          }
        };
        g.addEventListener('pointerdown', startDrag);
        g.addEventListener('pointermove', moveDrag);
        g.addEventListener('pointerup', endDrag);
        g.addEventListener('pointercancel', endDrag);
      }
      svg.append(g);
    });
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
      const isExpr = EXPR_KINDS.has(kind);
      const needAddr = pal && pal[2] === 'addr';
      const isCoil = COILS.has(kind);
      const displayKind = kind === 'Operation' ? 'Operaci\u00f3n (final del rung)' : kind === 'Comparison' ? 'Comparaci\u00f3n' : kind;
      box.append(el('div', {}, el('b', { textContent: displayKind })));
      const d = el('input', {
        type: 'text',
        value: e[3],
        placeholder: kind === 'Timer' ? '%TM0' : kind === 'Counter' ? '%C0' : kind === 'Drum' ? '%DR0' : isCoil ? '%Q0.0, %M0...' : '%I0.0, %Q0.0, %M0...',
      });
      const x = el('input', { type: 'text', value: e[4], placeholder: kind === 'Operation' ? '%MW0 := 5  (o INC %MW0)' : '%MW0 > 5' });
      const l = el('input', { type: 'checkbox', checked: !!e[5] });
      const rr = el('input', { type: 'checkbox', checked: !!e[6] });
      const submitProps = () => {
        const p = { op: 'set', pou: pi, rung: ri, row: e[0], col: e[1], left: l.checked ? 1 : 0, right: rr.checked ? 1 : 0 };
        if (needAddr) {
          const norm = normAddr(d.value);
          d.value = norm;
          if (isCoil && norm.startsWith('%I')) {
            showMsg('\u26a0 Una bobina no puede usar una entrada (' + norm + '). Us\u00e1 %Q, %M o %MW0:X0.', true);
            d.focus();
            return;
          }
          p.desc = norm;
        }
        if (isExpr) p.expr = x.value.trim();
        editCall(p);
      };
      d.addEventListener('blur', () => { d.value = normAddr(d.value); });
      d.addEventListener('input', () => {
        const pos = d.selectionStart;
        const up = d.value.toUpperCase();
        if (up !== d.value) {
          d.value = up;
          if (pos !== null) d.setSelectionRange(pos, pos);
        }
      });
      d.addEventListener('keydown', (ev) => { if (ev.key === 'Enter') { ev.preventDefault(); submitProps(); } });
      x.addEventListener('keydown', (ev) => { if (ev.key === 'Enter') { ev.preventDefault(); submitProps(); } });
      if (needAddr) {
        box.append(el('label', {}, 'Direcci\u00f3n ', d));
        if (isCoil) box.append(el('div', { className: 'small', textContent: 'Us\u00e1 salidas o marcas (%Q, %M, %MW:X); no acepta entradas (%I).' }));
      }
      if (isExpr) {
        box.append(el('label', {}, 'Expresi\u00f3n ', x));
        box.append(el('div', { className: 'small', textContent: 'Si est\u00e1 al final (cols 9\u201310) opera; antes del final compara.' }));
      }
      box.append(el('div', {}, el('label', {}, l, ' recibe por la izquierda  '), el('label', {}, rr, ' sale por la derecha')));
      const apply = el('button', { className: 'btn', textContent: 'Aplicar' });
      apply.onclick = submitProps;
      const del = el('button', { className: 'btn', textContent: 'Borrar elemento' });
      del.onclick = () => editCall({ op: 'delete', pou: pi, rung: ri, row: e[0], col: e[1] });
      box.append(el('div', { className: 'bar' }, apply, del));
      if (consumeFocusProp()) {
        const target = isExpr ? x : needAddr ? d : null;
        if (target) setTimeout(() => { target.focus(); target.select(); }, 0);
      }
      if (kind === 'Timer' || kind === 'Counter') {
        const address = (e[3] || '').toUpperCase();
        const cfg = (info.blocks || {})[address];
        if (!cfg) {
          box.append(el('div', { className: 'small', textContent: 'Escrib\u00ed la direcci\u00f3n (' + (kind === 'Timer' ? '%TM0' : '%C0') + ') y toc\u00e1 Aplicar para poder configurarlo.' }));
        } else {
          const select = (options, value) => {
            const s = el('select');
            options.forEach(([v, t]) => s.append(el('option', { value: v, textContent: t, selected: v === value })));
            return s;
          };
          const preset = el('input', { type: 'number', min: 0, max: 9999, value: cfg[0] });
          const base = select([['OneMilliSecond', '1 ms'], ['TenMilliSeconds', '10 ms'], ['OneHundredMilliSeconds', '100 ms'], ['OneSecond', '1 s'], ['OneMinute', '1 min']], cfg[1]);
          const type = select([['TON', 'TON (retardo al conectar)'], ['TOF', 'TOF (retardo al desconectar)'], ['TP', 'TP (pulso)']], cfg[2]);
          const save = el('button', { className: 'btn', textContent: 'Guardar configuraci\u00f3n' });
          save.onclick = () => editCall({ op: 'block_config', addr: address, preset: preset.value, base: base.value, type: type.value });
          box.append(el('h3', { textContent: 'Configurar ' + address }), el('label', {}, 'Preset ', preset));
          if (kind === 'Timer') box.append(el('label', {}, 'Base ', base), el('label', {}, 'Tipo ', type));
          box.append(el('div', { className: 'bar' }, save));
        }
      }
      if (kind === 'Drum') {
        const address = d.value.trim().toUpperCase();
        const cfg = (info.drums || []).find((x) => x.a === address);
        if (!cfg) {
          box.append(el('div', { className: 'small', textContent: 'Aplicá primero una dirección, por ejemplo %DR0. Se creará su configuración inicial de 8 pasos.' }));
        } else {
          const title = el('h3', { textContent: 'Configurar tambor ' + address });
          const count = el('select');
          for (let n = 1; n <= 8; n++) count.append(el('option', { value: n, textContent: String(n), selected: n === cfg.count }));
          const table = el('table', { className: 'drum-grid' });
          const head = el('tr', {}, el('th', { textContent: 'Bit' }), el('th', { textContent: 'Marca' }));
          for (let step = 0; step < 8; step++) head.append(el('th', { textContent: String(step) }));
          table.append(head);
          const rows = [];
          for (let bit = 0; bit < 16; bit++) {
            const output = el('input', { type: 'text', value: cfg.bits[bit]?.output || '', placeholder: '%M' + bit });
            const checks = [];
            const row = el('tr', {}, el('td', { textContent: 'Bit ' + bit }), el('td', {}, output));
            for (let step = 0; step < 8; step++) {
              const check = el('input', { type: 'checkbox', checked: !!cfg.bits[bit]?.steps[step], disabled: step >= cfg.count });
              checks.push(check);
              row.append(el('td', {}, check));
            }
            rows.push({ output, checks });
            table.append(row);
          }
          count.onchange = () => rows.forEach((row) => row.checks.forEach((c, i) => { c.disabled = i >= +count.value; }));
          const save = el('button', { className: 'btn', textContent: 'Guardar configuración del tambor' });
          save.onclick = () => {
            const p = { op: 'drum_config', addr: address, steps: count.value };
            rows.forEach((row, bit) => {
              p['output' + bit] = row.output.value.trim();
              row.checks.forEach((c, step) => { if (c.checked) p['b' + bit + 's' + step] = 1; });
            });
            editCall(p);
          };
          box.append(title, el('label', {}, 'Cantidad de pasos (secuencia 0 = paso 1) ', count),
            el('div', { className: 'drum-scroll' }, table), save,
            el('div', { className: 'small', textContent: 'Las columnas son secuencias 0 a 7 (secuencia 0 = paso 1). Asigná una marca, por ejemplo %M1, y marcá los pasos en los que debe estar activa. Al avanzar, se actualizan esas marcas.' }));
        }
      }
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
      el('div', { className: 'bar' }, toolBtn('select', 'Seleccionar'), toolBtn('wire', 'Cablear (arrastrar)'), toolBtn('erase', 'Borrar')),
      el('div', { className: 'small', textContent: 'Cablear: manten\u00e9 pulsado y arrastr\u00e1 hacia el costado (horizontal) o hacia abajo/arriba (vertical). Todo el trazo se aplica al soltar.' }),
      el('h2', { textContent: 'Bloques' }));
    const list = el('div', { className: 'palette' });
    PALETTE.forEach(([kind, text]) => list.append(toolBtn('place:' + kind, text)));
    panel.append(list,
      el('div', { className: 'small', textContent: 'Eleg\u00ed un bloque y toc\u00e1 una celda: se coloca primero y despu\u00e9s escrib\u00eds la direcci\u00f3n o expresi\u00f3n (Enter para aplicar). Las letras se pasan solas a may\u00fasculas con %.' }),
      el('h2', { textContent: 'Elemento seleccionado' }));
    ui.props = el('div');
    panel.append(ui.props);
    const undo = el('button', { className: 'btn', textContent: '\u21b6 Deshacer' });
    undo.onclick = () => editCall({ op: 'undo' });
    const redo = el('button', { className: 'btn', textContent: '\u21b7 Rehacer' });
    redo.onclick = () => editCall({ op: 'redo' });
    ui.undo = undo;
    ui.redo = redo;
    const copy = el('button', { className: 'btn', textContent: 'Guardar copia' });
    copy.onclick = () => saveCall('copy');
    const over = el('button', { className: 'btn', textContent: 'Guardar sobre el original' });
    over.onclick = () => saveCall('overwrite');
    panel.append(el('h2', { textContent: 'Archivo' }), el('div', { className: 'bar' }, undo, redo, copy, over),
      el('div', { className: 'small', textContent: 'La copia se guarda junto al original como nombre_editado.smbp. Las instrucciones IL del rung no se recalculan: abr\u00ed el resultado en Machine Expert Basic para comprobarlo.' }));
    showProps();
  }

  function build() {
    panel.innerHTML = '';
    ui = { inLeds: [], inChks: [], outLeds: [], inRows: [], ainVals: [], aoutVals: [], linksKey: '' };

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
        pressing[p.a] = true;
        if (!latched[p.a]) set(1);
      });
      const up = () => {
        btn.classList.remove('down');
        pressing[p.a] = false;
        if (!latched[p.a]) set(0);
      };
      btn.addEventListener('pointerup', up);
      btn.addEventListener('pointercancel', up);
      chk.addEventListener('change', () => { latched[p.a] = chk.checked; set(chk.checked); });
      ui.inLeds.push(led);
      ui.inChks.push(chk);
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
        const sl = el('input', { type: 'range', min: lo, max: hi, step: 1, value: lo });
        sl.oninput = () => post('/api/analog', { a: p.a, v: sl.value });
        const auto = el('button', { className: 'btn', textContent: 'Auto', title: 'Quitar valor manual para seguir el enlace analógico o volver al mínimo' });
        auto.style.display = 'none';
        auto.onclick = () => post('/api/analog-clear', { a: p.a });
        ui.ainVals.push({ node: num, slider: sl, auto, point: p });
        ta.append(el('tr', {}, el('td', {}, label(p.a, p.s)), el('td', {}, sl), el('td', {}, num, ' ', auto)));
      });
      panel.append(el('h2', { textContent: 'Entradas analógicas' }), ta,
        el('div', { className: 'small', textContent: 'Se muestra el valor crudo y, cuando el módulo declara una escala 0–5 V o 0–10 V, el voltaje calculado.' }));
    }
    if ((info.aout || []).length) {
      const tq = el('table');
      info.aout.forEach((p) => {
        const num = el('span', { textContent: '0' });
        ui.aoutVals.push({ node: num, point: p });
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

    if ((info.aout || []).length && (info.ain || []).length) {
      const sao = el('select'), sai = el('select');
      info.aout.forEach((p) => sao.append(el('option', { value: p.a, textContent: p.a + (p.s ? ' · ' + p.s : '') })));
      info.ain.forEach((p) => sai.append(el('option', { value: p.a, textContent: p.a + (p.s ? ' · ' + p.s : '') })));
      const addAnalog = el('button', { className: 'btn', textContent: 'Conectar' });
      addAnalog.onclick = () => post('/api/analog-link', { out: sao.value, in: sai.value });
      ui.analogLinks = el('div');
      panel.append(el('h2', { textContent: 'Enlaces analógicos salida → entrada' }),
        el('div', { className: 'bar' }, sao, el('span', { textContent: '→' }), sai, addAnalog), ui.analogLinks,
        el('div', { className: 'small', textContent: 'La salida se escala al rango crudo de la entrada y se aplica con un scan de retraso. Una entrada ajustada manualmente tiene prioridad.' }));
    }

    ui.timers = el('div');
    ui.mem = el('div');
    ui.errors = el('div', { className: 'small' });
    panel.append(el('h2', { textContent: 'Temporizadores y contadores' }), ui.timers,
      el('h2', { textContent: 'Memoria (bits en 1 y palabras ≠ 0)' }), ui.mem,
      el('h2', { textContent: 'Avisos del simulador' }), ui.errors);
  }

  function render(st) {
    if (info.edit && st.rev !== info.rev) { location.reload(); return; }
    if (ui.undo) ui.undo.disabled = !st.can_undo;
    if (ui.redo) ui.redo.disabled = !st.can_redo;
    if (ui.dirty) ui.dirty.textContent = st.dirty ? '\u25cf cambios sin guardar' : '';
    ui.paused = st.paused;
    ui.play.textContent = st.paused ? '▶ Seguir' : '⏸ Pausar';
    ui.speed.value = String(st.speed);
    ui.time.textContent = 't = ' + (st.t / 1000).toFixed(2) + ' s · ' + st.scans + ' scans';
    st.in.forEach((v, i) => {
      ui.inLeds[i].classList.toggle('on', !!v[2]);
      ui.inLeds[i].title = v[0] ? 'forzada a mano' : v[1] ? 'por enlace' : '';
      const addr = info.inputs[i].a;
      if (!pressing[addr]) {
        latched[addr] = !!v[0];
        if (ui.inChks[i] && document.activeElement !== ui.inChks[i]) {
          ui.inChks[i].checked = !!v[0];
        }
      }
    });
    st.out.forEach((v, i) => ui.outLeds[i].classList.toggle('on', !!v));
    (st.ain || []).forEach((v, i) => {
      const item = ui.ainVals[i];
      if (!item) return;
      item.node.textContent = analogText(v, item.point);
      if (item.slider && document.activeElement !== item.slider) item.slider.value = String(v);
      if (item.auto) item.auto.style.display = (st.ain_manual || [])[i] ? '' : 'none';
    });
    (st.aout || []).forEach((v, i) => { if (ui.aoutVals[i]) ui.aoutVals[i].node.textContent = analogText(v, ui.aoutVals[i].point); });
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
    if (ui.analogLinks) {
      const analogKey = JSON.stringify(st.alinks || []);
      if (analogKey !== ui.analogLinksKey) {
        ui.analogLinksKey = analogKey;
        ui.analogLinks.innerHTML = '';
        (st.alinks || []).forEach(([o, i]) => {
          const x = el('button', { className: 'btn', textContent: '×' });
          x.onclick = () => post('/api/analog-unlink', { out: o, in: i });
          ui.analogLinks.append(el('div', { className: 'link' }, el('span', { textContent: o + ' → ' + i }), x));
        });
      }
    }
    const tt = el('table');
    st.tm.forEach(([a, v, p, q]) => tt.append(el('tr', {}, el('td', { textContent: a }),
      el('td', { textContent: 'V=' + v + ' / P=' + p }), el('td', {}, el('span', { className: 'led' + (q ? ' on' : '') })))));
    st.ct.forEach(([a, v, p, d]) => tt.append(el('tr', {}, el('td', { textContent: a }),
      el('td', { textContent: 'V=' + v + ' / P=' + p }), el('td', {}, el('span', { className: 'led' + (d ? ' on' : '') })))));
    (st.dr || []).forEach(([a, step, total, f]) => tt.append(el('tr', {}, el('td', { textContent: a }),
      el('td', { textContent: 'Paso ' + step + ' / ' + total }), el('td', {}, el('span', { className: 'led' + (f ? ' on' : ''), title: 'F (último paso)' })))));
    ui.timers.replaceChildren(tt);
    const mt = el('table');
    st.mem.forEach(([k, v]) => {
      const s = info.symbols[k.split(':')[0]];
      mt.append(el('tr', {}, el('td', {}, label(k, s)), el('td', { textContent: String(v) })));
    });
    (st.reals || []).forEach(([k, v]) => {
      const s = info.symbols[k];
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

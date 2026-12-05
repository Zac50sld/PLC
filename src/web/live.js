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

  // --- coloreado de los rungs según la energía de cada nodo ---------------------
  const WIDE = { Timer: 2, Counter: 2, Drum: 2, Comparison: 2, Operation: 2 };
  const ACTIONS = new Set(['Coil', 'SetCoil', 'ResetCoil', 'NegatedCoil', 'Operation']);
  const rungs = [];
  document.querySelectorAll('article.rung').forEach((a) => {
    const m = /^pou-(\d+)-rung-(\d+)$/.exec(a.id);
    if (!m) return;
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

  fetch('/api/info').then((r) => r.json()).then((i) => { info = i; build(); poll(); });
})();

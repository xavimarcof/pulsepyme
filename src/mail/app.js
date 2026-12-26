(() => {
  'use strict';
  const D = document, root = D.documentElement;
  root.classList.add('js');
  const $ = (s, p) => (p || D).querySelector(s);
  const $$ = (s, p) => [...(p || D).querySelectorAll(s)];
  const mail = $('.mail');
  const JSONH = { accept: 'application/json' };
  const post = (url, body) => fetch(url, { method: 'POST', headers: JSONH, body, credentials: 'same-origin' }).then(r => r.json().catch(() => ({ ok: false, texto: 'No se ha podido completar la acción' })));

  // ── Avisos ──
  const toasts = $('#avisos') || D.body.appendChild(Object.assign(D.createElement('div'), { className: 'mtoasts', id: 'avisos' }));
  toasts.setAttribute('aria-live', 'polite');
  function toast(text, undo, ms) {
    const t = D.createElement('div');
    t.className = 'mtoast show';
    t.setAttribute('role', 'status');
    t.appendChild(D.createElement('span')).textContent = text;
    if (undo) {
      const b = t.appendChild(D.createElement('button'));
      b.type = 'button';
      b.textContent = 'Deshacer';
      b.onclick = () => { t.remove(); undo(); };
    }
    toasts.replaceChildren(t);
    setTimeout(() => t.remove(), ms || (undo ? 9000 : 4500));
  }
  $$('.mtoast', toasts).forEach(t => setTimeout(() => t.remove(), 9000));
  D.addEventListener('click', e => {
    const c = e.target.closest('[data-copy]');
    if (c && navigator.clipboard && !e.target.closest('a,summary')) {
      navigator.clipboard.writeText(c.dataset.copy).then(() => toast('Dirección copiada'));
    }
    if (e.target.closest('[data-print]')) print();
  });

  // ── Marco del mensaje: alto según el contenido y ancho ajustado a la pantalla ──
  function fit(f) {
    let doc;
    try { doc = f.contentDocument; } catch (_) { return; }
    if (!doc || !doc.body) return;
    const b = doc.body, el = doc.documentElement;
    b.style.zoom = '';
    // Se encoge hasta donde aún se lee; si no basta, como en una tabla ancha, se desplaza hacia los lados.
    const w = f.clientWidth, need = Math.max(el.scrollWidth, b.scrollWidth), wide = need > w + 2 && w > 0;
    const zoom = wide ? Math.max(0.7, w / need) : 1;
    if (wide) b.style.zoom = zoom.toFixed(3);
    // Con el marco a cero, la altura medida es la del contenido y no la del propio marco.
    f.style.height = '0px';
    f.style.height = Math.max(120, Math.ceil(Math.max(el.scrollHeight, b.scrollHeight) * zoom) + (need * zoom > w + 2 ? 24 : 8)) + 'px';
  }
  function frames(scope) {
    $$('iframe.mframe', scope).forEach(f => {
      const go = () => {
        fit(f);
        try { $$('img', f.contentDocument).forEach(i => i.complete || i.addEventListener('load', () => fit(f), { once: true })); } catch (_) {}
      };
      f.addEventListener('load', go);
      try { if (f.contentDocument && f.contentDocument.readyState === 'complete' && f.contentDocument.body && f.contentDocument.body.childNodes.length) go(); } catch (_) {}
    });
  }
  frames(D);
  let rz;
  addEventListener('resize', () => { clearTimeout(rz); rz = setTimeout(() => $$('iframe.mframe').forEach(fit), 150); });

  // ── Bandeja de salida: lo que está saliendo ──
  const going = $$('.orow[data-sale]');
  if (going.length) {
    const note = $('[data-marcha]'), since = Date.now(), wait = Math.min(...going.map(r => +r.dataset.sale));
    const count = setInterval(() => {
      const left = wait - Math.floor((Date.now() - since) / 1000), seg = $('[data-seg]');
      if (left > 0) { if (seg) seg.textContent = left + ' s'; return; }
      clearInterval(count);
      going.forEach(r => $$('[value=deshacer]', r).forEach(x => x.remove()));
      if (note) note.textContent = 'El correo está saliendo…';
      look(0);
    }, 1000);
    // Se mira cada dos segundos en qué ha quedado cada uno, hasta que no falte ninguno.
    const look = n => {
      const u = new URL(location.href);
      u.searchParams.set('sola', 1);
      fetch(u, { credentials: 'same-origin' }).then(r => (r.ok ? r.text() : Promise.reject())).then(html => {
        const doc = new DOMParser().parseFromString(html, 'text/html');
        const left = going.filter(r => {
          const cur = $('#' + r.id), now = $('#' + r.id, doc);
          if (now && now.dataset.sale !== undefined) return true;
          if (cur) cur.replaceWith(now || '');
          return false;
        });
        if (left.length) return true;
        const said = $('[data-marcha]', doc);
        if (note) { note.className = said ? said.className : 'mnote'; note.textContent = said ? said.textContent : ''; note.hidden = !said; }
        return false;
      }).catch(() => true).then(more => { if (more && n < 150) setTimeout(() => look(n + 1), 2000); });
    };
  }

  // Lo que tarda se dice en el propio botón, y no se pide dos veces.
  D.addEventListener('submit', e => {
    const b = e.submitter;
    if (b && b.dataset.busy) setTimeout(() => { if (!e.defaultPrevented) { b.disabled = true; b.textContent = b.dataset.busy; } });
  });

  if (mail) inbox();
  const editor = $('#redactor');
  if (editor) compose(editor);

  function inbox() {
    const pane = $('#lectura'), mobile = () => matchMedia('(max-width:899px)').matches;
    const listUrl = () => mail.dataset.url;
    const withParam = (url, extra) => url + (url.includes('?') ? '&' : '?') + extra;
    const rows = () => $('#filas');
    const blank = pane.innerHTML;
    let version = null;

    // Posición de la lista entre recargas completas
    const key = 'pul_correo_y:' + listUrl();
    const scroller = () => (mobile() ? D.scrollingElement : rows());
    try {
      const y = +sessionStorage.getItem(key);
      if (y && scroller()) scroller().scrollTop = y;
    } catch (_) {}
    addEventListener('pagehide', () => { try { scroller() && sessionStorage.setItem(key, scroller().scrollTop); } catch (_) {} });

    // ── Abrir un mensaje sin recargar ──
    let opening = 0;
    // Una conversación larga se abre por el mensaje elegido, no por el principio.
    function toOpen() {
      const m = $('.mthread>.mitem[open]', pane), head = $('.mhead', pane);
      pane.scrollTop = 0;
      if (m && m.previousElementSibling) pane.scrollTop = m.getBoundingClientRect().top - pane.getBoundingClientRect().top - head.offsetHeight - 8;
    }
    function show(html, id, focus) {
      pane.innerHTML = html;
      mail.classList.add('open');
      toOpen();
      // Con el teclado, se sigue por el mensaje y no por el resto de la lista.
      const title = $('.mhead h2', pane);
      if (focus && title) title.focus({ preventScroll: true });
      $$('.mrow.on').forEach(r => r.classList.remove('on'));
      const r = $('.mrow[data-id="' + id + '"]') || (pane.firstElementChild && $('.mrow[data-t="' + pane.firstElementChild.dataset.t + '"]'));
      if (r) { r.classList.add('on'); r.classList.remove('un'); }
      frames(pane);
      lazy(pane);
    }
    function open(id, href, push, swap, focus) {
      const n = ++opening;
      const q = new URL(href, location.href).search.replace(/^\?/, '');
      fetch('/crm/buzon/m/' + id + '?parcial=1' + (q ? '&' + q : ''), { credentials: 'same-origin' })
        .then(r => (r.ok ? r.text() : Promise.reject(r.status)))
        .then(html => {
          if (n !== opening) return;
          show(html, id, focus);
          if (push) history.pushState({ m: id }, '', href);
          else if (swap) history.replaceState({ m: id }, '', href);
        })
        .catch(() => { location.href = href; });
    }
    function close(push) {
      opening++;
      const from = $('.mrow.on .mlink');
      if (from && pane.contains(D.activeElement)) from.focus({ preventScroll: true });
      mail.classList.remove('open');
      pane.innerHTML = blank;
      $$('.mrow.on').forEach(r => r.classList.remove('on'));
      if (push) history.pushState({}, '', listUrl());
    }
    addEventListener('popstate', () => {
      const m = new URL(location.href).searchParams.get('m');
      if (m) open(m, location.href, false); else close(false);
    });
    function lazy(scope) {
      $$('details.mitem', scope).forEach(d => d.addEventListener('toggle', () => {
        const l = $('.mlazy[data-lazy]', d);
        if (!d.open || !l) return;
        const url = l.dataset.lazy;
        l.removeAttribute('data-lazy');
        fetch(url, { credentials: 'same-origin' }).then(r => r.text()).then(h => { l.outerHTML = h; frames(d); });
      }));
    }
    lazy(pane);
    if (pane.querySelector('.mmsg')) toOpen();

    // ── Refrescar lista y contadores conservando la posición ──
    function refresh() {
      const sel = selected();
      return fetch(listUrl(), { credentials: 'same-origin' }).then(r => r.text()).then(html => {
        const doc = new DOMParser().parseFromString(html, 'text/html');
        const nav = $('.mnav', doc), list = $('#filas', doc), box = $('.mbulk', doc), total = $('.mtotal', doc);
        if (nav && $('.mnav')) $('.mnav').innerHTML = nav.innerHTML;
        if (total && $('.mtotal')) $('.mtotal').textContent = total.textContent;
        const y = scroller() ? scroller().scrollTop : 0;
        const cur = rows();
        if (list && cur) cur.innerHTML = list.innerHTML;
        else if (box && $('.mbulk')) $('.mbulk').replaceWith(box);
        if (scroller()) scroller().scrollTop = y;
        const open = pane.firstElementChild && pane.firstElementChild.dataset.id;
        if (open) { const r = $('.mrow[data-id="' + open + '"]'); if (r) r.classList.add('on'); }
        sel.forEach(id => { const c = $('.mrow[data-id="' + id + '"] input[name=ids]'); if (c) c.checked = true; });
        marks();
      }).catch(() => {});
    }
    function poll() {
      if (D.hidden) return;
      const c = new URL(listUrl(), location.href).searchParams.get('c') || 0;
      fetch('/crm/buzon/estado?c=' + c, { credentials: 'same-origin', headers: JSONH }).then(r => r.json()).then(s => {
        mail.classList.toggle('busy', (s.sync || []).some(a => a.ocupada));
        if (version !== null && s.v !== version && !selected().length) refresh();
        version = s.v;
      }).catch(() => {});
    }
    setInterval(poll, 45000);
    poll();

    // ── Selección ──
    const selected = () => $$('.mrow input[name=ids]:checked').map(c => c.value);
    function marks() {
      const n = selected().length;
      mail.classList.toggle('sel', n > 0);
      $$('.mrow').forEach(r => r.classList.toggle('sel-on', !!$('input[name=ids]:checked', r)));
      const label = $('[data-count]');
      if (label) label.innerHTML = n ? '<b>' + n + '</b><span class=mlong> ' + (n === 1 ? 'seleccionado' : 'seleccionados') + '</span>' : 'Seleccionar';
      const all = $('[data-all]');
      if (all) { const t = $$('.mrow input[name=ids]').length; all.checked = n > 0 && n === t; all.indeterminate = n > 0 && n < t; }
    }
    D.addEventListener('change', e => {
      if (e.target.matches('[data-all]')) $$('.mrow input[name=ids]').forEach(c => { c.checked = e.target.checked; });
      if (e.target.matches('[data-all],.mrow input[name=ids]')) marks();
    });

    // ── Acciones (lista y mensaje abierto) ──
    function act(body, opts) {
      opts = opts || {};
      return post('/crm/buzon/accion', body).then(res => {
        if (opts.quiet && res.ok) { version = res.v; return res; }
        toast(res.texto || 'Hecho', res.deshacer ? () => post('/crm/buzon/accion', new URLSearchParams({ op: 'deshacer' })).then(r => { toast(r.texto); refresh(); }) : null);
        if (res.ok && opts.leaves) {
          if (pane.firstElementChild && opts.ids && opts.ids.includes(pane.firstElementChild.dataset.id)) {
            if (history.state && history.state.m) history.back(); else close(true);
          }
        }
        version = res.v || version;
        return refresh().then(() => res);
      });
    }
    const LEAVES = ['archivar', 'papelera', 'spam', 'recuperar'];
    D.addEventListener('submit', e => {
      const f = e.target;
      if (f.matches('#masivo,.mtools')) {
        const b = e.submitter;
        if (!b || !b.name) return;
        e.preventDefault();
        const body = new URLSearchParams(new FormData(f));
        body.append(b.name, b.value);
        if (b.name === 'estrella') {
          const on = b.getAttribute('aria-pressed') !== 'true';
          b.setAttribute('aria-pressed', on);
          act(new URLSearchParams({ estrella: b.value }), { quiet: true }).then(() => { b.value = b.value.split(':')[0] + ':' + (on ? 0 : 1); });
          return;
        }
        const ids = f.matches('.mtools') ? [f.elements.ids.value] : selected();
        if (!ids.length) { toast('Selecciona al menos un mensaje'); return; }
        const op = b.name === 'op' ? b.value : b.name;
        // En bloque, papelera y spam se confirman (además de poder deshacerse).
        if (f.matches('#masivo') && ids.length > 1 && (op === 'papelera' || op === 'spam') &&
            !confirm('¿Enviar ' + ids.length + ' conversaciones a ' + (op === 'spam' ? 'spam' : 'la papelera') + '? Podrás deshacerlo.')) return;
        act(body, { leaves: LEAVES.includes(op) || (op === 'noleido' && f.matches('.mtools')), ids }).then(res => {
          if (res.ok && f.matches('.mtools') && !LEAVES.includes(op) && op !== 'noleido') open(ids[0], location.href, false);
          if (f.matches('#masivo')) { $$('.mrow input[name=ids]:checked').forEach(c => { c.checked = false; }); marks(); }
        });
      } else if (f.matches('.msync,[data-sync-now]')) {
        e.preventDefault();
        mail.classList.add('busy');
        const b = f.dataset.syncNow !== undefined && $('button', f);
        if (b) { b.disabled = true; b.textContent = b.dataset.busy; }
        post(f.action, new URLSearchParams(new FormData(f))).then(r => {
          mail.classList.remove('busy');
          const m = pane.firstElementChild && pane.firstElementChild.dataset.id;
          if (b && pane.contains(b) && m) open(m, location.href, false);
          toast(r.ok === false && r.error ? r.error : (r.nuevos ? r.nuevos + (r.nuevos === 1 ? ' mensaje nuevo' : ' mensajes nuevos') : (r.quedan ? 'Descarga parcial' : 'Bandeja al día')) + (r.quedan ? '. Consulta el progreso en Ajustes de correo.' : ''));
          refresh();
        });
      } else if (f.matches('[data-ai]')) {
        e.preventDefault();
        const b = e.submitter, out = $('.maiout', f.parentNode), body = new URLSearchParams(new FormData(f));
        if (!b) return;
        body.append('op', b.value);
        out.hidden = false;
        out.textContent = 'Pensando…';
        post(f.action, body).then(r => {
          out.textContent = r.text || 'Sin respuesta';
          if (!r.ok) return;
          const copy = out.appendChild(D.createElement('div')).appendChild(D.createElement('button'));
          copy.type = 'button'; copy.className = 'sm'; copy.textContent = 'Copiar';
          copy.onclick = () => navigator.clipboard && navigator.clipboard.writeText(r.text).then(() => toast('Copiado'));
          if (b.value === 'respuesta') {
            const use = copy.parentNode.appendChild(D.createElement('button'));
            use.type = 'button'; use.className = 'sm primary'; use.textContent = 'Usar en una respuesta';
            use.onclick = () => { try { sessionStorage.setItem('pul_correo_ia', r.text); } catch (_) {} location.href = '/crm/buzon/redactar?r=' + f.elements.id.value; };
          }
        });
      }
    });

    function closeActions(menu) {
      menu.open = false;
      $('summary', menu).focus({ preventScroll: true });
    }
    D.addEventListener('toggle', e => {
      if (e.target.matches('.mmoremenu[open]')) $('.mpop', e.target).scrollTop = 0;
    }, true);

    // ── Clics ──
    D.addEventListener('click', e => {
      const t = e.target;
      if (t.closest('[data-close-actions]')) { closeActions(t.closest('.mmoremenu')); return; }
      const img = t.closest('[data-showimg]');
      if (img) { e.preventDefault(); const id = pane.firstElementChild.dataset.id; open(id, withParam(withParam(listUrl(), 'm=' + id), 'img=1'), false); return; }
      const back = t.closest('[data-back]');
      if (back) { e.preventDefault(); if (history.state && history.state.m) history.back(); else close(true); return; }
      if (t.closest('[data-folders]')) { mail.classList.toggle('nav'); return; }
      if (mail.classList.contains('nav') && !t.closest('.mf')) { mail.classList.remove('nav'); if (!t.closest('a,button')) return; }
      const more = t.closest('[data-more]');
      if (more) {
        e.preventDefault();
        const u = new URL(more.href);
        more.textContent = 'Cargando…';
        fetch('/crm/buzon/lista' + u.search, { credentials: 'same-origin' }).then(r => r.text()).then(h => {
          const d = new DOMParser().parseFromString(h, 'text/html');
          more.closest('li').remove();
          rows().append(...$$('li', d));
        });
        return;
      }
      const link = t.closest('.mlink');
      if (link && !e.metaKey && !e.ctrlKey && !e.shiftKey && e.button === 0) {
        e.preventDefault();
        if (link.dataset.skip) { delete link.dataset.skip; return; }
        const row = link.closest('.mrow');
        // En modo selección (o al tocar el avatar en el móvil) la fila se marca en vez de abrirse.
        if (mail.classList.contains('sel') || (mobile() && t.closest('.mav'))) {
          const c = $('input[name=ids]', row);
          c.checked = !c.checked;
          marks();
          return;
        }
        open(link.dataset.m, link.getAttribute('href'), true, false, true);
      }
      // Los menús desplegables se cierran al pulsar fuera.
      $$('details.mview[open],details.mmoremenu[open]').forEach(d => { if (!d.contains(t)) d.open = false; });
    });

    // ── Gestos: deslizar a la derecha marca leído/no leído; a la izquierda archiva ──
    let g = null;
    const list = $('.ml');
    list.addEventListener('pointerdown', e => {
      const link = e.target.closest('.mlink');
      if (!link || e.pointerType === 'mouse') return;
      const row = link.closest('.mrow');
      g = { row, link, x: e.clientX, y: e.clientY, dx: 0, lock: null, hold: setTimeout(() => {
        if (g && !g.lock) { const c = $('input[name=ids]', row); c.checked = !c.checked; marks(); link.dataset.skip = 1; if (navigator.vibrate) navigator.vibrate(10); g = null; }
      }, 520) };
    }, { passive: true });
    list.addEventListener('pointermove', e => {
      if (!g) return;
      const dx = e.clientX - g.x, dy = e.clientY - g.y;
      if (!g.lock) {
        if (Math.abs(dx) < 12 && Math.abs(dy) < 12) return;
        clearTimeout(g.hold);
        g.lock = Math.abs(dx) > Math.abs(dy) * 1.4 && !mail.classList.contains('sel') ? 'x' : 'y';
        if (g.lock === 'y') { g = null; return; }
      }
      g.dx = dx;
      const un = g.row.classList.contains('un');
      g.row.dataset.dir = dx > 0 ? 'r' : 'l';
      g.row.dataset.swipe = dx > 0 ? (un ? 'Marcar como leído' : 'Marcar como no leído') : 'Archivar';
      [g.link, $('.mck', g.row), $('.mstar', g.row)].forEach(n => { if (n) n.style.transform = 'translateX(' + dx + 'px)'; });
    }, { passive: true });
    const end = () => {
      if (!g) return;
      clearTimeout(g.hold);
      const { row, link, dx, lock } = g;
      g = null;
      if (lock !== 'x') return;
      link.dataset.skip = 1;
      setTimeout(() => { delete link.dataset.skip; }, 350);
      const reset = () => { [link, $('.mck', row), $('.mstar', row)].forEach(n => { if (n) { n.style.transition = 'transform .18s'; n.style.transform = ''; setTimeout(() => { n.style.transition = ''; }, 200); } }); setTimeout(() => { delete row.dataset.swipe; delete row.dataset.dir; }, 200); };
      if (Math.abs(dx) < 96) { reset(); return; }
      const id = row.dataset.id;
      if (dx > 0) {
        const op = row.classList.contains('un') ? 'leido' : 'noleido';
        reset();
        row.classList.toggle('un');
        act(new URLSearchParams({ ids: id, op }));
      } else {
        row.style.height = row.offsetHeight + 'px';
        requestAnimationFrame(() => row.classList.add('gone'));
        act(new URLSearchParams({ ids: id, op: 'archivar' }), { leaves: true, ids: [id] });
      }
    };
    list.addEventListener('pointerup', end);
    list.addEventListener('pointercancel', end);

    // ── Teclado ──
    D.addEventListener('keydown', e => {
      const actions = $('.mmoremenu[open]');
      if (e.key === 'Escape' && actions) { closeActions(actions); return; }
      if (e.target.closest('input,textarea,select,[contenteditable]') || e.metaKey || e.ctrlKey || e.altKey) return;
      const all = $$('.mrow'), i = all.findIndex(r => r.classList.contains('on'));
      const go = n => { const r = all[Math.max(0, Math.min(all.length - 1, n))]; if (r) { const l = $('.mlink', r); const inside = !!(history.state && history.state.m); open(l.dataset.m, l.getAttribute('href'), !inside, inside, true); r.scrollIntoView({ block: 'nearest' }); } };
      if (e.key === 'j') go(i + 1);
      else if (e.key === 'k') go(i < 0 ? 0 : i - 1);
      else if (e.key === '/') { e.preventDefault(); $('.msearch input').focus(); }
      else if (e.key === 'Escape' && mail.classList.contains('open')) { if (history.state && history.state.m) history.back(); else close(true); }
      else if (i >= 0 && (e.key === 'e' || e.key === 'r')) {
        const b = $(e.key === 'e' ? '.mtools [data-act=archivar]' : '.mtools a[data-compose]');
        if (b) b.click();
      } else return;
    });
    if (history.state === null && new URL(location.href).searchParams.get('m')) history.replaceState({}, '', location.href);
    marks();
  }

  function compose(form) {
    const ed = $('[data-editor]', form), area = $('textarea[name=html]', form), saved = $('[data-saved]', form);
    ed.hidden = false;
    // Sin guion se escribe texto; con él, el mensaje va con su formato.
    if (form.elements.texto) form.elements.texto.value = '';
    if (!ed.firstChild) ed.innerText = new DOMParser().parseFromString(area.value, 'text/html').body.textContent;
    try {
      const ia = sessionStorage.getItem('pul_correo_ia');
      if (ia) { sessionStorage.removeItem('pul_correo_ia'); const p = D.createElement('div'); p.innerText = ia; ed.prepend(p); }
    } catch (_) {}
    // `ajeno`: en este navegador ha entrado otra persona, y lo escrito no es suyo. No se manda solo.
    // `tirado`: se ha descartado; un guardado que venga de camino no puede volver a crearlo.
    let dirty = false, ajeno = false, tirado = false, saving = null, timer, uploads = Promise.resolve();
    const F = form.elements, WHO = ['para', 'cc', 'cco'];
    const sync = () => { area.value = ed.innerHTML; };
    sync();
    const mark = () => { dirty = true; clearTimeout(timer); if (!ajeno) timer = setTimeout(save, 3500); };
    const empty = ed.innerText.trim();
    ed.addEventListener('input', () => { sync(); clear('html'); mark(); });
    form.addEventListener('input', e => { if (e.target !== ed && e.target.type !== 'file') { clear(e.target.name); mark(); } });

    // ── Qué está mal, junto a su campo ──
    const fallo = $('[data-fallo]', form), under = k => $('[data-notas="' + k + '"]', form);
    function flag(k, bad) {
      F[k].setAttribute('aria-invalid', bad ? 'true' : 'false');
      if (k === 'html') { ed.classList.toggle('wrong', bad); ed.setAttribute('aria-invalid', bad ? 'true' : 'false'); }
    }
    // Corregido un campo, lo suyo se quita de debajo y también del aviso de arriba.
    function clear(k) {
      const n = under(k);
      if (!n || !n.firstChild) return;
      n.replaceChildren();
      flag(k, false);
      $$('[data-de="' + k + '"]', fallo).forEach(x => x.remove());
      if (!$('[data-de]', fallo) && !fallo.dataset.solo) fallo.replaceChildren();
    }
    // Al guardar solo se habla de direcciones, y nunca de la que se está escribiendo.
    function notes(r, all) {
      for (const k in r.notas || {}) {
        const n = under(k), f = F[k];
        if (!n || (!all && k !== 'c' && (!WHO.includes(k) || f === D.activeElement))) continue;
        n.innerHTML = r.notas[k];
        flag(k, !!$('.bad', n));
        if (n.firstChild && n.closest('details')) n.closest('details').open = true;
      }
    }
    function trouble(r) {
      if (r.fallo) { fallo.innerHTML = r.fallo; return; }
      const d = D.createElement('div');
      d.className = 'cfail plain';
      d.setAttribute('role', 'alert');
      d.textContent = r.error || r.texto || 'No se ha podido completar. Lo que has escrito sigue aquí.';
      fallo.replaceChildren(d);
    }
    // El cursor, al final de la dirección que está mal.
    function go(k, bad) {
      if (k === 'html') { ed.focus(); return; }
      if (k === 'archivo') { under(k).scrollIntoView({ block: 'center' }); return; }
      const f = k && F[k];
      if (!f) { fallo.scrollIntoView({ block: 'center' }); return; }
      if (f.closest('details')) f.closest('details').open = true;
      f.focus();
      const i = bad ? f.value.toLowerCase().indexOf(bad.toLowerCase()) : -1;
      if (i < 0) return;
      try { f.setSelectionRange(i + bad.length, i + bad.length); } catch (_) { return; }
      f.scrollLeft = f.scrollWidth * (i + bad.length) / f.value.length - f.clientWidth * 0.8;
    }
    const first = $('[data-mal]', form);
    if (first) go(first.name, first.dataset.mal);
    // La dirección propuesta se pone solo si se pulsa.
    form.addEventListener('click', e => {
      const b = e.target.closest('[name=cambiar]');
      if (!b) return;
      e.preventDefault();
      const [k, bad, good] = b.value.split('|'), f = F[k], i = f.value.toLowerCase().indexOf(bad.toLowerCase());
      if (i >= 0) f.value = f.value.slice(0, i) + good + f.value.slice(i + bad.length);
      clear(k);
      fallo.replaceChildren();
      dirty = true;
      save();
      f.focus();
    });
    // Se pide sin recargar: si falla, todo sigue en la pantalla.
    function ask(url, extra) {
      sync();
      const body = new URLSearchParams(new FormData(form));
      body.delete('archivo');
      for (const k in extra) body.set(k, extra[k]);
      return fetch(url, { method: 'POST', headers: JSONH, body, credentials: 'same-origin' })
        .then(r => r.json().catch(() => ({ ok: false })), () => ({ ok: false, red: true, error: 'No hay conexión con el CRM. Lo que has escrito sigue aquí: vuelve a intentarlo.' }))
        .then(r => {
          ajeno = !!r.persona;
          if (r.id) {
            F.b.value = r.id;
            if (r.adjuntos != null) atts(r.adjuntos);
            // Los del original ya están entre los adjuntos.
            const picks = $('.cfw', form);
            if (picks) picks.replaceWith('');
            if (location.search !== '?b=' + r.id) history.replaceState(history.state, '', '/crm/buzon/redactar?b=' + r.id);
          }
          // El borrador ya no está: lo escrito sigue como uno nuevo.
          if (r.n) {
            F.b.value = '0';
            if (!F.n) form.appendChild(Object.assign(D.createElement('input'), { type: 'hidden', name: 'n' }));
            F.n.value = r.n;
          }
          return r;
        });
    }
    // Pegar: sin estilos ajenos; el servidor vuelve a sanear en cualquier caso.
    ed.addEventListener('paste', e => {
      const text = (e.clipboardData || {}).getData && e.clipboardData.getData('text/plain');
      if (text != null) { e.preventDefault(); D.execCommand('insertText', false, text); }
    });
    $$('[data-cmd]', form).forEach(b => b.addEventListener('click', () => {
      ed.focus();
      const c = b.dataset.cmd;
      if (c === 'createLink') {
        const u = prompt('Dirección del enlace (https://…)');
        if (u && /^(https?:|mailto:)/i.test(u.trim())) D.execCommand('createLink', false, u.trim());
      } else if (c === 'formatBlock') D.execCommand('formatBlock', false, 'blockquote');
      else D.execCommand(c, false, null);
      sync(); mark();
    }));
    function save() {
      clearTimeout(timer);
      if (tirado) return Promise.resolve();
      if (saving) return saving.then(() => (dirty ? save() : null));
      if (!dirty && F.b.value !== '0') return Promise.resolve();
      dirty = false;
      saving = ask(form.dataset.autosave, { op: 'guardar' }).then(r => {
        saving = null;
        if (r.ok) {
          saved.textContent = r.guardado;
          if (fallo.dataset.solo) { fallo.replaceChildren(); delete fallo.dataset.solo; }
          notes(r);
          if (r.aviso) toast(r.aviso, null, 8000);
          return r;
        }
        dirty = true;
        saved.textContent = 'No se ha guardado' + (r.error ? ': ' + r.error : '');
        if (r.n) return save();
        if (r.sesion || r.red || ajeno) { trouble(r); fallo.dataset.solo = 1; }
        if (r.sesion || r.red) timer = setTimeout(save, 20000);
        return r;
      });
      return saving;
    }
    $$('[data-people]', form).forEach(i => i.addEventListener('blur', () => { if (dirty && !ajeno) save(); }));
    function atts(html) {
      const cur = $('#adjuntos', form);
      if (cur) cur.outerHTML = html || '<span id=adjuntos hidden></span>';
      else if (html) $('.cattach', form).insertAdjacentHTML('beforebegin', html);
    }
    const up = $('[data-upload]', form), pick = up.closest('label');
    pick.tabIndex = 0;
    pick.setAttribute('role', 'button');
    pick.addEventListener('keydown', e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); up.click(); } });
    up.addEventListener('change', () => {
      const files = [...up.files], bad = [];
      up.value = '';
      if (!files.length) return;
      dirty = true;
      uploads = uploads.then(save).then(async () => {
        const id = F.b.value;
        if (id === '0') { bad.push('Los archivos no se han subido porque el borrador no se ha podido guardar.'); return; }
        for (const f of files) {
          if (f.size > +up.dataset.max) { bad.push('«' + f.name + '» no cabe: ocupa ' + (f.size / 1048576).toFixed(1).replace('.', ',') + ' MB y el máximo son ' + up.dataset.max / 1048576 + ' MB en total.'); continue; }
          saved.textContent = 'Subiendo ' + f.name + '…';
          const body = new FormData();
          body.append('archivo', f, f.name);
          const r = await post('/crm/buzon/borrador/adjunto?b=' + id, body).catch(() => ({}));
          if (r.ok) atts(r.adjuntos); else bad.push(r.error || 'No se ha podido adjuntar «' + f.name + '». Vuelve a elegirlo.');
          saved.textContent = r.ok ? 'Adjunto añadido' : '';
        }
      }).then(() => {
        under('archivo').replaceChildren(...bad.map(t => Object.assign(D.createElement('p'), { className: 'cnote bad', textContent: t })));
        if (bad.length) under('archivo').scrollIntoView({ block: 'center' });
      });
    });
    // Un solo envío por pulsación: los botones se bloquean y el servidor ignora las repeticiones.
    let busy = false;
    const lock = on => { busy = on; $$('button', form).forEach(x => { x.disabled = on; }); };
    form.addEventListener('submit', e => {
      sync();
      const b = e.submitter, k = b && b.name, op = k === 'op' ? b.value : k;
      // La vista previa cambia de página.
      if (!['enviar', 'programar', 'guardar', 'documento', 'quitar_adjunto'].includes(op)) { dirty = false; clearTimeout(timer); return; }
      e.preventDefault();
      if (busy) return;
      if (op === 'guardar') {
        dirty = true;
        uploads.then(save).then(r => { if (r && r.ok && !b.classList.contains('cintro')) location.assign('/crm/buzon/redactar?b=' + r.id); });
        return;
      }
      const sends = op === 'enviar' || op === 'programar', extra = {};
      extra[k] = b.value;
      lock(true);
      clearTimeout(timer);
      uploads.then(() => saving).then(() => ask(sends ? '/crm/buzon/enviar' : form.dataset.autosave, extra)).then(r => {
        if (r.ok && sends) { dirty = false; location.assign(r.ir); return; }
        lock(false);
        if (r.ok) { dirty = false; saved.textContent = r.guardado; fallo.replaceChildren(); return; }
        dirty = !r.id;
        trouble(r);
        notes(r, true);
        if (r.visto != null) F.visto.value = r.visto;
        go(r.foco, r.mal);
      });
    });
    addEventListener('pagehide', () => { if (dirty && !ajeno) { sync(); const body = new URLSearchParams(new FormData(form)); body.set('op', 'guardar'); body.delete('archivo'); navigator.sendBeacon && navigator.sendBeacon(form.dataset.autosave, body); } });

    // Descartar es otro formulario: aquí solo se deja de guardar.
    const out = D.getElementById('cdescarta');
    if (out) out.addEventListener('submit', () => { tirado = true; dirty = false; clearTimeout(timer); });
    // Salir sin enviar: si hay algo escrito queda como borrador, y se dice dónde.
    $$('[data-salir]', form).forEach(a => a.addEventListener('click', e => {
      const bare = [...WHO, 'asunto'].every(k => !F[k].value.trim()) && ed.innerText.trim() === empty && !$('.catts li', form);
      if (bare && F.b.value === '0') { dirty = false; return; }
      if (F.b.value === '0' && !dirty) return;
      e.preventDefault();
      if (bare) {
        tirado = true;
        dirty = false;
        post('/crm/buzon/salida/' + F.b.value, new URLSearchParams({ op: 'descartar' })).finally(() => location.assign(a.href));
        return;
      }
      uploads.then(save).then(() => {
        if (dirty) return;
        location.assign('/crm/buzon/salida?hecho=' + F.b.value + '&bien=1&aviso=' + encodeURIComponent('No se ha enviado. Lo que has escrito se queda aquí como borrador: puedes seguir con él o descartarlo.'));
      });
    }));
    // Los desplegables de la barra se cierran al pulsar fuera o con Escape.
    const pops = $$('.cplan,.cmas', form);
    D.addEventListener('click', e => pops.forEach(d => { if (!d.contains(e.target)) d.open = false; }));
    form.addEventListener('keydown', e => {
      const d = e.key === 'Escape' && pops.find(x => x.open && x.contains(e.target));
      if (d) { d.open = false; $('summary', d).focus(); }
    });
    // La línea que se escribe queda siempre entre la barra de formato y la de envío.
    const foot = $('.cfoot', form), tools = $('.ctools', form);
    function reveal() {
      const s = getSelection();
      if (!s.rangeCount || !ed.contains(s.focusNode)) return;
      const line = D.createRange();
      line.setStart(s.focusNode, s.focusOffset);
      const at = s.focusNode.nodeType === 1 ? s.focusNode.childNodes[s.focusOffset] || s.focusNode : s.focusNode.parentNode;
      const r = line.getClientRects()[0] || (at.getBoundingClientRect ? at : at.parentNode).getBoundingClientRect();
      const low = Math.min(foot.getBoundingClientRect().top, innerHeight) - 10, high = Math.max(tools.getBoundingClientRect().bottom, 0) + 6;
      if (r.bottom > low) scrollBy(0, r.bottom - low);
      else if (r.top < high) scrollBy(0, r.top - high);
    }
    ['input', 'keyup', 'click'].forEach(t => ed.addEventListener(t, () => requestAnimationFrame(reveal)));

    // ── Autocompletado de destinatarios ──
    let box = null, seq = 0;
    const hide = () => { if (box) { box.remove(); box = null; } };
    $$('[data-people]', form).forEach(input => {
      input.addEventListener('input', () => {
        const parts = input.value.split(/[,;]/), q = parts[parts.length - 1].trim(), n = ++seq;
        if (q.length < 2) { hide(); return; }
        fetch('/crm/buzon/destinatarios?q=' + encodeURIComponent(q), { credentials: 'same-origin', headers: JSONH }).then(r => r.json()).then(list => {
          if (n !== seq) return;
          hide();
          if (!list.length) return;
          box = D.createElement('div');
          box.className = 'cpeople';
          box.setAttribute('role', 'listbox');
          list.forEach((p, i) => {
            const b = box.appendChild(D.createElement('button'));
            b.type = 'button';
            if (!i) b.className = 'on';
            b.appendChild(D.createElement('span')).textContent = p.n || p.a;
            b.appendChild(D.createElement('small')).textContent = p.a + (p.e ? ' · ' + p.e : '');
            b.addEventListener('mousedown', e => { e.preventDefault(); pick(p); });
          });
          const r = input.getBoundingClientRect();
          box.style.left = Math.max(8, r.left + scrollX) + 'px';
          box.style.top = r.bottom + scrollY + 2 + 'px';
          D.body.appendChild(box);
          function pick(p) {
            parts[parts.length - 1] = ' ' + (p.n ? p.n.replace(/[<>,;"]/g, '') + ' <' + p.a + '>' : p.a);
            input.value = parts.join(',').replace(/^\s+/, '') + ', ';
            hide(); mark(); input.focus();
          }
          box.pick = () => pick(list[[...box.children].findIndex(c => c.className === 'on')] || list[0]);
        }).catch(hide);
      });
      input.addEventListener('keydown', e => {
        if (!box) return;
        const items = [...box.children], i = items.findIndex(c => c.className === 'on');
        if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
          e.preventDefault();
          items[i].className = '';
          items[(i + (e.key === 'ArrowDown' ? 1 : items.length - 1)) % items.length].className = 'on';
        } else if (e.key === 'Enter' || e.key === 'Tab') { e.preventDefault(); box.pick(); } else if (e.key === 'Escape') hide();
      });
      input.addEventListener('blur', () => setTimeout(hide, 150));
    });
    // Teclado virtual (iPhone): la barra de envío se queda encima del teclado.
    if (window.visualViewport) {
      const lift = () => { const kb = Math.max(0, innerHeight - visualViewport.height - visualViewport.offsetTop); foot.style.bottom = kb > 80 ? kb + 'px' : ''; if (D.activeElement === ed) reveal(); };
      visualViewport.addEventListener('resize', lift);
      visualViewport.addEventListener('scroll', lift);
    }
  }
})();

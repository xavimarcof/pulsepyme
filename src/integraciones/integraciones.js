(() => {
  'use strict';
  const D = document, $ = (s, r = D) => r.querySelector(s), $$ = (s, r = D) => [...r.querySelectorAll(s)];
  D.documentElement.classList.add('js');

  // Un solo envío por formulario: evita pruebas y altas repetidas.
  D.addEventListener('submit', e => {
    if (e.target.dataset.sent) { e.preventDefault(); return; }
    e.target.dataset.sent = 1;
    const b = e.submitter;
    if (b && b.dataset.busy) { b.classList.add('busy'); b.textContent = b.dataset.busy; b.setAttribute('aria-live', 'polite'); }
  });
  addEventListener('pageshow', e => { if (e.persisted) location.reload(); });

  D.addEventListener('click', e => {
    const eye = e.target.closest('[data-reveal]');
    if (eye) {
      const i = $('input', eye.parentElement);
      i.type = i.type === 'password' ? 'text' : 'password';
      eye.setAttribute('aria-pressed', i.type === 'text');
      return;
    }
    const copy = e.target.closest('[data-copy]');
    if (copy) {
      const i = $('input', copy.parentElement);
      i.select();
      (navigator.clipboard ? navigator.clipboard.writeText(i.value) : Promise.reject()).catch(() => D.execCommand('copy'));
      copy.textContent = 'Copiado';
      setTimeout(() => { copy.textContent = 'Copiar'; }, 2000);
      return;
    }
    const alt = e.target.closest('.walts [data-imap]');
    if (alt) {
      const f = alt.form, side = $('[data-side=in]', f);
      side.dataset.imap = alt.dataset.imap; side.dataset.pop3 = alt.dataset.pop3;
      put(f, 'in', alt.dataset[$('[name=proto]:checked', f).value]);
      put(f, 'out', alt.dataset.smtp);
    }
  });
  const put = (f, side, data) => {
    const [host, port, tls] = (data || '').split('|');
    if (!host) return;
    f.elements[side + '_host'].value = host; f.elements[side + '_port'].value = port; f.elements[side + '_tls'].value = tls;
  };
  const PORT = { in: { imap: { tls: 993, starttls: 143 }, pop3: { tls: 995, starttls: 110 } }, out: { tls: 465, starttls: 587 } };
  D.addEventListener('change', e => {
    const t = e.target, f = t.form;
    if (!f) return;
    if (t.name === 'proto') {
      const d = $('[data-side=in]', f).dataset[t.value];
      if (d) put(f, 'in', d); else f.elements.in_port.value = PORT.in[t.value][f.elements.in_tls.value];
    } else if (t.name === 'in_tls') f.elements.in_port.value = PORT.in[$('[name=proto]:checked', f).value][t.value];
    else if (t.name === 'out_tls') f.elements.out_port.value = PORT.out[t.value];
    else if (t.name === 'color') f.elements.color_propio.checked = true;
  });

  // Progreso de la descarga, sin recargar. Se detiene cuando no queda nada en marcha.
  const live = $$('[data-progress]');
  if (live.length) {
    let wait = 4000;
    const tick = async () => {
      if (D.hidden) { setTimeout(tick, wait); return; }
      try {
        const r = await fetch('/crm/ajustes/correo/progreso', { headers: { accept: 'application/json' } });
        if (!r.ok) return;
        const all = await r.json();
        let moving = false;
        for (const el of live) {
          const p = all[el.dataset.progress];
          if (!p) { if (el.dataset.state === 'borrando') { location.reload(); return; } continue; }
          moving = moving || p.moving;
          $('[data-text]', el).textContent = p.text;
          const bar = $('.wbar', el);
          bar.hidden = p.pct === null;
          if (p.pct !== null) { bar.firstElementChild.style.width = p.pct + '%'; bar.setAttribute('aria-valuenow', p.pct); }
          if (el.dataset.key && el.dataset.key !== p.key) { location.reload(); return; }
        }
        wait = moving ? 4000 : 20000;
      } catch { wait = 20000; }
      setTimeout(tick, wait);
    };
    setTimeout(tick, wait);
  }
})();

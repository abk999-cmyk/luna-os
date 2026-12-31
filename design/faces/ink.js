/* Ink: Luna as a typeset page. See ink.css for the look. */
(function () {
  'use strict';

  Luna.faces.ink = {
    name: 'Ink',
    mount(root, E) {
      const h = E.h;
      const svg = (d) => {
        const s = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
        s.setAttribute('viewBox', '0 0 24 24');
        s.setAttribute('aria-hidden', 'true');
        const p = document.createElementNS('http://www.w3.org/2000/svg', 'path');
        p.setAttribute('d', d);
        s.append(p);
        return s;
      };

      const ledger = h('ol', { class: 'ledger' });
      const none = h('div', { class: 'none', text: 'Nothing yet.' });
      const stage = h('div', { class: 'stage' });
      const greet = h('div', { class: 'greet' },
        h('h1', null, 'Good morning', h('i', { text: '.' })),
        h('p', { text: 'Tuesday 12 January. Nothing is in front of you. Ask for something and it is set here, on the page.' }));
      const slipwrap = h('div', { class: 'slipwrap' });
      const drop = h('button', { class: 'drop', 'aria-label': 'Hold to speak', onpointerdown: () => E.holdStart(), onpointerup: () => E.holdEnd(), onpointerleave: () => E.holdEnd() });
      const said = h('div', { class: 'said' });
      const nowBtn = h('button', { class: 'now', 'aria-expanded': 'false', onclick: () => { const open = traceEl.classList.toggle('open'); nowBtn.setAttribute('aria-expanded', String(open)); } });
      const trailEl = h('ol', { class: 'trail', 'data-scroll': true });
      const traceEl = h('div', { class: 'trace' }, trailEl, nowBtn);
      const stamp = h('div', { class: 'stamp' });

      stage.append(greet);
      root.append(
        h('div', { class: 'page' },
          h('aside', { class: 'rail' }, h('div', { class: 'mast', text: 'Luna' }), h('div', { class: 'cap', text: 'Time' }), none, ledger),
          stage),
        slipwrap,
        h('footer', { class: 'foot' }, drop, h('div', { class: 'talk' }, said, traceEl), stamp));

      // the drop swells with your voice
      let alive = true;
      (function loop() { if (!alive) return; drop.style.setProperty('--amp', (E.state === 'listening' ? E.amp : 0).toFixed(3)); requestAnimationFrame(loop); })();

      const pointable = (el, id) => { el.addEventListener('pointerenter', () => E.point(id)); el.addEventListener('pointerleave', () => E.point(null)); return el; };
      const words = (text, from) => text.split(' ').map((w, i) => h('span', { class: 'w', style: `--i:${from + i}` }, w + ' '));
      const ledeKids = p => [h('span', { class: 'lead' }, ...words(p.lead, 0)), ...words(p.rest, p.lead.split(' ').length + 3)];
      const weekKids = p => p.days.map(d => h('div', { class: 'day' + (d.today ? ' today' : '') },
        h('span', { class: 'd', text: d.d }), h('span', { class: 'n', text: d.n }),
        h('span', { class: 'marks' }, d.marks.map(id => h('i', { class: 'mark' + (id === 'k-dentist' ? ' hot' : ''), 'data-flip': id })))));

      const kinds = {
        object(n) {
          const body = h('div', { class: 'obj-body' });
          const el = h('article', { class: 'obj' }, h('div', { class: 'kicker', text: n.props.kicker }), body);
          el._kids = body;
          return el;
        },
        lede: n => h('p', { class: 'lede' }, ledeKids(n.props)),
        week: n => h('div', { class: 'week' }, weekKids(n.props)),
        section(n) {
          const rows = h('div', { class: 'rows' });
          const el = h('section', { class: 'sec' }, h('h3', { text: n.props.label }), rows);
          el._kids = rows;
          return el;
        },
        event: n => pointable(h('div', { class: 'row event' }, h('span', { class: 't', text: n.props.time }), h('span', { class: 'ttl', text: n.props.title }), h('span', { class: 'meta', text: n.props.meta })), n.id),
        task: n => h('button', { class: 'row task' + (n.props.done ? ' done' : ''), 'aria-pressed': String(!!n.props.done), onclick: () => E.toggle(n.id) },
          h('span', { class: 'box' }, svg('M4 13 L10 19 L22 3')), h('span', { class: 'ttl', text: n.props.title }), n.props.meta && h('span', { class: 'meta', text: n.props.meta })),
        mail: n => h('div', { class: 'row mail' }, h('span', { class: 'from', text: n.props.from }), h('span', { class: 'ttl', text: n.props.title })),
      };

      let slip = null;

      return {
        handle: 'the blue drop',
        stage,
        exitDelay: 380,
        render: n => kinds[n.kind](n),
        update(n, el) {
          if (n.kind === 'task') { el.classList.toggle('done', !!n.props.done); el.setAttribute('aria-pressed', String(!!n.props.done)); }
          else if (n.kind === 'lede') el.replaceChildren(...ledeKids(n.props));
          else if (n.kind === 'week') E.flip(el, () => el.replaceChildren(...weekKids(n.props)));
        },
        heard(ws, final) {
          said.classList.remove('typing');
          if (!ws.length) { said.replaceChildren(); said.className = 'said'; return; }
          ws.forEach((w, i) => {
            let s = said.children[i];
            if (!s) { s = h('span', { class: 'w' + (w.ref ? ' ref' : '') }, w.t, w.ref && h('b', { text: w.ref })); said.append(s); }
            s.classList.toggle('struck', !!w.struck);
          });
          said.classList.toggle('final', final);
        },
        typing(text) {
          said.className = text == null ? 'said' : 'said typing';
          said.textContent = text || '';
        },
        intent(v) {
          stamp.textContent = v ? v.text : '';
          stamp.className = 'stamp';
          if (!v) return;
          if (v.soft) stamp.classList.add('soft');
          else { void stamp.offsetWidth; stamp.classList.add('on'); }
        },
        trace(trail) {
          const last = trail[trail.length - 1];
          nowBtn.replaceChildren(h('span', { text: last ? last.text : 'Nothing running' }));
          trailEl.replaceChildren(...trail.map(t => h('li', null, h('time', { text: t.time }), h('span', { text: t.text }), t.verb && h('code', { text: t.verb }))));
          trailEl.scrollTop = trailEl.scrollHeight;
        },
        moments(list, changed) {
          none.hidden = list.length > 0;
          let cur = -1;
          list.forEach((m, i) => { if (m.on) cur = i; });
          ledger.replaceChildren(...list.map((m, i) => h('li', null, h('button', {
            class: 'entry' + (m.on ? '' : ' off') + (m.locked ? ' locked' : '') + (i === cur ? ' cur' : '') + (m === changed && m.on ? ' n-new' : ''),
            title: m.locked ? 'Cannot be pulled back' : (m.on ? 'Pull back to here' : 'Bring back'),
            onclick: () => E.tapMoment(i),
          }, h('span', { class: 'pip' }), h('span', { class: 'lab', text: m.label }), h('time', { text: m.time + (m.locked ? ' · sent' : '') })))));
        },
        hold(c, yes) {
          if (!c) {
            if (slip) { const old = slip; slip = null; old.classList.add(yes ? 'go' : 'drop-it'); setTimeout(() => old.remove(), 520); }
            return;
          }
          slip = h('div', { class: 'slip', role: 'dialog', 'aria-label': 'Luna is holding' },
            h('div', { class: 'tag', text: 'HOLD' }),
            h('h2', { text: c.title }),
            h('p', { class: 'why', text: c.why }),
            h('dl', null, h('dt', { text: 'To' }), h('dd', null, c.to, h('small', { text: c.addr })), h('dt', { text: 'Subject' }), h('dd', { text: c.subject })),
            h('div', { class: 'body' }, c.body.map(p => h('p', { text: p }))),
            h('div', { class: 'acts' },
              h('button', { class: 'yes', text: c.yes, onclick: () => E.answer(true) }),
              h('button', { class: 'no', text: c.no, onclick: () => E.answer(false) }),
              h('span', { class: 'hint', text: 'or say “send it”' })));
          slipwrap.append(slip);
        },
        nudge(dir) {
          ledger.style.setProperty('--dir', dir);
          ledger.classList.remove('nudge');
          void ledger.offsetWidth;
          ledger.classList.add('nudge');
        },
        destroy() { alive = false; },
      };
    },
  };
})();

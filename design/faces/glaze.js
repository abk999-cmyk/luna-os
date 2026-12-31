/* Glaze: Luna as glossy objects in depth. See glaze.css for the look. */
(function () {
  'use strict';

  Luna.faces.glaze = {
    name: 'Glaze',
    mount(root, E) {
      const h = E.h;
      const tick = () => {
        const s = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
        s.setAttribute('viewBox', '0 0 24 24');
        s.setAttribute('aria-hidden', 'true');
        const p = document.createElementNS('http://www.w3.org/2000/svg', 'path');
        p.setAttribute('d', 'M4 13 L10 19 L20 6');
        s.append(p);
        return s;
      };

      const stage = h('div', { class: 'stage' });
      const depth = h('div', { class: 'depth', role: 'group', 'aria-label': 'Timeline' });
      const holdwrap = h('div', { class: 'holdwrap' });
      const tag = h('div', { class: 'tag' });
      const said = h('div', { class: 'said' });
      const marble = h('button', { class: 'marble', 'aria-label': 'Hold to speak', onpointerdown: () => E.holdStart(), onpointerup: () => E.holdEnd(), onpointerleave: () => E.holdEnd() });
      const nowBtn = h('button', { class: 'now', 'aria-expanded': 'false', onclick: () => { const open = traceEl.classList.toggle('open'); nowBtn.setAttribute('aria-expanded', String(open)); } });
      const trailEl = h('ol', { class: 'trail', 'data-scroll': true });
      const traceEl = h('div', { class: 'trace' }, trailEl, nowBtn);

      root.append(
        h('div', { class: 'room' }),
        h('div', { class: 'greet' }, h('h1', { text: 'Good morning.' }), h('p', { text: 'Nothing in front of you yet. Hold Space and ask, or press the marble.' })),
        depth, stage, holdwrap,
        h('div', { class: 'dish' }, tag, said, marble),
        traceEl);

      let alive = true;
      (function loop() { if (!alive) return; marble.style.setProperty('--amp', (E.state === 'listening' ? E.amp : 0).toFixed(3)); requestAnimationFrame(loop); })();

      const pointable = (el, id) => { el.addEventListener('pointerenter', () => E.point(id)); el.addEventListener('pointerleave', () => E.point(null)); return el; };
      const words = (text, from) => text.split(' ').map((w, i) => h('span', { class: 'w', style: `--i:${from + i}` }, w + ' '));
      const ledeKids = p => [h('span', { class: 'lead' }, ...words(p.lead, 0)), ...words(p.rest, p.lead.split(' ').length + 3)];
      const weekKids = p => p.days.map(d => h('div', { class: 'day' + (d.today ? ' today' : '') },
        h('span', { class: 'd', text: d.d }), h('span', { class: 'n', text: d.n }),
        h('span', { class: 'marks' }, d.marks.map(id => h('i', { class: 'mark' + (id === 'k-dentist' ? ' hot' : ''), 'data-flip': id })))));
      const initials = name => name.split(' ').map(w => w[0]).join('').slice(0, 2);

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
        event: n => pointable(h('div', { class: 'row event' }, h('div', { class: 'pill' },
          h('span', { class: 't', text: n.props.time }),
          h('span', null, h('span', { class: 'ttl', text: n.props.title }), h('span', { class: 'meta', text: n.props.meta })))), n.id),
        task: n => h('button', { class: 'row task' + (n.props.done ? ' done' : ''), 'aria-pressed': String(!!n.props.done), onclick: () => E.toggle(n.id) }, h('div', { class: 'pill' },
          h('span', { class: 'socket' }, tick()),
          h('span', null, h('span', { class: 'ttl', text: n.props.title }), n.props.meta && h('br'), n.props.meta && h('span', { class: 'meta', text: n.props.meta })))),
        mail: n => h('div', { class: 'row mail' }, h('div', { class: 'pill' },
          h('span', { class: 'bead', text: initials(n.props.from) }),
          h('span', null, h('span', { class: 'from', text: n.props.from }), h('span', { class: 'ttl', text: n.props.title })))),
      };

      let card = null;

      return {
        handle: 'the marble',
        stage,
        exitDelay: 60,
        render: n => kinds[n.kind](n),
        update(n, el) {
          if (n.kind === 'task') { el.classList.toggle('done', !!n.props.done); el.setAttribute('aria-pressed', String(!!n.props.done)); }
          else if (n.kind === 'lede') el.replaceChildren(...ledeKids(n.props));
          else if (n.kind === 'week') E.flip(el, () => el.replaceChildren(...weekKids(n.props)), { arc: 34 });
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
          tag.textContent = v ? v.text : '';
          tag.className = 'tag';
          if (!v) return;
          if (v.soft) tag.classList.add('soft');
          else { void tag.offsetWidth; tag.classList.add('on'); }
        },
        trace(trail) {
          const last = trail[trail.length - 1];
          nowBtn.replaceChildren(h('span', { text: last ? last.text : 'Nothing running' }));
          trailEl.replaceChildren(...trail.map(t => h('li', null, h('time', { text: t.time }), h('span', { text: t.text }), t.verb && h('code', { text: t.verb }))));
          trailEl.scrollTop = trailEl.scrollHeight;
        },
        moments(list, changed) {
          // plates that are live stack back into the distance, newest in front; pulled-back ones wait underneath
          const on = list.filter(m => m.on), off = list.filter(m => !m.on);
          depth.replaceChildren(...list.map((m, i) => {
            const d = m.on ? on.length - 1 - on.indexOf(m) : 0;
            const x = m.on ? 0 : (off.indexOf(m) - (off.length - 1) / 2) * 11;
            return h('button', {
              class: 'plate' + (m.on ? '' : ' off') + (m.locked ? ' locked' : '') + (m.on && d === 0 ? ' front' : '') + (m === changed && m.on ? ' n-new' : ''),
              style: `--d:${d};--x:${x}`,
              title: m.locked ? 'Cannot be pulled back' : (m.on ? 'Pull back to here' : 'Bring back'),
              onclick: () => E.tapMoment(i),
            }, m.label);
          }));
        },
        hold(c, yes) {
          if (!c) {
            if (card) { const old = card; card = null; old.classList.add(yes ? 'go' : 'drop-it'); setTimeout(() => old.remove(), 480); }
            return;
          }
          card = h('div', { class: 'card', role: 'dialog', 'aria-label': 'Luna is holding' },
            h('span', { class: 'seal', text: 'Holding for your yes' }),
            h('h2', { text: c.title }),
            h('p', { class: 'why', text: c.why }),
            h('div', { class: 'letter' },
              h('dl', null, h('dt', { text: 'To' }), h('dd', null, c.to, h('small', { text: c.addr })), h('dt', { text: 'Subject' }), h('dd', { text: c.subject })),
              h('div', { class: 'body' }, c.body.map(p => h('p', { text: p })))),
            h('div', { class: 'acts' },
              h('button', { class: 'yes', text: c.yes, onclick: () => E.answer(true) }),
              h('button', { class: 'no', text: c.no, onclick: () => E.answer(false) }),
              h('span', { class: 'hint', text: 'or say “send it”' })));
          holdwrap.append(card);
        },
        nudge(dir) {
          depth.style.setProperty('--dir', dir);
          depth.classList.remove('nudge');
          void depth.offsetWidth;
          depth.classList.add('nudge');
        },
        destroy() { alive = false; },
      };
    },
  };
})();

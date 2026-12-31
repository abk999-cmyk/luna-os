/* Horizon: Luna as a layer of light over the Mac. See horizon.css for the look. */
(function () {
  'use strict';

  Luna.faces.horizon = {
    name: 'Horizon',
    mount(root, E) {
      const h = E.h;
      root.dataset.state = 'asleep'; // start with the Mac in plain view, no flash of night

      /* -- the Mac underneath (a stand-in) -- */
      const lines = n => Array.from({ length: n }, (_, i) => h('p', { style: `width:${[92, 100, 84, 96, 70, 100, 88, 60, 94, 78][i % 10]}%` }));
      root.append(
        h('div', { class: 'mac', 'aria-hidden': 'true' },
          h('div', { class: 'menubar' }, h('b', { text: 'Pages' }), ...['File', 'Edit', 'Insert', 'Format', 'View', 'Window'].map(t => h('span', { text: t })), h('em', { text: 'Tue 12 Jan  09:12' })),
          h('div', { class: 'win sheet' }, h('div', { class: 'chrome' }, h('i'), h('i'), h('i'), h('span', { text: 'Budget.numbers' })), h('div', { class: 'grid' })),
          h('div', { class: 'win doc' }, h('div', { class: 'chrome' }, h('i'), h('i'), h('i'), h('span', { text: 'Q1 plan, draft' })), h('div', { class: 'paper' }, h('h4', { text: 'Q1 plan' }), lines(14))),
          h('div', { class: 'dock' }, ...Array.from({ length: 8 }, () => h('i')))),
        h('div', { class: 'veil' }));

      const sky = h('canvas', { class: 'sky', 'aria-hidden': 'true' });
      const stage = h('div', { class: 'stage' });
      const holdwrap = h('div', { class: 'holdwrap' });
      const intentEl = h('div', { class: 'intent' });
      const said = h('div', { class: 'said' });
      const time = h('div', { class: 'time', role: 'group', 'aria-label': 'Timeline' });
      const nowBtn = h('button', { class: 'now', 'aria-expanded': 'false', onclick: () => { const open = traceEl.classList.toggle('open'); nowBtn.setAttribute('aria-expanded', String(open)); } });
      const trailEl = h('ol', { class: 'trail', 'data-scroll': true });
      const traceEl = h('div', { class: 'trace' }, trailEl, nowBtn);
      const wake = h('button', { class: 'wake', onpointerdown: () => E.holdStart(), onpointerup: () => E.holdEnd() }, 'Hold', h('kbd', { text: 'Space' }), 'and speak');
      // the light itself can be pressed and held, for when there is no keyboard
      const light = h('button', { class: 'light', 'aria-label': 'Hold to speak', onpointerdown: () => E.holdStart(), onpointerup: () => E.holdEnd(), onpointerleave: () => E.holdEnd() });
      root.append(sky, stage, holdwrap, h('div', { class: 'voice' }, intentEl, said), light, time, traceEl, wake);

      /* -- the horizon: one line of light, drawn every frame -- */
      const g = sky.getContext('2d');
      let W = 0, H = 0, raf = 0, alive = true;
      const look = {
        asleep: { e: 0, glow: 0, a: .3, c: [214, 224, 255] },
        idle: { e: .05, glow: .32, a: .85, c: [190, 208, 255] },
        typing: { e: .08, glow: .45, a: .9, c: [190, 208, 255] },
        listening: { e: 1, glow: .8, a: 1, c: [214, 226, 255] },
        working: { e: .16, glow: .55, a: 1, c: [169, 194, 255] },
        hold: { e: .06, glow: .7, a: 1, c: [255, 183, 99] },
        done: { e: .05, glow: .6, a: 1, c: [159, 242, 206] },
      };
      const cur = { e: 0, glow: 0, a: .3, c: [214, 224, 255], bloom: 0, level: 0 };
      const size = () => {
        const r = root.getBoundingClientRect(), d = Math.min(devicePixelRatio || 1, 2);
        W = r.width; H = r.height;
        sky.width = W * d; sky.height = H * d;
        g.setTransform(d, 0, 0, d, 0, 0);
      };
      const ro = new ResizeObserver(size);
      ro.observe(root);
      size();

      function frame(t) {
        if (!alive) return;
        raf = requestAnimationFrame(frame);
        const to = look[E.state] || look.idle, k = .1;
        cur.e += (to.e - cur.e) * k; cur.glow += (to.glow - cur.glow) * k; cur.a += (to.a - cur.a) * k;
        for (let i = 0; i < 3; i++) cur.c[i] += (to.c[i] - cur.c[i]) * k;
        cur.level += (E.amp - cur.level) * .3;
        cur.bloom *= .955;
        const em = parseFloat(getComputedStyle(root).fontSize) || 14;
        const y0 = H - em * 1.9, rgb = cur.c.map(Math.round).join(',');
        g.clearRect(0, 0, W, H);

        // light rising from the line
        const glow = cur.glow + cur.bloom * .8 + cur.level * cur.e * .35;
        if (glow > .01) {
          g.save();
          g.translate(W / 2, y0);
          g.scale(1, .34 + cur.bloom * .12);
          const r = W * (.34 + .2 * glow);
          const grad = g.createRadialGradient(0, 0, 0, 0, 0, r);
          grad.addColorStop(0, `rgba(${rgb},${.62 * glow})`);
          grad.addColorStop(.18, `rgba(${rgb},${.3 * glow})`);
          grad.addColorStop(.5, `rgba(${rgb},${.09 * glow})`);
          grad.addColorStop(1, `rgba(${rgb},0)`);
          g.fillStyle = grad;
          g.fillRect(-r, -r, r * 2, r);
          g.restore();
        }

        // the line itself: flat at rest, alive with your voice
        const amp = em * (cur.e * (.28 + cur.level * 1.5));
        const sweep = E.state === 'working' ? ((t * .00055) % 1.3) - .15 : -1;
        const line = g.createLinearGradient(0, 0, W, 0);
        line.addColorStop(0, `rgba(${rgb},0)`);
        line.addColorStop(.12, `rgba(${rgb},${cur.a * .5})`);
        line.addColorStop(.5, `rgba(255,255,255,${cur.a})`);
        line.addColorStop(.88, `rgba(${rgb},${cur.a * .5})`);
        line.addColorStop(1, `rgba(${rgb},0)`);
        g.strokeStyle = line;
        g.lineWidth = 1.5;
        g.shadowColor = `rgba(${rgb},${cur.a})`;
        g.shadowBlur = 14 + glow * 16;
        g.beginPath();
        for (let x = 0; x <= W; x += 4) {
          const u = (x - W / 2) / (W * .2), env = Math.exp(-u * u);
          const wob = Math.sin(x * .021 + t * .0085) * .55 + Math.sin(x * .047 - t * .013) * .3 + Math.sin(x * .009 + t * .004) * .15;
          const y = y0 - amp * env * wob;
          x ? g.lineTo(x, y) : g.moveTo(x, y);
        }
        g.stroke();
        g.shadowBlur = 0;

        // working: a point of light travelling the line
        if (sweep > -1) {
          const x = sweep * W, r = em * 5;
          const spot = g.createRadialGradient(x, y0, 0, x, y0, r);
          spot.addColorStop(0, 'rgba(255,255,255,.95)');
          spot.addColorStop(.15, `rgba(${rgb},.5)`);
          spot.addColorStop(1, `rgba(${rgb},0)`);
          g.fillStyle = spot;
          g.fillRect(x - r, y0 - r, r * 2, r * 2);
        }
      }
      raf = requestAnimationFrame(frame);

      /* -- building blocks: the model snaps these together, it never writes markup -- */
      const pointable = (el, id) => { el.addEventListener('pointerenter', () => E.point(id)); el.addEventListener('pointerleave', () => E.point(null)); return el; };
      const words = (text, from) => text.split(' ').map((w, i) => h('span', { class: 'w', style: `--i:${from + i}` }, w + ' '));
      const ledeKids = p => [h('span', { class: 'lead' }, ...words(p.lead, 0)), h('span', { class: 'rest' }, ...words(p.rest, p.lead.split(' ').length + 3))];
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
          h('span', { class: 'ring' }), h('span', { class: 'ttl', text: n.props.title }), n.props.meta && h('span', { class: 'meta', text: n.props.meta })),
        mail: n => h('div', { class: 'row mail' }, h('span', { class: 'from', text: n.props.from }), h('span', { class: 'ttl', text: n.props.title })),
      };

      let card = null;

      return {
        sleeps: true,
        handle: 'the light at the bottom',
        stage,
        exitDelay: 300,
        render: n => kinds[n.kind](n),
        update(n, el) {
          if (n.kind === 'task') { el.classList.toggle('done', !!n.props.done); el.setAttribute('aria-pressed', String(!!n.props.done)); }
          else if (n.kind === 'lede') el.replaceChildren(...ledeKids(n.props));
          else if (n.kind === 'week') E.flip(el, () => el.replaceChildren(...weekKids(n.props)));
        },
        state(s) { if (s === 'done') cur.bloom = 1; },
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
          intentEl.textContent = v ? v.text : '';
          intentEl.className = 'intent' + (v ? ' on' : '') + (v && v.soft ? ' soft' : '');
        },
        trace(trail) {
          const last = trail[trail.length - 1];
          nowBtn.replaceChildren(h('span', { text: last ? last.text : 'Nothing running' }));
          trailEl.replaceChildren(...trail.map(t => h('li', null, h('time', { text: t.time }), h('span', { text: t.text }), t.verb && h('code', { text: t.verb }))));
          trailEl.scrollTop = trailEl.scrollHeight;
        },
        moments(list, changed) {
          time.replaceChildren(...list.map((m, i) => h('button', {
            class: 'bead' + (m.on ? '' : ' off') + (m.locked ? ' locked' : '') + (m === changed && m.on ? ' n-new' : ''),
            title: m.locked ? 'Cannot be pulled back' : (m.on ? 'Pull back to here' : 'Bring back'),
            onclick: () => E.tapMoment(i),
          }, h('span', { class: 'lab', text: m.label }), h('span', { class: 'dot' }))));
        },
        hold(c, yes) {
          if (!c) {
            if (card) { const old = card; card = null; old.classList.add(yes ? 'go' : 'drop'); setTimeout(() => old.remove(), 520); }
            return;
          }
          card = h('div', { class: 'card', role: 'dialog', 'aria-label': 'Luna is holding' },
            h('div', { class: 'tag', text: 'Holding for your yes' }),
            h('h2', { text: c.title }),
            h('p', { class: 'why', text: c.why }),
            h('dl', null, h('dt', { text: 'To' }), h('dd', null, c.to, h('small', { text: c.addr })), h('dt', { text: 'Subject' }), h('dd', { text: c.subject })),
            h('div', { class: 'body' }, c.body.map(p => h('p', { text: p }))),
            h('div', { class: 'acts' },
              h('button', { class: 'yes', text: c.yes, onclick: () => E.answer(true) }),
              h('button', { class: 'no', text: c.no, onclick: () => E.answer(false) }),
              h('span', { class: 'hint', text: 'or say “send it”' })));
          holdwrap.append(card);
        },
        nudge(dir) {
          time.style.setProperty('--dir', dir);
          time.classList.remove('nudge');
          void time.offsetWidth;
          time.classList.add('nudge');
        },
        destroy() { alive = false; cancelAnimationFrame(raf); ro.disconnect(); },
      };
    },
  };
})();

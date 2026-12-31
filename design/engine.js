/* Luna v2 design prototypes: the director.

   One scripted stream of events (the same shape the real core will emit: words heard,
   intent understood, trace lines, small patches to the Stage, holds) played to whichever
   face is mounted. The three faces differ only in how they draw these events.

   Nothing here talks to a model or to any account. All data is made up. */
(function () {
  'use strict';

  /* ---------- small helpers shared with the faces ---------- */

  const h = (tag, attrs, ...kids) => {
    const el = document.createElement(tag);
    if (attrs) for (const k in attrs) {
      const v = attrs[k];
      if (v == null || v === false) continue;
      if (k === 'class') el.className = v;
      else if (k === 'text') el.textContent = v;
      else if (k.startsWith('on')) el.addEventListener(k.slice(2), v);
      else el.setAttribute(k, v === true ? '' : v);
    }
    for (const kid of kids.flat()) if (kid != null && kid !== false) el.append(kid);
    return el;
  };

  // Spring curves as CSS linear() easings: one with a little overshoot, one that only settles.
  const SPRING = 'linear(0, 0.009, 0.035 2.1%, 0.141 4.4%, 0.723 12.9%, 0.938 16.7%, 1.017, 1.077, 1.121, 1.149 24.3%, 1.159, 1.163, 1.161, 1.154 29.9%, 1.129 32.8%, 1.051 39.6%, 1.017 43.1%, 0.991, 0.977 51%, 0.974 53.8%, 0.975 57.1%, 0.997 69.8%, 1.003 76.9%, 1.004 83.8%, 1)';
  const SETTLE = 'linear(0, 0.006, 0.025 2.8%, 0.101 6.1%, 0.539 18.9%, 0.721 25.3%, 0.849 31.5%, 0.937 38.1%, 0.968 41.8%, 0.991 45.7%, 1.006 50.1%, 1.015 55%, 1.017 63.9%, 1.001 85.9%, 1)';
  const calm = () => matchMedia('(prefers-reduced-motion: reduce)').matches;

  // Move things that changed place: remember where each [data-flip] was, change the DOM,
  // then animate each one from its old spot to its new one.
  function flip(root, mutate, opts = {}) {
    const before = new Map();
    root.querySelectorAll('[data-flip]').forEach(el => before.set(el.dataset.flip, el.getBoundingClientRect()));
    mutate();
    if (calm()) return;
    root.querySelectorAll('[data-flip]').forEach(el => {
      const a = before.get(el.dataset.flip);
      if (!a) return;
      const b = el.getBoundingClientRect();
      const dx = a.left - b.left, dy = a.top - b.top;
      if (Math.abs(dx) < 1 && Math.abs(dy) < 1) return;
      const far = Math.hypot(dx, dy) > 40;
      const lift = far ? (opts.arc == null ? 22 : opts.arc) : 0;
      el.animate([
        { transform: `translate(${dx}px, ${dy}px)` },
        ...(lift ? [{ transform: `translate(${dx / 2}px, ${dy / 2 - lift}px) scale(1.5)`, offset: 0.45 }] : []),
        { transform: 'none' },
      ], { duration: far ? 620 : 420, easing: lift ? 'cubic-bezier(.3,0,.2,1)' : SETTLE });
    });
  }

  const clock = () => new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', hour12: false });

  /* ---------- the made-up day ---------- */

  const WEEK = moved => [
    { k: 'mon', d: 'Mon', n: 11, marks: [] },
    { k: 'tue', d: 'Tue', n: 12, today: true, marks: ['k-standup', 'k-review', ...(moved ? [] : ['k-dentist']), 'k-dinner'] },
    { k: 'wed', d: 'Wed', n: 13, marks: ['k-gym'] },
    { k: 'thu', d: 'Thu', n: 14, marks: ['k-walk', 'k-call'] },
    { k: 'fri', d: 'Fri', n: 15, marks: [...(moved ? ['k-dentist'] : []), 'k-lunch'] },
  ];
  const LEDE = moved => moved
    ? { lead: 'Lighter still.', rest: 'Three things on the calendar, two replies owed, and one deadline: the Northwind invoice.' }
    : { lead: 'A light day.', rest: 'Four things on the calendar, two replies owed, and one deadline: the Northwind invoice.' };

  const EMAIL = {
    why: 'Your calendar is changed, and you can pull that back. An email cannot be pulled back, so I am holding it.',
    title: 'The clinic does not know yet.',
    to: 'Brightsmile Dental',
    addr: 'front-desk@brightsmile.example',
    subject: 'Moving my Tuesday appointment',
    body: [
      'Hello,',
      'Could we move my appointment with Dr. Okafor from Tuesday 12 January at 14:30 to Friday 15 January at 10:00? If that slot has gone, any time on Friday morning works.',
      'Thank you.',
    ],
    yes: 'Send',
    no: 'Not now',
  };

  /* ---------- the engine ---------- */

  function createEngine(root, onCue) {
    const E = { h, flip, SPRING, SETTLE, calm, amp: 0, state: 'idle', pointed: null, marked: null };
    let face = null;

    /* -- the Stage: a tree of nodes, changed only through patches -- */

    const nodes = new Map(), els = new Map(), top = [];
    let rec = null; // the moment being recorded: { ops, inv }
    const kidsOf = el => el._kids || el; // a face sets el._kids when children live in an inner element

    function subtree(n, at) {
      const out = [{ op: 'put', id: n.id, kind: n.kind, props: { ...n.props }, in: n.parent, at }];
      n.kids.forEach((k, i) => out.push(...subtree(nodes.get(k), i)));
      return out;
    }

    function apply(p) {
      if (p.op === 'put') {
        if (nodes.has(p.id)) return;
        if (p.in && !nodes.has(p.in)) return;
        const n = { id: p.id, kind: p.kind, props: { ...p.props }, parent: p.in || null, kids: [] };
        const sibs = n.parent ? nodes.get(n.parent).kids : top;
        const at = p.at == null ? sibs.length : Math.min(p.at, sibs.length);
        nodes.set(n.id, n);
        sibs.splice(at, 0, n.id);
        const host = n.parent ? kidsOf(els.get(n.parent)) : face.stage;
        const el = face.render(n, E);
        el.dataset.node = n.id;
        el.dataset.kind = n.kind;
        const next = sibs[at + 1];
        host.insertBefore(el, next ? els.get(next) : null);
        els.set(n.id, el);
        enter(n, el);
        if (rec) { rec.ops.push({ ...p, at }); rec.inv.unshift({ op: 'del', id: n.id }); }
      } else if (p.op === 'del') {
        const n = nodes.get(p.id);
        if (!n) return;
        const sibs = n.parent ? nodes.get(n.parent).kids : top;
        const at = sibs.indexOf(n.id);
        if (rec) { rec.ops.push(p); rec.inv.unshift(...subtree(n, at)); }
        sibs.splice(at, 1);
        const el = els.get(n.id);
        (function forget(m) { m.kids.forEach(k => forget(nodes.get(k))); nodes.delete(m.id); els.delete(m.id); })(n);
        leave(n, el);
      } else if (p.op === 'set') {
        const n = nodes.get(p.id);
        if (!n) return;
        const old = {};
        for (const k in p.props) old[k] = n.props[k];
        Object.assign(n.props, p.props);
        if (face.update) face.update(n, els.get(n.id), old, E);
        if (rec) { rec.ops.push(p); rec.inv.unshift({ op: 'set', id: n.id, props: old }); }
      }
    }

    const isRow = n => (face.rows || ['event', 'task', 'mail']).includes(n.kind);

    function enter(n, el) {
      if (calm()) return;
      el.classList.add('n-enter');
      setTimeout(() => el.classList.remove('n-enter'), 900);
      if (isRow(n)) {
        const hgt = el.offsetHeight;
        el.style.overflow = 'hidden';
        el.animate([{ height: '0px' }, { height: hgt + 'px' }], { duration: 360, easing: SETTLE })
          .onfinish = () => { el.style.overflow = ''; };
      }
    }

    function leave(n, el) {
      if (!el) return;
      el.classList.add('n-exit');
      el.style.pointerEvents = 'none';
      if (calm()) return el.remove();
      const wait = isRow(n) ? (face.exitDelay || 0) : 0;
      setTimeout(() => {
        if (isRow(n)) {
          el.style.overflow = 'hidden';
          el.animate([{ height: el.offsetHeight + 'px', opacity: 1 }, { height: '0px', opacity: 0 }],
            { duration: 340, easing: 'cubic-bezier(.4,0,.2,1)', fill: 'forwards' }).onfinish = () => el.remove();
        } else {
          setTimeout(() => el.remove(), face.objectExit || 420);
        }
      }, wait);
    }

    /* -- Time: every change Luna makes is a moment that can be pulled back -- */

    const moments = [];
    const begin = () => { rec = { ops: [], inv: [] }; };
    function commit(label, extra) {
      const m = Object.assign({ label, time: clock(), ops: rec ? rec.ops : [], inv: rec ? rec.inv : [], on: true }, extra);
      rec = null;
      for (let i = moments.length - 1; i >= 0; i--) if (!moments[i].on) moments.splice(i, 1); // a new act drops the redo tail
      moments.push(m);
      face.moments(moments, m);
    }
    function back() {
      settle();
      if (holdCard) answer(false); // pulling back also drops whatever was waiting for a yes
      for (let i = moments.length - 1; i >= 0; i--) {
        const m = moments[i];
        if (m.on && !m.locked) {
          m.inv.forEach(apply);
          m.on = false;
          face.moments(moments, m);
          intent(null);
          trace('Pulled back: ' + m.label, 'journal.undo(' + (i + 1) + ')');
          // honest about the one thing undo cannot reach
          if (moments.some((x, j) => j > i && x.on && x.locked)) trace('Your calendar is back as it was. The clinic has already been told Friday.');
          cue();
          return true;
        }
      }
      return false;
    }
    function forward() {
      settle();
      const m = moments.find(x => !x.on);
      if (!m) return false;
      m.ops.forEach(apply);
      m.on = true;
      face.moments(moments, m);
      intent(null);
      trace('Brought back: ' + m.label, 'journal.redo()');
      cue();
      return true;
    }
    // tapping a moment: go to it; tapping the one you are on pulls back past it
    function tapMoment(i) {
      let last = -1;
      moments.forEach((m, j) => { if (m.on && !m.locked) last = j; });
      goTo(i === last && !moments.some(m => !m.on) ? i - 1 : i);
    }
    function goTo(i) {
      let guard = 20;
      while (guard-- && moments.some((m, j) => j > i && m.on && !m.locked)) back();
      while (guard-- && moments.some((m, j) => j <= i && !m.on)) forward();
    }

    /* -- Presence: state, words, intent, trace -- */

    let doneTimer = 0;
    function setState(s) {
      clearTimeout(doneTimer);
      const prev = E.state;
      E.state = s;
      root.dataset.state = s;
      if (face.state) face.state(s, prev);
      if (s === 'done') doneTimer = setTimeout(() => E.state === 'done' && setState('idle'), 1500);
      cue();
    }

    const trail = [];
    function trace(text, verb) {
      trail.push({ text, verb: verb || '', time: clock() });
      face.trace(trail);
    }
    const intent = v => face.intent(v);
    function mark(id) {
      E.marked = id;
      root.querySelectorAll('.marked').forEach(el => el.classList.remove('marked'));
      root.classList.toggle('has-mark', !!id);
      if (id && els.get(id)) els.get(id).classList.add('marked');
    }

    /* -- a run: timed beats that can be finished at once when you barge in -- */

    let run = null;
    function play(beats, after) {
      let i = 0, t = 0, timer = 0;
      const abs = beats.map(([dt, fn]) => [(t += dt), fn]);
      const t0 = performance.now();
      const me = {
        finish() { clearTimeout(timer); while (i < abs.length) abs[i++][1](); if (run === me) run = null; after && after(); },
      };
      (function tick() {
        const el = performance.now() - t0;
        while (i < abs.length && abs[i][0] <= el) abs[i++][1]();
        if (i < abs.length) timer = setTimeout(tick, Math.max(0, abs[i][0] - el));
        else { if (run === me) run = null; after && after(); }
      })();
      run = i < abs.length ? me : null;
      return me;
    }
    const settle = () => { if (run) run.finish(); };

    /* -- the script: two lines, and the yes that answers a hold -- */

    let lineNo = 0, holdCard = null;

    const put = (id, kind, props, parent, at) => apply({ op: 'put', id, kind, props, in: parent, at });

    const LINES = [
      {
        cue: 'What’s on my plate today?',
        match: /plate|today|day|what/i,
        script() {
          return {
            words: ['What’s', 'on', 'my', 'plate', 'today?'],
            hooks: {
              3() { // "plate": Luna already knows where this is going, and starts
                intent({ text: 'Today', soft: true });
                begin();
                put('today', 'object', { kicker: 'Tuesday 12 January', title: 'Today' });
                trace('Reading your calendar', 'calendar.list(Tue 12 Jan)');
              },
            },
          };
        },
        respond() {
          setState('working');
          intent({ text: 'Today · Tue 12 Jan' });
          play([
            [40, () => put('week', 'week', { days: WEEK(false) }, 'today')],
            [70, () => { put('cal', 'section', { label: 'Calendar' }, 'today'); trace('Four events today', 'calendar.list → 4 events · 38 ms'); }],
            [50, () => put('ev-standup', 'event', { time: '09:30', title: 'Standup', meta: '15 min' }, 'cal')],
            [55, () => put('ev-review', 'event', { time: '11:00', title: 'Design review with Maya', meta: 'Studio B' }, 'cal')],
            [55, () => put('ev-dentist', 'event', { time: '14:30', title: 'Dentist', meta: 'Dr. Okafor · Brightsmile' }, 'cal')],
            [55, () => put('ev-dinner', 'event', { time: '18:30', title: 'Dinner with Sam', meta: 'Lupa' }, 'cal')],
            [90, () => { put('todo', 'section', { label: 'To do' }, 'today'); trace('Checking your tasks', 'tasks.open() → 3 · 21 ms'); }],
            [50, () => put('t-invoice', 'task', { title: 'Send invoice to Northwind', meta: 'due today', hot: true }, 'todo')],
            [55, () => put('t-deck', 'task', { title: 'Review Priya’s deck' }, 'todo')],
            [55, () => put('t-flights', 'task', { title: 'Book flights to Lisbon' }, 'todo')],
            [90, () => { put('mail', 'section', { label: 'Waiting on you' }, 'today'); trace('Looking for mail that needs a reply', 'mail.needsReply() → 2 · 64 ms'); }],
            [50, () => put('m-maya', 'mail', { from: 'Maya Chen', title: 'Thursday or Friday for the walkthrough?' }, 'mail')],
            [55, () => put('m-hollis', 'mail', { from: 'Hollis Lettings', title: 'Boiler inspection window' }, 'mail')],
            [160, () => { put('lede', 'lede', LEDE(false), 'today', 0); trace('Summing up the day', 'compose(lede)'); }],
            [380, () => { commit('Today'); trace('Done in 1.3 s'); setState('done'); }],
          ]);
        },
      },
      {
        cue: 'Move the dentist to Thursday… no, Friday.',
        match: /dentist|move|friday|this/i,
        script() {
          const pointing = E.pointed === 'ev-dentist';
          const found = () => {
            mark('ev-dentist');
            intent({ text: 'Dentist', soft: true });
            trace('Found it: Dentist, today 14:30', pointing ? 'pointer → ev-dentist' : 'calendar.find("dentist") → 1 match');
          };
          const thursday = () => { intent({ text: 'Dentist → Thu 14 Jan', soft: true }); trace('Checking Thursday', 'calendar.free(Thu 14 Jan)'); };
          const friday = () => { intent({ text: 'Dentist → Fri 15 Jan', soft: true }); trace('Checking Friday instead', 'calendar.free(Fri 15 Jan) → 10:00'); };
          const strike = words => { const w = words.find(x => x.t === 'Thursday…'); if (w) w.struck = true; };
          return pointing
            ? {
              words: ['Move', { t: 'this', ref: 'Dentist' }, 'to', 'Thursday…', 'no,', 'Friday.'],
              hooks: { 1: found, 3: thursday, 4: strike, 5: friday },
            }
            : {
              words: ['Move', 'the', 'dentist', 'to', 'Thursday…', 'no,', 'Friday.'],
              hooks: { 2: found, 4: thursday, 5: strike, 6: friday },
            };
        },
        respond() {
          setState('working');
          intent({ text: 'Dentist → Fri 15 Jan, 10:00', was: 'Tue 14:30' });
          begin();
          play([
            [110, () => trace('Friday 10:00 is free. Moving it.', 'calendar.move(dentist → Fri 15 Jan 10:00) · 12 ms')],
            [90, () => {
              apply({ op: 'del', id: 'ev-dentist' });
              apply({ op: 'set', id: 'week', props: { days: WEEK(true) } });
              apply({ op: 'set', id: 'lede', props: LEDE(true) });
            }],
            [520, () => { commit('Dentist → Fri 10:00'); mark(null); setState('done'); }],
            [900, () => {
              holdCard = EMAIL;
              trace('Holding an email to the clinic for your yes', 'mail.draft(to: Brightsmile) · held');
              setState('hold');
              face.hold(EMAIL);
            }],
          ]);
        },
      },
    ];

    function answer(yes) {
      if (!holdCard) return;
      const card = holdCard;
      holdCard = null;
      face.hold(null, yes);
      if (!yes) { trace('Held back. Nothing was sent.'); setState('idle'); return; }
      setState('working');
      trace('Sending to ' + card.to, 'mail.send(to: ' + card.addr + ')');
      play([[620, () => {
        commit('Emailed the clinic', { locked: true });
        trace('Sent. This one cannot be pulled back.');
        setState('done');
      }]]);
    }

    /* -- hearing: words arrive as you hold the key -- */

    let utter = null, holding = false;

    function holdStart() {
      if (holding) return;
      holding = true;
      settle();                       // barge in: whatever was in flight lands at once
      if (typed) clearTyped();
      let def;
      if (holdCard) def = { script: () => ({ words: ['Send', 'it.'], hooks: {} }), respond: () => answer(true) };
      else {
        while (moments.some(m => !m.on)) forward();
        def = LINES[lineNo] || { script: () => ({ words: ['…'], hooks: {} }), respond() { trace('This prototype only knows two lines. Use ↺ in the top bar to play it again.'); setState('idle'); } };
      }
      const s = def.script();
      utter = { def, words: [], src: s.words, hooks: s.hooks || {}, i: 0, t0: performance.now(), released: false, tap: false, timer: 0 };
      setState('listening');
      face.heard([], false);
      utter.timer = setTimeout(nextWord, 70); // first word inside 100 ms
    }

    function nextWord() {
      const u = utter;
      if (!u) return;
      const w = u.src[u.i];
      u.words.push(typeof w === 'string' ? { t: w } : { ...w });
      E.amp = 1;
      const hook = u.hooks[u.i];
      if (hook) hook(u.words);
      face.heard(u.words, false);
      u.i++;
      if (u.i < u.src.length) {
        const pause = /[,…]$/.test(u.words[u.words.length - 1].t) ? 330 : 185;
        u.timer = setTimeout(nextWord, u.released && !u.tap ? 60 : pause);
      } else if (u.released) conclude();
      else u.complete = true;
    }

    function holdEnd() {
      if (!holding) return;
      holding = false;
      const u = utter;
      if (!u) return;
      u.released = true;
      u.tap = performance.now() - u.t0 < 260; // a tap means "say it for me": keep the natural pace
      if (u.complete) conclude();
    }

    function conclude() {
      const u = utter;
      utter = null;
      face.heard(u.words, true);
      if (LINES.includes(u.def)) lineNo = LINES.indexOf(u.def) + 1;
      u.def.respond();
    }

    /* -- typing: the equal fallback -- */

    let typed = '';
    function clearTyped() { typed = ''; face.typing && face.typing(null); if (E.state === 'typing') setState('idle'); }
    function submitTyped() {
      const text = typed.trim();
      typed = '';
      if (face.typing) face.typing(null);
      if (!text) return setState('idle');
      settle();
      const words = text.split(/\s+/).map(t => ({ t }));
      face.heard(words, true);
      if (holdCard) return /^(y|send|ok|do)/i.test(text) ? answer(true) : answer(false);
      while (moments.some(m => !m.on)) forward();
      const def = LINES[lineNo];
      if (def && def.match.test(text)) {
        const s = def.script();
        Object.values(s.hooks).forEach(fn => fn(s.words.map(w => (typeof w === 'string' ? { t: w } : w))));
        lineNo++;
        def.respond();
      } else {
        trace(def ? 'This prototype follows a script. Try: ' + def.cue : 'This prototype only knows two lines. Use ↺ to play it again.');
        setState('idle');
      }
    }

    /* -- direct touch: never waits on a model -- */

    function toggle(id) {
      const n = nodes.get(id);
      if (!n || n.kind !== 'task') return;
      apply({ op: 'set', id, props: { done: !n.props.done } });
    }
    const point = id => { E.pointed = id; };

    /* -- the teleprompter line in the prototype bar -- */

    function cue() {
      if (!onCue) return;
      const s = E.state;
      let text;
      const touch = matchMedia('(pointer: coarse)').matches;
      const how = touch ? 'Press and hold ' + (face.handle || 'Luna') : 'Hold Space';
      if (s === 'hold') text = 'Luna is holding. Choose Send or Not now, or ' + how.toLowerCase() + ' to say “Send it.”';
      else if (s === 'listening' || s === 'working') text = how + ' again at any time to cut in.';
      else if (s === 'typing') text = 'Enter to send, Esc to clear.';
      else if (moments.some(m => !m.on)) text = touch ? 'Tap the crossed-out moment to bring it back.' : 'Push forward (two fingers up, or ⇧⌘Z) to bring it back.';
      else if (LINES[lineNo]) text = how + ' and say: “' + LINES[lineNo].cue + '”' + (lineNo === 1 && !touch ? '  Or point at the dentist and hold Space.' : '');
      else text = (touch ? 'Tap an earlier moment to undo.' : 'Pull back with two fingers (or ⌘Z) to undo.') + ' Tick a task. ↺ plays it again.';
      onCue(text);
    }

    /* -- keys, wheel -- */

    function onKeyDown(e) {
      if (e.target.closest && e.target.closest('input, textarea')) return;
      const mod = e.metaKey || e.ctrlKey;
      if (mod && e.key.toLowerCase() === 'z') { e.preventDefault(); e.shiftKey ? forward() : back(); return; }
      if (mod || e.altKey) return;
      if (e.key === ' ' && !typed) { e.preventDefault(); if (!e.repeat) holdStart(); return; }
      if (e.key === 'Escape') {
        if (typed) clearTyped();
        else if (holdCard) answer(false);
        else if (face.sleeps && E.state !== 'asleep') { settle(); setState('asleep'); }
        return;
      }
      if (e.key === 'Enter' && typed) { e.preventDefault(); submitTyped(); return; }
      if (e.key === 'Backspace' && typed) { typed = typed.slice(0, -1); typed ? face.typing(typed) : clearTyped(); return; }
      if (e.key.length === 1 && face.typing && !holding) {
        e.preventDefault();
        settle();
        typed += e.key;
        if (E.state !== 'typing') setState('typing');
        face.typing(typed);
      }
    }
    function onKeyUp(e) { if (e.key === ' ') holdEnd(); }

    let pull = 0, pullAt = 0;
    function onWheel(e) {
      if (e.target.closest && e.target.closest('[data-scroll]')) return;
      e.preventDefault();
      const now = performance.now();
      if (now - pullAt < 650) return;       // one step per gesture
      pull += e.deltaY;
      if (Math.abs(pull) > 90) {
        (pull < 0 ? back() : forward()) || (face.nudge && face.nudge(pull < 0 ? -1 : 1));
        pull = 0;
        pullAt = now;
      }
      clearTimeout(onWheel.t);
      onWheel.t = setTimeout(() => { pull = 0; }, 180);
    }

    window.addEventListener('keydown', onKeyDown);
    window.addEventListener('keyup', onKeyUp);
    window.addEventListener('blur', holdEnd);
    root.addEventListener('wheel', onWheel, { passive: false });

    // the simulated voice level decays on its own; faces read E.amp in their own frame loops
    let alive = true;
    (function decay() { if (!alive) return; E.amp *= 0.93; requestAnimationFrame(decay); })();

    Object.assign(E, {
      holdStart, holdEnd, answer, back, forward, goTo, tapMoment, toggle, point,
      node: id => nodes.get(id), el: id => els.get(id),
      attach(f) {
        face = f;
        setState(f.sleeps ? 'asleep' : 'idle');
        face.moments(moments, null);
        face.trace(trail);
      },
      destroy() {
        alive = false;
        settle();
        clearTimeout(doneTimer);
        if (utter) clearTimeout(utter.timer);
        window.removeEventListener('keydown', onKeyDown);
        window.removeEventListener('keyup', onKeyUp);
        window.removeEventListener('blur', holdEnd);
        if (face && face.destroy) face.destroy();
      },
    });
    return E;
  }

  window.Luna = { faces: {}, createEngine, h };
})();

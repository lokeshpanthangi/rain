// sane.ai company page: the grey monsoon hills, the sample run in the hero
// and the "inside a run" steps. Plain script, no build step. The page reads
// fine without it: the hills fall back to a CSS gradient, the sample run
// shows its waiting state, and every step of a run shows at once.
(() => {
  "use strict";

  const reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)");
  const still = () => reduceMotion.matches;

  /* ---------- Hills ---------- */

  // Colours per scene, as [r, g, b]. Greys lean green, never blue.
  const SCENES = {
    dusk: {
      skyTop: [17, 18, 15],
      skyLow: [44, 46, 39],
      glow: [214, 216, 204, 0.13],
      far: [92, 96, 86],
      near: [17, 18, 15],
      mist: [196, 199, 188],
      mistAlpha: 0.1,
      horizon: 0.6,
      layers: 6,
      rain: [222, 224, 214, 0.09],
    },
    day: {
      skyTop: [201, 204, 195],
      skyLow: [232, 234, 228],
      glow: [255, 252, 238, 0.35],
      far: [176, 180, 169],
      near: [52, 56, 48],
      mist: [233, 235, 230],
      mistAlpha: 0.38,
      horizon: 0.42,
      layers: 6,
      rain: [70, 74, 64, 0.1],
    },
    night: {
      skyTop: [17, 18, 15],
      skyLow: [30, 32, 27],
      glow: [214, 216, 204, 0.08],
      far: [66, 70, 61],
      near: [14, 15, 12],
      mist: [180, 184, 172],
      mistAlpha: 0.07,
      horizon: 0.62,
      layers: 5,
      rain: [222, 224, 214, 0.07],
    },
  };

  const mix = (a, b, t) => a.map((v, i) => Math.round(v + (b[i] - v) * t));
  const rgba = (c, a) => `rgb(${c[0]} ${c[1]} ${c[2]} / ${a})`;

  // Small seeded random so the hills look the same on every visit.
  function seeded(seed) {
    let s = seed >>> 0;
    return () => {
      s = (s + 0x6d2b79f5) >>> 0;
      let t = s;
      t = Math.imul(t ^ (t >>> 15), t | 1);
      t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
      return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
    };
  }

  function noise1d(rand, size) {
    const values = Array.from({ length: size }, rand);
    return (x) => {
      const i = Math.floor(x);
      const f = x - i;
      const a = values[((i % size) + size) % size];
      const b = values[(((i + 1) % size) + size) % size];
      const u = f * f * (3 - 2 * f);
      return a + (b - a) * u;
    };
  }

  function ridgeLine(rand) {
    const n = noise1d(rand, 256);
    const off = rand() * 100;
    return (x) => {
      let v = 0;
      let amp = 0.55;
      let freq = 1;
      for (let o = 0; o < 5; o++) {
        // Folding the first octaves gives sharper crests, like real ridges.
        const s = n(x * freq + off);
        v += amp * (o < 2 ? 1 - Math.abs(s * 2 - 1) : s);
        amp *= 0.5;
        freq *= 2.1;
      }
      return v;
    };
  }

  function paintHills(ctx, w, h, scene, seed) {
    const rand = seeded(seed);
    const horizon = h * scene.horizon;

    const sky = ctx.createLinearGradient(0, 0, 0, horizon + h * 0.1);
    sky.addColorStop(0, rgba(scene.skyTop, 1));
    sky.addColorStop(1, rgba(scene.skyLow, 1));
    ctx.fillStyle = sky;
    ctx.fillRect(0, 0, w, h);

    const glow = ctx.createRadialGradient(w * 0.5, horizon, 0, w * 0.5, horizon, Math.max(w, h) * 0.6);
    glow.addColorStop(0, rgba(scene.glow, scene.glow[3]));
    glow.addColorStop(1, rgba(scene.glow, 0));
    ctx.fillStyle = glow;
    ctx.fillRect(0, 0, w, h);

    for (let l = 0; l < scene.layers; l++) {
      const t = l / (scene.layers - 1);
      const line = ridgeLine(rand);
      const base = horizon + (h - horizon) * (0.04 + t * 0.62);
      const amp = h * (0.16 - t * 0.06);
      const scale = 2.2 + t * 1.6;
      const colour = mix(scene.far, scene.near, Math.pow(t, 0.8));

      ctx.beginPath();
      ctx.moveTo(0, h);
      for (let x = 0; x <= w + 8; x += 8) {
        ctx.lineTo(x, base - line((x / w) * scale) * amp);
      }
      ctx.lineTo(w, h);
      ctx.closePath();
      ctx.fillStyle = rgba(colour, 1);
      ctx.fill();

      // Mist settles in the valley in front of each ridge.
      const mistTop = base - amp * 0.35;
      const mist = ctx.createLinearGradient(0, mistTop, 0, base + amp * 0.55);
      mist.addColorStop(0, rgba(scene.mist, 0));
      mist.addColorStop(0.55, rgba(scene.mist, scene.mistAlpha * (1 - t * 0.6)));
      mist.addColorStop(1, rgba(scene.mist, 0));
      ctx.fillStyle = mist;
      ctx.fillRect(0, mistTop, w, amp * 0.9);
    }
  }

  function makeHills(canvas) {
    const scene = SCENES[canvas.dataset.ridges] || SCENES.dusk;
    const seed = canvas.dataset.ridges === "day" ? 7 : canvas.dataset.ridges === "night" ? 23 : 3;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const base = document.createElement("canvas");
    const baseCtx = base.getContext("2d");
    let w = 0;
    let h = 0;
    let dpr = 1;
    let drops = [];
    let clouds = [];
    let frame = 0;
    let visible = false;
    let last = 0;

    function size() {
      const rect = canvas.getBoundingClientRect();
      if (rect.width < 2 || rect.height < 2) return;
      dpr = Math.min(window.devicePixelRatio || 1, 1.5);
      w = rect.width;
      h = rect.height;
      for (const c of [canvas, base]) {
        c.width = Math.round(w * dpr);
        c.height = Math.round(h * dpr);
      }
      baseCtx.setTransform(dpr, 0, 0, dpr, 0, 0);
      paintHills(baseCtx, w, h, scene, seed);

      const rand = seeded(seed + 99);
      drops = Array.from({ length: Math.round(w / 9) }, () => ({
        x: rand() * w,
        y: rand() * h,
        len: 10 + rand() * 18,
        speed: 380 + rand() * 320,
      }));
      clouds = Array.from({ length: 5 }, (_, i) => ({
        x: rand() * w,
        y: h * scene.horizon + (h - h * scene.horizon) * (0.1 + i * 0.13),
        r: w * (0.18 + rand() * 0.2),
        speed: 6 + rand() * 10,
      }));
      draw(0);
    }

    function draw(dt) {
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.drawImage(base, 0, 0);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

      for (const c of clouds) {
        c.x += c.speed * dt;
        if (c.x - c.r > w) c.x = -c.r;
        const g = ctx.createRadialGradient(c.x, c.y, 0, c.x, c.y, c.r);
        g.addColorStop(0, rgba(scene.mist, scene.mistAlpha * 0.7));
        g.addColorStop(1, rgba(scene.mist, 0));
        ctx.fillStyle = g;
        ctx.fillRect(c.x - c.r, c.y - c.r * 0.4, c.r * 2, c.r * 0.8);
      }

      if (still()) return;
      ctx.strokeStyle = rgba(scene.rain, scene.rain[3]);
      ctx.lineWidth = 1;
      ctx.beginPath();
      for (const d of drops) {
        d.y += d.speed * dt;
        d.x += d.speed * dt * 0.12;
        if (d.y > h) {
          d.y = -d.len;
          d.x = Math.random() * w;
        }
        ctx.moveTo(d.x, d.y);
        ctx.lineTo(d.x + d.len * 0.12, d.y + d.len);
      }
      ctx.stroke();
    }

    function loop(now) {
      const dt = last ? Math.min((now - last) / 1000, 0.05) : 0;
      last = now;
      draw(dt);
      frame = requestAnimationFrame(loop);
    }

    function start() {
      if (frame || still() || !visible || document.hidden) return;
      last = 0;
      frame = requestAnimationFrame(loop);
    }

    function stop() {
      cancelAnimationFrame(frame);
      frame = 0;
    }

    new ResizeObserver(size).observe(canvas);
    new IntersectionObserver((entries) => {
      visible = entries[0].isIntersecting;
      if (visible) start();
      else stop();
    }).observe(canvas);
    document.addEventListener("visibilitychange", () => (document.hidden ? stop() : start()));
    reduceMotion.addEventListener("change", () => {
      stop();
      draw(0);
      start();
    });
  }

  document.querySelectorAll("[data-ridges]").forEach(makeHills);

  /* ---------- The sample run in the hero ---------- */

  function makeConsole(el) {
    const typed = el.querySelector("[data-type]");
    const steps = [...el.querySelectorAll("[data-cstep]")];
    const buttons = el.querySelector("[data-console-buttons]");
    const yes = el.querySelector("[data-console-yes]");
    const no = el.querySelector("[data-console-no]");
    const state = el.querySelector("[data-console-state]");
    const result = el.querySelector("[data-console-result]");
    const replay = el.querySelector("[data-console-replay]");
    const text = typed.dataset.type;
    let timers = [];

    const later = (ms, fn) => timers.push(setTimeout(fn, ms));
    const clear = () => {
      timers.forEach(clearTimeout);
      timers = [];
    };

    function setState(name, label) {
      el.dataset.state = name;
      state.textContent = label;
    }

    function waiting() {
      steps.forEach((s) => s.classList.add("is-shown"));
      typed.classList.remove("is-typing");
      typed.textContent = text;
      setState("waiting", "Waits for you");
      buttons.hidden = false;
    }

    function play() {
      clear();
      result.textContent = "";
      replay.hidden = true;
      buttons.hidden = true;
      if (still()) {
        el.classList.remove("is-playing");
        waiting();
        return;
      }
      el.classList.add("is-playing");
      steps.forEach((s) => s.classList.remove("is-shown"));
      setState("working", "Working");
      typed.textContent = "";
      typed.classList.add("is-typing");
      let t = 300;
      for (let i = 1; i <= text.length; i++) {
        later(t, () => (typed.textContent = text.slice(0, i)));
        t += 26 + (text[i - 1] === " " ? 30 : 0);
      }
      later(t + 200, () => typed.classList.remove("is-typing"));
      t += 700;
      steps.forEach((s, i) => {
        later(t, () => s.classList.add("is-shown"));
        t += i === steps.length - 2 ? 1100 : 900;
      });
      later(t - 600, waiting);
    }

    function finish(name, label, message) {
      clear();
      setState(name, label);
      buttons.hidden = true;
      result.textContent = message;
      replay.hidden = false;
      replay.focus();
    }

    yes.addEventListener("click", () =>
      finish("done", "Done", "Paid ₹1,240. rAIn noted that this amount is normal for you, so next month takes fewer steps."),
    );
    no.addEventListener("click", () => finish("held", "Held", "Held. Nothing was paid, and the bill stays on your list."));
    replay.addEventListener("click", () => {
      play();
      (still() ? yes : el).focus();
    });

    // Show the waiting state at once, then play the run when it comes into view.
    waiting();
    const seen = new IntersectionObserver((entries) => {
      if (entries[0].isIntersecting) {
        seen.disconnect();
        if (!still()) play();
      }
    }, { threshold: 0.4 });
    seen.observe(el);
  }

  document.querySelectorAll("[data-console]").forEach(makeConsole);

  /* ---------- Inside a run ---------- */

  function makeRun(panel) {
    const tabs = [...panel.querySelectorAll('[role="tab"]')];
    const cards = tabs.map((t) => document.getElementById(t.getAttribute("aria-controls")));
    const STEP_MS = 6000;
    let current = 0;
    let timer = 0;
    let auto = !still();
    let visible = false;

    panel.style.setProperty("--run-step-ms", `${STEP_MS}ms`);

    function select(i, focus) {
      current = (i + tabs.length) % tabs.length;
      tabs.forEach((t, n) => {
        const on = n === current;
        t.setAttribute("aria-selected", String(on));
        t.tabIndex = on ? 0 : -1;
        cards[n].hidden = !on;
      });
      if (focus) tabs[current].focus();
      schedule();
    }

    function schedule() {
      clearTimeout(timer);
      panel.classList.remove("is-auto");
      if (!auto || !visible || still()) return;
      void panel.offsetWidth; // restart the progress bar
      panel.classList.add("is-auto");
      timer = setTimeout(() => select(current + 1, false), STEP_MS);
    }

    function stopAuto() {
      auto = false;
      schedule();
    }

    tabs.forEach((t, i) => {
      t.addEventListener("click", () => {
        stopAuto();
        select(i, false);
      });
      t.addEventListener("keydown", (e) => {
        const moves = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 };
        let next = null;
        if (e.key in moves) next = current + moves[e.key];
        else if (e.key === "Home") next = 0;
        else if (e.key === "End") next = tabs.length - 1;
        if (next === null) return;
        e.preventDefault();
        stopAuto();
        select(next, true);
      });
    });
    panel.addEventListener("focusin", stopAuto);

    new IntersectionObserver((entries) => {
      visible = entries[0].isIntersecting;
      schedule();
    }, { threshold: 0.35 }).observe(panel);

    select(0, false);
  }

  document.querySelectorAll("[data-run]").forEach(makeRun);
})();

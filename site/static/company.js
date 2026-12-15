// sane.ai home page: the grey monsoon hills, the ask box that types sample
// asks, and the three steps of "Inside a run". Plain script, no build step.
// The page reads fine without it: the hills fall back to CSS gradients, the
// ask box shows one sample, and every step stays open.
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
    // Light, layered ridges in rain cloud, behind the "Inside a run" cards.
    mist: {
      skyTop: [176, 180, 170],
      skyLow: [214, 216, 208],
      glow: [236, 236, 226, 0.35],
      far: [160, 164, 154],
      near: [64, 67, 59],
      mist: [228, 230, 222],
      mistAlpha: 0.45,
      horizon: 0.3,
      layers: 7,
      rain: [250, 250, 245, 0.12],
    },
    // A warm break in the cloud at first light, behind the quote.
    dawn: {
      skyTop: [24, 25, 21],
      skyLow: [104, 88, 58],
      glow: [240, 196, 120, 0.32],
      far: [96, 84, 62],
      near: [16, 17, 14],
      mist: [214, 190, 150],
      mistAlpha: 0.12,
      horizon: 0.55,
      layers: 6,
      rain: [235, 225, 205, 0.06],
    },
  };

  const SEEDS = { dusk: 3, night: 23, mist: 11, dawn: 7 };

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
    const seed = SEEDS[canvas.dataset.ridges] || 3;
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

  /* ---------- Ask box ---------- */

  // Types each sample ask, waits, clears it and types the next. Stops while
  // the box is off screen, and stays on the first sample for reduced motion.
  function makeTyper(el) {
    const lines = (el.dataset.lines || "").split("|").filter(Boolean);
    if (lines.length < 2) return;
    let line = 0;
    let pos = lines[0].length;
    let typing = false;
    let timer = 0;
    let visible = false;

    function tick() {
      timer = 0;
      if (still() || !visible || document.hidden) return;
      let wait;
      if (typing) {
        pos += 1;
        wait = 38;
        if (pos >= lines[line].length) {
          typing = false;
          wait = 2600;
        }
      } else {
        pos = Math.max(0, pos - 2);
        wait = 16;
        if (pos === 0) {
          line = (line + 1) % lines.length;
          typing = true;
          wait = 400;
        }
      }
      el.textContent = lines[line].slice(0, pos);
      timer = setTimeout(tick, wait);
    }

    function start() {
      if (!timer) timer = setTimeout(tick, 2400);
    }

    new IntersectionObserver((entries) => {
      visible = entries[0].isIntersecting;
      if (visible) start();
    }).observe(el);
    document.addEventListener("visibilitychange", () => !document.hidden && visible && start());
  }

  document.querySelectorAll("[data-typer]").forEach(makeTyper);

  /* ---------- Inside a run ---------- */

  // The run panel pins in the middle of the screen and the scroll through
  // its tall wrapper moves it from step 1 to step 2 to step 3, like slides:
  // only the inside of the panel changes. Where the screen is short, or
  // motion is reduced, it does not pin: every step stays open and the one in
  // the middle of the screen gets the green line and its card.
  function makeRun(root) {
    const items = [...root.querySelectorAll("[data-step]")];
    const cards = [...root.querySelectorAll("[data-card]")];
    if (!items.length) return;

    const wrap = root.closest("[data-run-wrap]");
    const tall = window.matchMedia("(min-height: 560px)");
    let pinned = false;
    let dots = null;
    let count = null;
    let at = -1;

    function show(i) {
      if (i === at) return;
      at = i;
      const mark = (el, n) => {
        el.classList.toggle("is-open", n === i);
        el.classList.toggle("is-past", n < i);
      };
      items.forEach(mark);
      cards.forEach((card, n) => {
        card.classList.toggle("is-shown", n === i);
        card.classList.toggle("is-past", n < i);
      });
      if (dots) {
        dots.querySelectorAll("button").forEach((dot, n) => {
          dot.classList.toggle("is-on", n === i);
          dot.setAttribute("aria-current", n === i ? "step" : "false");
        });
        count.textContent = `${i + 1} / ${items.length}`;
      }
    }

    function stickyTop() {
      return parseFloat(getComputedStyle(root).top) || 84;
    }

    // Where the page has to be for step i to sit in the middle of its share.
    function scrollFor(i) {
      const box = wrap.getBoundingClientRect();
      const travel = box.height - root.offsetHeight;
      return window.scrollY + box.top - stickyTop() + travel * (i + 0.5) / items.length;
    }

    if (wrap && CSS.supports("position", "sticky")) {
      dots = document.createElement("div");
      dots.className = "k-run-dots";
      items.forEach((item, n) => {
        const dot = document.createElement("button");
        dot.type = "button";
        const head = item.querySelector(".k-stephead");
        dot.setAttribute("aria-label", `Step ${n + 1}: ${head ? head.textContent.replace(/^\s*\d+/, "").trim() : ""}`);
        dot.addEventListener("click", () => {
          window.scrollTo({ top: scrollFor(n), behavior: still() ? "auto" : "smooth" });
        });
        dots.appendChild(dot);
      });
      count = document.createElement("span");
      count.className = "k-run-count";
      count.setAttribute("aria-hidden", "true");
      dots.appendChild(count);
      root.querySelector(".k-steps").after(dots);
    }

    let ticking = false;
    function fromScroll() {
      ticking = false;
      if (!pinned) return;
      const box = wrap.getBoundingClientRect();
      const travel = box.height - root.offsetHeight;
      const done = Math.min(1, Math.max(0, (stickyTop() - box.top) / Math.max(1, travel)));
      show(Math.min(items.length - 1, Math.floor(done * items.length)));
    }

    function mode() {
      pinned = Boolean(dots) && tall.matches && !still();
      if (wrap) wrap.classList.toggle("is-pinned", pinned);
      if (!pinned) {
        items.forEach((item) => item.classList.remove("is-past"));
        cards.forEach((card) => card.classList.remove("is-past"));
      }
      at = -1;
      if (pinned) fromScroll();
      else show(Math.max(0, items.findIndex((item) => item.classList.contains("is-open"))));
    }

    window.addEventListener("scroll", () => {
      if (pinned && !ticking) {
        ticking = true;
        requestAnimationFrame(fromScroll);
      }
    }, { passive: true });
    window.addEventListener("resize", () => pinned && fromScroll(), { passive: true });
    if (tall.addEventListener) tall.addEventListener("change", mode);
    if (reduceMotion.addEventListener) reduceMotion.addEventListener("change", mode);

    if ("IntersectionObserver" in window) {
      const watch = new IntersectionObserver((entries) => {
        if (pinned) return;
        entries.forEach((entry) => {
          if (entry.isIntersecting) show(items.indexOf(entry.target));
        });
      }, { rootMargin: "-45% 0px -45% 0px" });
      items.forEach((item) => watch.observe(item));
    }
    show(0);
    mode();
  }

  document.querySelectorAll("[data-run]").forEach(makeRun);

  /* ---------- Cards that move: Memory and Routines ---------- */

  // Each card rests on its finished picture. When it first comes into view
  // it plays (the memory map pops out note by note, the routine week starts
  // walking), and it pauses while off screen. Never for reduced motion.
  // Memory and Routines: the motion plays once, the first time the card is
  // well in view, then the card stays on its finished picture.
  function makePlay(card) {
    if (!("IntersectionObserver" in window) || still()) return;
    const counter = card.querySelector(".k-mem-count");
    const notes = card.querySelectorAll(".k-tree-notes li").length;
    const label = (n) => `${n} ${n === 1 ? "note" : "notes"}`;
    card.classList.add("is-ready");
    if (counter) counter.textContent = label(0);
    const seen = new IntersectionObserver((entries) => {
      if (!entries.some((entry) => entry.isIntersecting)) return;
      seen.disconnect();
      card.classList.add("is-live");
      if (counter) {
        for (let n = 1; n <= notes; n += 1) {
          setTimeout(() => { counter.textContent = label(n); }, 560 + n * 130);
        }
      }
    }, { threshold: 0.45 });
    seen.observe(card);
    reduceMotion.addEventListener("change", () => {
      if (!still()) return;
      seen.disconnect();
      card.classList.remove("is-ready", "is-live");
      if (counter) counter.textContent = label(notes);
    });
  }

  document.querySelectorAll("[data-play]").forEach(makePlay);

  // The RAIN film: the pill and the poster start it, with sound; when it
  // ends the poster and the pill come back. Nothing loads before a press.
  function setUpFilm(fig) {
    var video = fig.querySelector(".film-video");
    var button = fig.querySelector(".film-play");
    var label = fig.querySelector(".film-play-text");
    if (!video || !button) return;
    video.removeAttribute("controls");
    button.hidden = false;
    function play() {
      fig.classList.add("is-playing");
      button.hidden = true;
      video.setAttribute("controls", "");
      var started = video.play();
      if (started && started.catch) started.catch(function () {});
    }
    button.addEventListener("click", play);
    video.addEventListener("click", function () {
      if (!fig.classList.contains("is-playing")) play();
    });
    video.addEventListener("ended", function () {
      if (document.fullscreenElement && document.exitFullscreen) document.exitFullscreen();
      fig.classList.remove("is-playing");
      video.removeAttribute("controls");
      video.load();
      if (label) label.textContent = "Watch again";
      button.hidden = false;
    });
  }

  document.querySelectorAll("[data-film]").forEach(setUpFilm);
})();

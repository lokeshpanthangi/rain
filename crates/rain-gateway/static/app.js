// rAIn home page motion. Plain JavaScript, no build step, no libraries.
// Everything here is decoration: the page reads fine without it, and
// prefers-reduced-motion turns all of it off.
{
  const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;

  // ---- 1. Reveal sections as they scroll into view ----
  const reveals = document.querySelectorAll(".reveal, [data-brief]");
  if (calm || !("IntersectionObserver" in window)) {
    reveals.forEach((el) => el.classList.add("in"));
  } else {
    const revealer = new IntersectionObserver((entries) => {
      for (const e of entries) {
        if (e.isIntersecting) { e.target.classList.add("in"); revealer.unobserve(e.target); }
      }
    }, { rootMargin: "0px 0px -10% 0px" });
    reveals.forEach((el) => revealer.observe(el));
  }

  // ---- 2. A soft light that follows the pointer over value cards ----
  for (const card of document.querySelectorAll(".value")) {
    card.addEventListener("pointermove", (e) => {
      const r = card.getBoundingClientRect();
      card.style.setProperty("--mx", `${e.clientX - r.left}px`);
      card.style.setProperty("--my", `${e.clientY - r.top}px`);
    });
  }

  // ---- 3. Rain on the hero that parts around the pointer and splashes at the bottom ----
  const hero = document.querySelector("[data-hero]");
  const canvas = hero && hero.querySelector(".rain-canvas");
  if (canvas && !calm) {
    const ctx = canvas.getContext("2d");
    const pointer = { x: -9999, y: -9999 };
    let drops = [], splashes = [], w = 0, h = 0, running = false, frame = 0;

    const resize = () => {
      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      w = canvas.clientWidth; h = canvas.clientHeight;
      canvas.width = w * dpr; canvas.height = h * dpr;
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      const count = Math.min(170, Math.round(w / 9));
      drops = Array.from({ length: count }, () => newDrop(true));
    };
    const newDrop = (anywhere) => ({
      x: Math.random() * w,
      y: anywhere ? Math.random() * h : -20 - Math.random() * 80,
      len: 10 + Math.random() * 22,
      speed: 4 + Math.random() * 6,
      drift: 0,
      alpha: 0.15 + Math.random() * 0.35,
    });
    const tick = () => {
      if (!running) return;
      ctx.clearRect(0, 0, w, h);
      ctx.lineWidth = 1.1; ctx.lineCap = "round";
      for (const d of drops) {
        // Drops near the pointer are pushed sideways, as if by an umbrella.
        const dx = d.x - pointer.x, dy = d.y - pointer.y;
        const dist = Math.hypot(dx, dy);
        if (dist < 110) d.drift += (dx / (dist || 1)) * (110 - dist) * 0.012;
        d.drift *= 0.92;
        d.x += d.drift; d.y += d.speed;
        ctx.strokeStyle = `rgba(150,180,255,${d.alpha})`;
        ctx.beginPath(); ctx.moveTo(d.x, d.y); ctx.lineTo(d.x - d.drift * 2, d.y - d.len); ctx.stroke();
        if (d.y > h * 0.86) {
          if (Math.random() < 0.35) splashes.push({ x: d.x, y: d.y, r: 1, a: 0.5 });
          Object.assign(d, newDrop(false));
        }
      }
      // Ripples where the rain lands
      for (const s of splashes) {
        s.r += 0.9; s.a *= 0.94;
        ctx.strokeStyle = `rgba(140,160,255,${s.a})`;
        ctx.beginPath(); ctx.ellipse(s.x, s.y, s.r * 2.2, s.r * 0.6, 0, 0, Math.PI * 2); ctx.stroke();
      }
      splashes = splashes.filter((s) => s.a > 0.03);
      frame = requestAnimationFrame(tick);
    };
    const start = () => { if (!running) { running = true; frame = requestAnimationFrame(tick); } };
    const stop = () => { running = false; cancelAnimationFrame(frame); };

    hero.addEventListener("pointermove", (e) => {
      const r = canvas.getBoundingClientRect();
      pointer.x = e.clientX - r.left; pointer.y = e.clientY - r.top;
    });
    hero.addEventListener("pointerleave", () => { pointer.x = pointer.y = -9999; });
    const heroWatch = new ResizeObserver(resize);
    heroWatch.observe(canvas);
    // Only animate while the hero is on screen and the tab is visible.
    const heroSeen = new IntersectionObserver(([e]) => (e.isIntersecting ? start() : stop()));
    heroSeen.observe(hero);
    document.addEventListener("visibilitychange", () => (document.hidden ? stop() : start()));
  }

  // ---- 4. The live demo: type a request, plan, use tools, ask for a yes, answer ----
  const demo = document.querySelector("[data-demo]");
  if (demo && !calm) {
    const typed = demo.querySelector("[data-typed]");
    const run = demo.querySelector("[data-run]");
    const answer = demo.querySelector("[data-answer]");
    const model = demo.querySelector("[data-model]");
    const send = demo.querySelector(".send");
    // Example runs with made-up data. Each step: [kind, text]. kind "ask" waits for a yes.
    const runs = [
      {
        ask: "Move my gym to the evening and tell me what's due this week",
        strong: false,
        steps: [
          ["plan", "Find the gym booking, then check this week's bills and deadlines"],
          ["tool", "Calendar: gym moved from 6:00 AM to 6:30 PM on Saturday"],
          ["tool", "Mail: power bill due Friday, rent due Monday"],
          ["ask", "Tell the gym about the new time?"],
        ],
        answer: "Your gym is now 6:30 PM on Saturday. Due this week: the power bill on Friday and rent on Monday.",
      },
      {
        ask: "Plan a quiet Sunday in Hyderabad with my sister, under 2,000 rupees",
        strong: true,
        steps: [
          ["plan", "This needs a real plan, so rAIn switches to the stronger model"],
          ["tool", "Notes: your sister likes old cafés and bookshops"],
          ["tool", "Web: three cafés and a bookshop near each other, opening hours checked"],
          ["ask", "Book a table for two at 11 AM?"],
          ["learn", "Saved: Sunday plans with your sister, budget around 2,000 rupees"],
        ],
        answer: "Breakfast at 11, the bookshop after, and a slow walk home. About 1,600 rupees for two.",
      },
      {
        ask: "Every morning, tell me if any bill is due within three days",
        strong: false,
        steps: [
          ["plan", "Make a routine that checks bills each morning at 7:30"],
          ["tool", "Routine: a plain check runs first, the model wakes only if a bill is close"],
          ["learn", "Saved: you want bill reminders three days ahead"],
        ],
        answer: "Done. You'll get one short note at 7:30 on mornings when a bill is close, and nothing otherwise.",
      },
    ];
    const label = { plan: "Plan", tool: "Tool", ask: "Your yes", learn: "Learn" };
    const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
    let visible = false;
    const waitVisible = async () => { while (!visible || document.hidden) await sleep(300); };

    const stepRow = (kind, text) => {
      const li = document.createElement("li");
      li.className = "run-step is-active";
      const tag = document.createElement("span");
      tag.className = `tag tag-${kind}`; tag.textContent = label[kind];
      const body = document.createElement("span"); body.textContent = text;
      const end = document.createElement("span");
      if (kind === "ask") { end.className = "approve"; end.textContent = "Approve"; li.classList.replace("is-active", "is-wait"); }
      else { end.className = "status"; end.textContent = "working"; }
      li.append(tag, body, end);
      return li;
    };

    const play = async () => {
      for (let i = 0; ; i = (i + 1) % runs.length) {
        const r = runs[i];
        await waitVisible();
        run.replaceChildren(); answer.classList.add("is-hidden");
        model.textContent = "Fast model"; model.classList.remove("is-strong");
        typed.textContent = "";
        for (const ch of r.ask) { typed.textContent += ch; await sleep(28 + Math.random() * 40); }
        send.classList.add("is-hot"); await sleep(450); send.classList.remove("is-hot");
        if (r.strong) { model.textContent = "Strong model"; model.classList.add("is-strong"); }
        for (const [kind, text] of r.steps) {
          await waitVisible();
          const li = stepRow(kind, text);
          run.append(li);
          if (kind === "ask") {
            await sleep(1700);
            li.classList.replace("is-wait", "is-approved");
            li.lastChild.textContent = "Approved";
            await sleep(500);
          } else {
            await sleep(1000 + Math.random() * 500);
            li.classList.replace("is-active", "is-done");
            li.lastChild.textContent = "done";
          }
        }
        answer.textContent = r.answer;
        answer.classList.remove("is-hidden");
        await sleep(4500);
      }
    };
    const demoSeen = new IntersectionObserver(([e]) => { visible = e.isIntersecting; });
    demoSeen.observe(demo);
    play();
  }
}

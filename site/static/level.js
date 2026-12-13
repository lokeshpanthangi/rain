// The spirit level in the sane.ai hero. Plain script, no libraries.
//
// Move a pointer across the hero (or drag across the level on a touch
// screen) and the level tips toward it; the bubble slides to the high end.
// Leave it alone and it always settles back to level. With reduced motion,
// or without JavaScript, the level simply sits still at zero.
(() => {
  "use strict";

  const host = document.querySelector("[data-level]");
  const hero = document.querySelector("[data-level-hero]");
  if (!host || !hero) return;

  const tilt = host.querySelector("[data-level-tilt]");
  const bubble = host.querySelector("[data-level-bubble]");
  const readout = host.querySelector("[data-level-readout]");
  const hint = document.querySelector("[data-level-hint]");
  const reduce = window.matchMedia("(prefers-reduced-motion: reduce)");
  const finePointer = window.matchMedia("(hover: hover) and (pointer: fine)");

  if (reduce.matches) return;

  const MAX_DEG = 3.2; // how far the level tips at the edge of the hero
  const TRAVEL = 122; // how far the bubble can slide either way (SVG units)
  const CX = 600; // centre of the level in SVG units
  const BY = 79; // bubble centre height
  const SETTLE_AFTER = 1400; // ms without input before it rights itself

  // Two damped springs: the level is firm, the bubble lags and wobbles a bit.
  const level = { x: 0, v: 0, k: 46, z: 0.72 };
  const drop = { x: 0, v: 0, k: 26, z: 0.42 };
  let target = 0;
  let visible = true;
  let frame = 0;
  let last = 0;
  let idle = 0;

  function step(s, goal, dt) {
    const c = 2 * s.z * Math.sqrt(s.k);
    const a = s.k * (goal - s.x) - c * s.v;
    s.v += a * dt;
    s.x += s.v * dt;
  }

  function draw() {
    tilt.setAttribute("transform", `rotate(${level.x.toFixed(3)} ${CX} 88)`);
    // The bubble stretches a little when it moves fast, like a real one.
    const stretch = 1 + Math.min(Math.abs(drop.v) / 900, 0.18);
    bubble.setAttribute(
      "transform",
      `translate(${(CX + drop.x).toFixed(2)} ${BY}) scale(${stretch.toFixed(3)} ${(1 / stretch).toFixed(3)}) translate(${-CX} ${-BY})`
    );
    if (readout) {
      const deg = Math.abs(level.x) < 0.05 ? 0 : level.x;
      readout.textContent = `${deg.toFixed(1)}°`;
    }
  }

  function tick(now) {
    const dt = Math.min((now - (last || now)) / 1000, 1 / 30);
    last = now;
    step(level, target, dt);
    // Positive angle tips the right end down, so the bubble runs left.
    step(drop, (-level.x / MAX_DEG) * TRAVEL, dt);
    draw();
    const resting =
      Math.abs(level.x - target) < 0.002 && Math.abs(level.v) < 0.002 &&
      Math.abs(drop.v) < 0.05 && Math.abs(drop.x + (target / MAX_DEG) * TRAVEL) < 0.05;
    if (resting || !visible) {
      frame = 0;
      last = 0;
      return;
    }
    frame = requestAnimationFrame(tick);
  }

  function wake() {
    if (!frame && visible) frame = requestAnimationFrame(tick);
  }

  function aim(clientX) {
    const box = host.getBoundingClientRect();
    const half = Math.min(box.width, window.innerWidth) / 2;
    const t = (clientX - (box.left + box.width / 2)) / half;
    target = Math.max(-1, Math.min(1, t)) * MAX_DEG;
    wake();
    clearTimeout(idle);
    idle = setTimeout(rest, SETTLE_AFTER);
  }

  function rest() {
    target = 0;
    wake();
  }

  // Mouse and pen: anywhere over the hero. Touch: only while dragging on the
  // level itself, so scrolling the page is never taken over.
  hero.addEventListener("pointermove", (e) => {
    if (e.pointerType === "touch") return;
    aim(e.clientX);
  });
  hero.addEventListener("pointerleave", (e) => {
    if (e.pointerType !== "touch") rest();
  });
  host.addEventListener("pointerdown", (e) => {
    if (e.pointerType === "touch") aim(e.clientX);
  });
  host.addEventListener("pointermove", (e) => {
    if (e.pointerType === "touch") aim(e.clientX);
  }, { passive: true });
  host.addEventListener("pointerup", rest);
  host.addEventListener("pointercancel", rest);

  if ("IntersectionObserver" in window) {
    new IntersectionObserver((entries) => {
      visible = entries[0].isIntersecting;
      if (visible) wake();
    }).observe(host);
  }

  host.classList.add("is-live");
  if (hint) {
    hint.textContent = finePointer.matches
      ? "Move your pointer across the page. It always comes back to level."
      : "Drag across the level. It always comes back to level.";
    hint.hidden = false;
  }

  // One small moment on arrival: the level starts a little off and settles.
  level.x = -2.4;
  drop.x = (2.4 / MAX_DEG) * TRAVEL;
  draw();
  setTimeout(wake, 350);

  reduce.addEventListener("change", () => {
    if (!reduce.matches) return;
    target = 0;
    level.x = level.v = drop.x = drop.v = 0;
    draw();
  });
})();

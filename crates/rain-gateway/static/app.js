// rAIn page behaviour. Plain JavaScript, no build step, no libraries.
// The page reads fine without this file: the sample run is in the HTML,
// finished and approved. With it, the run plays in step by step when it
// comes into view and waits for the visitor to press Approve or Not now.
// prefers-reduced-motion shows each state at once, with no animation.

(() => {
  "use strict";

  const reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)");
  const demo = document.querySelector("[data-demo]");
  if (!demo) return;

  const steps = [...demo.querySelectorAll(".step")];
  const ask = demo.querySelector("[data-ask]");
  const askActions = demo.querySelector("[data-ask-actions]");
  const askState = demo.querySelector("[data-ask-state]");
  const approveBtn = demo.querySelector("[data-approve]");
  const holdBtn = demo.querySelector("[data-hold]");
  const approved = demo.querySelector('[data-answer="approved"]');
  const held = demo.querySelector('[data-answer="held"]');
  const replay = demo.querySelector("[data-replay]");
  const status = demo.querySelector("[data-status]");

  const STEP_WORK_MS = 700;
  const STEP_GAP_MS = 160;
  let timers = [];

  const later = (fn, ms) => timers.push(window.setTimeout(fn, ms));

  function clearTimers() {
    timers.forEach((t) => window.clearTimeout(t));
    timers = [];
  }

  function reset() {
    clearTimers();
    for (const s of steps) {
      s.classList.remove("is-done", "is-wait", "is-approved", "is-held", "is-working", "is-entering");
      s.classList.add("is-pending");
    }
    approved.hidden = true;
    held.hidden = true;
    askActions.hidden = false;
    askState.textContent = "";
    replay.hidden = true;
    status.textContent = "";
  }

  function showAsk(focusApprove) {
    ask.classList.remove("is-pending");
    ask.classList.add("is-wait");
    if (!reduceMotion.matches) ask.classList.add("is-entering");
    status.textContent = "rAIn is waiting for your yes: move the booking and send the note to Arjun?";
    if (focusApprove) approveBtn.focus({ preventScroll: true });
  }

  function play(focusApprove = false) {
    reset();
    if (reduceMotion.matches) {
      for (const s of steps) {
        if (s === ask) continue;
        s.classList.remove("is-pending");
        s.classList.add("is-done");
      }
      showAsk(focusApprove);
      return;
    }
    let t = 0;
    for (const s of steps) {
      if (s === ask) {
        later(() => showAsk(focusApprove), t);
        break;
      }
      later(() => {
        s.classList.remove("is-pending");
        s.classList.add("is-entering", "is-working");
      }, t);
      t += STEP_WORK_MS;
      later(() => {
        s.classList.remove("is-working");
        s.classList.add("is-done");
      }, t);
      t += STEP_GAP_MS;
    }
  }

  function finish(answer, stateClass, stateText, spoken) {
    ask.classList.remove("is-wait", "is-entering");
    ask.classList.add(stateClass);
    askActions.hidden = true;
    askState.textContent = stateText;
    answer.hidden = false;
    answer.classList.remove("is-entering");
    if (!reduceMotion.matches) {
      void answer.offsetWidth; // restart the entrance animation
      answer.classList.add("is-entering");
    }
    replay.hidden = false;
    status.textContent = spoken;
    replay.focus({ preventScroll: true });
  }

  approveBtn.addEventListener("click", () =>
    finish(approved, "is-approved", "Approved", "Approved. " + approved.textContent),
  );
  holdBtn.addEventListener("click", () =>
    finish(held, "is-held", "Not sent", held.textContent),
  );
  replay.addEventListener("click", () => play(true));

  // Play once, when most of the panel is on screen.
  reset();
  if ("IntersectionObserver" in window) {
    const io = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) {
          io.disconnect();
          play();
        }
      },
      { threshold: 0.35 },
    );
    io.observe(demo);
  } else {
    play();
  }
})();

// RAIN's product page (/rain/): the typeable demo phone, the scroll
// animations and the theme switch. The page reads fine without this file:
// every block shows, the run line is full, and the demo input says to turn
// on JavaScript.
//
// The demo is scripted. Nothing a visitor types is sent anywhere; the
// replies are picked from a few written examples below.

(function () {
  "use strict";

  var reduce = window.matchMedia("(prefers-reduced-motion: reduce)");

  // ---------- Scroll: reveal, progress, the run line, the top bar ----------

  function setUpScroll() {
    var groups = new Map();
    document.querySelectorAll("[data-reveal]").forEach(function (el) {
      var parent = el.parentElement;
      var n = groups.get(parent) || 0;
      el.style.setProperty("--i", String(Math.min(n, 6)));
      groups.set(parent, n + 1);
    });
    document.querySelectorAll(".mini-steps").forEach(function (list) {
      Array.prototype.forEach.call(list.children, function (li, j) {
        li.style.setProperty("--j", String(j));
      });
    });

    var reveal = document.querySelectorAll("[data-reveal]");
    if (!("IntersectionObserver" in window)) {
      reveal.forEach(function (el) { el.classList.add("is-in"); });
    } else {
      var io = new IntersectionObserver(function (entries) {
        entries.forEach(function (entry) {
          if (entry.isIntersecting) {
            entry.target.classList.add("is-in");
            io.unobserve(entry.target);
          }
        });
      }, { rootMargin: "0px 0px -8% 0px", threshold: 0.12 });
      reveal.forEach(function (el) { io.observe(el); });
    }

    var bar = document.querySelector("[data-bar]");
    var progress = document.querySelector("[data-progress]");
    var run = document.querySelector("[data-run]");
    var fill = document.querySelector("[data-run-fill]");
    var steps = run ? run.querySelectorAll("[data-step]") : [];
    var ticking = false;

    function update() {
      ticking = false;
      var doc = document.documentElement;
      var max = doc.scrollHeight - window.innerHeight;
      var y = window.scrollY;
      if (progress) {
        progress.style.transform = "scaleX(" + (max > 0 ? Math.min(1, y / max) : 0) + ")";
      }
      if (bar) {
        bar.classList.toggle("is-scrolled", y > 12);
      }
      if (run && fill) {
        // The line fills as the run passes the middle of the screen, and
        // each step lights up when the line reaches it.
        var mark = window.innerHeight * 0.62;
        var box = run.getBoundingClientRect();
        var share = (mark - box.top) / Math.max(1, box.height);
        share = Math.max(0, Math.min(1, share));
        if (reduce.matches) share = 1;
        run.style.setProperty("--fill", share.toFixed(3));
        steps.forEach(function (step) {
          var top = step.getBoundingClientRect().top + 30;
          step.classList.toggle("is-on", reduce.matches || top < mark);
        });
      }
    }

    function onScroll() {
      if (!ticking) {
        ticking = true;
        window.requestAnimationFrame(update);
      }
    }

    window.addEventListener("scroll", onScroll, { passive: true });
    window.addEventListener("resize", onScroll);
    update();
  }

  // ---------- The demo phone ----------

  var NAMES = {
    gym: /gym|trainer|workout|class|evening|resched|booking|move/i,
    today: /today|brief|need[s]? me|morning|my day|agenda|schedule/i,
    remind: /remind|bill|pay|due|reminder|power|electric/i,
    reply: /reply|respond|priya|mail|email|message|write|answer|friday/i
  };

  // Each script is a list of steps. A step can think (a short label),
  // say (a streamed reply), ask (a pick that waits for the visitor) or
  // draft (a message that waits for Send).
  var SCRIPTS = {
    gym: [
      { think: "Reading your calendar" },
      { think: "Checking your mail" },
      { say: "6:30 PM is free on Saturday, and Arjun said the evening class still has space." },
      {
        ask: "Move Saturday's gym from 6:00 AM to 6:30 PM?",
        yes: "Move it",
        no: "Not now",
        then: [
          { say: "Moved. Here's a note for Arjun." },
          {
            draft: "Hi Arjun, can we move Saturday to the 6:30 PM class? Thanks!",
            to: "Arjun",
            via: "WhatsApp"
          }
        ],
        done: "Gym moved to 6:30 PM on Saturday"
      }
    ],
    today: [
      { think: "Checking your calendar and mail" },
      { say: "Two things need you today, the first by 11:00.\n\n1. Power bill: due by 11:00.\n2. Priya asked if Friday at 4:00 PM works for the review." },
      {
        ask: "Should I write a yes to Priya for Friday at 4:00 PM?",
        yes: "Write it",
        no: "Not now",
        then: [
          {
            draft: "Hi Priya, Friday at 4:00 PM works for me. See you then.",
            to: "Priya",
            via: "Mail"
          }
        ],
        done: "Reply to Priya drafted"
      }
    ],
    remind: [
      { think: "Looking at your week" },
      { say: "Friday morning is free, so 9:00 is a good time." },
      {
        ask: "Set a reminder to pay the power bill on Friday at 9:00?",
        yes: "Set it",
        no: "Not now",
        then: [
          { say: "Done. I'll remind you on Friday at 9:00, and once more at noon if it's still open." }
        ],
        done: "Reminder set for Friday at 9:00"
      }
    ],
    reply: [
      { think: "Reading Priya's mail" },
      { say: "Priya asked whether Friday at 4:00 PM works for the review. Your Friday afternoon is free." },
      {
        draft: "Hi Priya, Friday at 4:00 PM works for me. See you then.",
        to: "Priya",
        via: "Mail"
      }
    ]
  };

  function fallback(text) {
    var short = text.length > 60 ? text.slice(0, 57) + "..." : text;
    return [
      { think: "Making a plan" },
      {
        say: "Here's how I'd take “" + short + "”: make a plan, read only what it needs, and stop for your yes before anything is sent, paid or deleted.\n\nThis page is a demo with written replies, so I can't do the real thing here. In the app, your message goes to the AI model you pick, with your own key. Try one of the suggestions to see a full run."
      }
    ];
  }

  function pick(text) {
    var order = ["gym", "remind", "today", "reply"];
    for (var i = 0; i < order.length; i += 1) {
      if (NAMES[order[i]].test(text)) return SCRIPTS[order[i]];
    }
    return fallback(text);
  }

  function setUpDemo() {
    var phone = document.querySelector("[data-phone]");
    if (!phone) return;
    var log = phone.querySelector("[data-log]");
    var form = phone.querySelector("[data-form]");
    var input = phone.querySelector("[data-input]");
    var send = phone.querySelector("[data-send]");
    var need = phone.querySelector("[data-need]");
    var chips = phone.querySelector("[data-chips]");
    var busy = false;
    var waiting = 0;

    input.disabled = false;
    input.placeholder = "Message RAIN";

    function wait(ms) {
      return new Promise(function (done) {
        window.setTimeout(done, reduce.matches ? 0 : ms);
      });
    }

    function scrollDown() {
      log.scrollTo({ top: log.scrollHeight, behavior: reduce.matches ? "auto" : "smooth" });
    }

    function el(tag, cls, text) {
      var node = document.createElement(tag);
      if (cls) node.className = cls;
      if (text != null) node.textContent = text;
      return node;
    }

    function setNeed() {
      if (waiting > 0) {
        need.textContent = waiting + (waiting === 1 ? " needs you" : " need you");
        need.classList.add("is-need");
      } else {
        need.textContent = "Demo, scripted replies";
        need.classList.remove("is-need");
      }
    }

    function refreshSend() {
      send.disabled = busy || input.value.trim() === "";
    }

    function check() {
      var svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
      svg.setAttribute("viewBox", "0 0 24 24");
      svg.setAttribute("width", "18");
      svg.setAttribute("height", "18");
      svg.setAttribute("aria-hidden", "true");
      var path = document.createElementNS("http://www.w3.org/2000/svg", "path");
      path.setAttribute("d", "M5 12.5l4.5 4.5L19 7");
      path.setAttribute("fill", "none");
      path.setAttribute("stroke", "currentColor");
      path.setAttribute("stroke-width", "2.4");
      path.setAttribute("stroke-linecap", "round");
      path.setAttribute("stroke-linejoin", "round");
      svg.appendChild(path);
      return svg;
    }

    function think(label) {
      var row = el("div", "msg msg-think");
      var dots = el("span", "dots");
      dots.setAttribute("aria-hidden", "true");
      dots.appendChild(el("i"));
      dots.appendChild(el("i"));
      dots.appendChild(el("i"));
      row.appendChild(dots);
      row.appendChild(el("span", "think-label", label));
      log.appendChild(row);
      scrollDown();
      return wait(900).then(function () { row.remove(); });
    }

    function say(text) {
      var bubble = el("div", "msg msg-rain");
      var p = el("p");
      bubble.appendChild(p);
      log.appendChild(bubble);
      if (reduce.matches) {
        p.textContent = text;
        scrollDown();
        return Promise.resolve();
      }
      var caret = el("span", "caret");
      caret.setAttribute("aria-hidden", "true");
      var shown = document.createTextNode("");
      p.appendChild(shown);
      p.appendChild(caret);
      bubble.setAttribute("aria-busy", "true");
      var at = 0;
      return new Promise(function (done) {
        (function tick() {
          at = Math.min(text.length, at + 3);
          shown.data = text.slice(0, at);
          if (at % 30 < 3) scrollDown();
          if (at < text.length) {
            window.setTimeout(tick, 22);
          } else {
            caret.remove();
            bubble.removeAttribute("aria-busy");
            scrollDown();
            done();
          }
        })();
      });
    }

    function sentNote(card, title, detail) {
      card.textContent = "";
      var box = el("div", "done");
      var row = el("span", "row");
      row.appendChild(check());
      row.appendChild(el("b", null, title));
      box.appendChild(row);
      if (detail) box.appendChild(el("span", null, detail));
      card.appendChild(box);
    }

    function ask(step) {
      var card = el("div", "msg msg-card");
      card.appendChild(el("span", "wait", "Waits for your yes"));
      card.appendChild(el("p", "q", step.ask));
      var acts = el("div", "card-acts");
      var yes = el("button", "p-btn p-btn-go", step.yes);
      yes.type = "button";
      var no = el("button", "p-btn", step.no);
      no.type = "button";
      acts.appendChild(yes);
      acts.appendChild(no);
      card.appendChild(acts);
      log.appendChild(card);
      waiting += 1;
      setNeed();
      scrollDown();
      yes.addEventListener("click", function () {
        if (busy) return;
        waiting -= 1;
        setNeed();
        sentNote(card, step.done, null);
        play(step.then);
      });
      no.addEventListener("click", function () {
        if (busy) return;
        waiting -= 1;
        setNeed();
        sentNote(card, "Not now", "Nothing changed. Ask again whenever you like.");
      });
      return Promise.resolve();
    }

    function draft(step) {
      var card = el("div", "msg msg-card");
      card.appendChild(el("span", "wait", "Draft, waits for your yes"));
      var to = el("p", "to", "To ");
      to.appendChild(el("b", null, step.to));
      to.appendChild(document.createTextNode(" on " + step.via));
      card.appendChild(to);
      var text = el("p", "draft-text", step.draft);
      card.appendChild(text);
      var acts = el("div", "card-acts");
      var sendIt = el("button", "p-btn p-btn-go", "Send to " + step.to);
      sendIt.type = "button";
      var edit = el("button", "p-btn", "Edit");
      edit.type = "button";
      acts.appendChild(sendIt);
      acts.appendChild(edit);
      card.appendChild(acts);
      log.appendChild(card);
      waiting += 1;
      setNeed();
      scrollDown();

      var area = null;
      edit.addEventListener("click", function () {
        if (area) {
          text.textContent = area.value.trim() || step.draft;
          area.replaceWith(text);
          area = null;
          edit.textContent = "Edit";
        } else {
          area = el("textarea", "draft-edit");
          area.rows = 3;
          area.value = text.textContent;
          area.setAttribute("aria-label", "Edit the message to " + step.to);
          text.replaceWith(area);
          area.focus();
          edit.textContent = "Done";
        }
      });
      sendIt.addEventListener("click", function () {
        waiting -= 1;
        setNeed();
        sentNote(card, "Sent to " + step.to, "This is a demo, so nothing left this page.");
        scrollDown();
      });
      return Promise.resolve();
    }

    function play(steps) {
      busy = true;
      refreshSend();
      var chain = Promise.resolve();
      steps.forEach(function (step) {
        chain = chain.then(function () {
          if (step.think) return think(step.think);
          if (step.say) return say(step.say);
          if (step.ask) return ask(step);
          if (step.draft) return draft(step);
          return null;
        }).then(function () { return wait(260); });
      });
      return chain.then(function () {
        busy = false;
        refreshSend();
      });
    }

    function submit(text) {
      text = text.trim().slice(0, 160);
      if (!text || busy) return;
      var you = el("div", "msg msg-you");
      you.appendChild(el("p", null, text));
      log.appendChild(you);
      input.value = "";
      refreshSend();
      scrollDown();
      play(pick(text));
    }

    form.addEventListener("submit", function (event) {
      event.preventDefault();
      submit(input.value);
    });
    input.addEventListener("input", refreshSend);
    chips.addEventListener("click", function (event) {
      var chip = event.target.closest("[data-prompt]");
      if (chip) submit(chip.getAttribute("data-prompt"));
    });
    refreshSend();

    // Light and dark, like Settings > Look in the app.
    var picks = document.querySelectorAll("[data-theme-pick]");
    picks.forEach(function (button) {
      button.addEventListener("click", function () {
        var dark = button.getAttribute("data-theme-pick") === "dark";
        phone.classList.toggle("th-dark", dark);
        phone.classList.toggle("th-light", !dark);
        picks.forEach(function (b) {
          b.setAttribute("aria-pressed", String(b === button));
        });
      });
    });
  }

  function start() {
    setUpScroll();
    setUpDemo();
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", start);
  } else {
    start();
  }
})();

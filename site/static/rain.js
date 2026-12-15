// RAIN's product page (/rain/): the phone you can type into, the story it
// acts out as you scroll, its side menu, the light and dark themes, and the
// turning list of models. The page reads fine without this file: every step
// shows in full with its chat beside it, and the models show as a list.
//
// Nothing a visitor types is sent anywhere; the replies are picked from a
// few written examples below.

(function () {
  "use strict";

  var reduce = window.matchMedia("(prefers-reduced-motion: reduce)");
  var wide = window.matchMedia("(min-width: 900px)");

  // ---------- The top bar gets its ground once the page moves ----------

  function setUpBar() {
    var bar = document.querySelector("[data-bar]");
    if (!bar) return;
    var ticking = false;
    function update() {
      ticking = false;
      bar.classList.toggle("is-scrolled", window.scrollY > 12);
    }
    window.addEventListener("scroll", function () {
      if (!ticking) {
        ticking = true;
        window.requestAnimationFrame(update);
      }
    }, { passive: true });
    update();
  }

  // ---------- The phone ----------

  var NAMES = {
    file: /pdf|file|slides?|deck|sheet|excel|ppt|word doc|document|goa|trip plan/i,
    today: /today|brief|need[s]? me|morning|my day|agenda|schedule/i,
    remind: /remind|bill|pay|due|reminder|power|electric/i,
    reply: /reply|respond|priya|mail|email|message|write|answer|friday/i
  };

  var BRIEF = "Three things need you today.\n\n1. Power bill: ₹2,340, due Thursday.\n2. Priya asked if Friday dinner at 7 still works.\n3. Check-in for your Goa flight opens at 11:00.";
  var PRIYA = "Hi Priya, Friday at 7 works for me. Want me to book somewhere near you?";
  var BILL = "Remind you on Wednesday at 7 PM to pay the ₹2,340 power bill?";

  // Each script is a list of steps. A step can think (a short label),
  // say (a streamed reply), ask (a pick that waits for the visitor),
  // draft (a message that waits for Send) or note (a finished row).
  var SCRIPTS = {
    file: [
      { think: "Reading the booking mails" },
      { think: "Making the PDF" },
      { say: "Here it is: flights, the hotel and the three days, on two pages." },
      { note: "Goa trip plan.pdf, 2 pages. Tap to open or share." }
    ],
    today: [
      { think: "Reading your mail and calendar" },
      { say: BRIEF },
      {
        ask: "Should I write back to Priya that Friday at 7 works?",
        yes: "Write it",
        no: "Not now",
        then: [{ draft: PRIYA, to: "Priya", via: "WhatsApp" }],
        done: "Reply to Priya written"
      }
    ],
    remind: [
      { think: "Reading the mail from the power company" },
      { say: "It's ₹2,340, due Thursday. Your Wednesday evening is free." },
      {
        ask: BILL,
        yes: "Set it",
        no: "Not now",
        then: [{ say: "Done. It's on your bills list too, so you'll see it in tomorrow's brief." }],
        done: "Reminder set for Wednesday at 7 PM"
      }
    ],
    reply: [
      { think: "Reading Priya's message" },
      { say: "Priya asked if Friday dinner at 7 still works. Your Friday evening is free." },
      { draft: PRIYA, to: "Priya", via: "WhatsApp" }
    ]
  };

  function fallback(text) {
    var short = text.length > 60 ? text.slice(0, 57) + "..." : text;
    return [
      { think: "Making a plan" },
      {
        say: "Here's how I'd take “" + short + "”: make a plan, read only what it needs, and stop for your yes before anything is sent, paid or deleted.\n\nTo run it on your own calendar and mail, get RAIN on your phone. Or tap a suggestion to watch a full run here."
      }
    ];
  }

  function pick(text) {
    var order = ["file", "remind", "today", "reply"];
    for (var i = 0; i < order.length; i += 1) {
      if (NAMES[order[i]].test(text)) return SCRIPTS[order[i]];
    }
    return fallback(text);
  }

  // The day the phone acts out beside the story, one scene per step.
  var SCENES = {
    ask: [
      { you: "What needs me today?" },
      { think: "Reading your mail and calendar" },
      { say: BRIEF }
    ],
    yes: [
      { think: "Reading the mail from the power company" },
      { say: "It's ₹2,340, due Thursday. Your Wednesday evening is free." },
      {
        ask: BILL,
        yes: "Set it",
        no: "Not now",
        then: [{ say: "Done. It's on your bills list too." }],
        done: "Reminder set for Wednesday at 7 PM"
      }
    ],
    draft: [
      { you: "Reply to Priya about Friday" },
      { say: "She asked if dinner at 7 still works. Your Friday evening is free." },
      { draft: PRIYA, to: "Priya", via: "WhatsApp" }
    ],
    file: [
      { you: "Make the Goa plan a PDF I can send to everyone" },
      { think: "Reading the booking mails" },
      { think: "Making the PDF" },
      { say: "Here it is: flights, the hotel and the three days, on two pages." },
      { note: "Goa trip plan.pdf, 2 pages. Tap to open or share." }
    ],
    note: [
      { think: "Evening check: reading what came in" },
      { note: "From my notes: Priya likes WhatsApp. Bills get a reminder the evening before." },
      { say: "Priya said yes to Friday. Nothing else needs you tonight." }
    ]
  };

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
    // Every run of steps carries the number it started with. A new scene
    // bumps the number, and the old run stops at its next step.
    var runNo = 0;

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
        need.textContent = "Private, on your phone";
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
      var mine = runNo;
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
          if (mine !== runNo) {
            done();
            return;
          }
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
      var card = el("div", "msg msg-card is-waiting");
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
        card.classList.remove("is-waiting");
        sentNote(card, step.done, null);
        play(step.then);
      });
      no.addEventListener("click", function () {
        if (busy) return;
        waiting -= 1;
        setNeed();
        card.classList.remove("is-waiting");
        sentNote(card, "Not now", "Nothing changed. Ask again whenever you like.");
      });
      return Promise.resolve();
    }

    function draft(step) {
      var card = el("div", "msg msg-card is-waiting");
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
        card.classList.remove("is-waiting");
        sentNote(card, "Sent to " + step.to, null);
        scrollDown();
      });
      return Promise.resolve();
    }

    function youSay(text) {
      var you = el("div", "msg msg-you");
      you.appendChild(el("p", null, text));
      log.appendChild(you);
      scrollDown();
      return Promise.resolve();
    }

    function noteRow(text) {
      var row = el("div", "msg msg-note");
      sentNote(row, text, null);
      log.appendChild(row);
      scrollDown();
      return Promise.resolve();
    }

    function play(steps) {
      var mine = runNo;
      busy = true;
      refreshSend();
      var chain = Promise.resolve();
      steps.forEach(function (step) {
        chain = chain.then(function () {
          if (mine !== runNo) return null;
          if (step.you) return youSay(step.you);
          if (step.note) return noteRow(step.note);
          if (step.think) return think(step.think);
          if (step.say) return say(step.say);
          if (step.ask) return ask(step);
          if (step.draft) return draft(step);
          return null;
        }).then(function () {
          return mine === runNo ? wait(260) : null;
        });
      });
      return chain.then(function () {
        if (mine !== runNo) return;
        busy = false;
        refreshSend();
      });
    }

    // Clear the chat and act out one scene of the story.
    var taken = false;
    var current = "";
    function scene(name) {
      if (!SCENES[name]) return;
      runNo += 1;
      current = name;
      fresh();
      play(SCENES[name]);
    }

    // An empty chat with only the day on top.
    function fresh() {
      busy = false;
      waiting = 0;
      setNeed();
      log.textContent = "";
      log.appendChild(el("p", "ph-day", "Today"));
    }

    var WELCOME = log.querySelector(".msg-rain").textContent.trim();

    function submit(text) {
      text = text.trim().slice(0, 160);
      if (!text || busy) return;
      // From the first message on, the phone is the visitor's: scrolling
      // no longer replaces the chat.
      taken = true;
      youSay(text);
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

    // The story: on wide screens the phone plays each step as it reaches
    // the middle of the screen, until the visitor writes their own message.
    // On narrow screens each step has a button that plays it instead.
    var show = document.querySelector(".show");
    var steps = document.querySelectorAll("[data-step]");
    function live() {
      if (show) show.classList.toggle("is-live", wide.matches);
    }
    live();
    if (wide.addEventListener) wide.addEventListener("change", live);

    if ("IntersectionObserver" in window && steps.length) {
      var io = new IntersectionObserver(function (entries) {
        entries.forEach(function (entry) {
          if (!entry.isIntersecting) return;
          steps.forEach(function (step) {
            step.classList.toggle("is-on", step === entry.target);
          });
          var name = entry.target.getAttribute("data-step");
          if (wide.matches && !taken && name !== current) scene(name);
        });
      }, { rootMargin: "-45% 0px -45% 0px" });
      steps.forEach(function (step) { io.observe(step); });
    } else if (show) {
      show.classList.remove("is-live");
    }

    // The suggestions scroll sideways; the fade moves to show which way.
    function edges() {
      var max = chips.scrollWidth - chips.clientWidth;
      var x = chips.scrollLeft;
      chips.classList.toggle("is-mid", x > 4 && x < max - 4);
      chips.classList.toggle("is-end", max > 4 && x >= max - 4);
    }
    chips.addEventListener("scroll", edges, { passive: true });
    window.addEventListener("resize", edges);
    edges();

    // The side menu: chats to open, a new chat, and the look.
    var screen = phone.querySelector("[data-screen]");
    var side = phone.querySelector("[data-side]");
    var menu = phone.querySelector("[data-menu]");
    var scrim = phone.querySelector("[data-scrim]");
    var behind = [phone.querySelector(".ph-top"), log, phone.querySelector(".ph-dock")];
    var opens = side.querySelectorAll("[data-open]");
    var PROMPTS = {};
    chips.querySelectorAll("[data-prompt]").forEach(function (chip) {
      var text = chip.getAttribute("data-prompt");
      Object.keys(NAMES).forEach(function (key) {
        if (!PROMPTS[key] && pick(text) === SCRIPTS[key]) PROMPTS[key] = text;
      });
    });

    function setSide(open, quiet) {
      screen.classList.toggle("is-side", open);
      side.inert = !open;
      behind.forEach(function (part) { part.inert = open; });
      menu.setAttribute("aria-expanded", String(open));
      if (quiet) return;
      if (open) {
        side.querySelector("[data-close]").focus({ preventScroll: true });
      } else {
        menu.focus({ preventScroll: true });
      }
    }

    menu.disabled = false;
    menu.addEventListener("click", function () { setSide(true); });
    side.querySelector("[data-close]").addEventListener("click", function () { setSide(false); });
    scrim.addEventListener("click", function () { setSide(false); });
    side.addEventListener("keydown", function (event) {
      if (event.key === "Escape") setSide(false);
    });

    function mark(button) {
      opens.forEach(function (b) {
        if (b === button) b.setAttribute("aria-current", "true");
        else b.removeAttribute("aria-current");
      });
    }

    side.querySelector("[data-new]").addEventListener("click", function () {
      taken = true;
      runNo += 1;
      current = "";
      fresh();
      var hello = el("div", "msg msg-rain");
      hello.appendChild(el("p", null, WELCOME));
      log.appendChild(hello);
      mark(null);
      setSide(false);
      input.focus({ preventScroll: true });
    });

    opens.forEach(function (button) {
      button.addEventListener("click", function () {
        var key = button.getAttribute("data-open");
        taken = true;
        runNo += 1;
        current = "";
        fresh();
        mark(button);
        setSide(false);
        youSay(PROMPTS[key] || button.textContent);
        play(SCRIPTS[key]);
      });
    });

    // A scroll that changes the scene closes the menu first.
    var playScene = scene;
    scene = function (name) {
      if (screen.classList.contains("is-side")) setSide(false, true);
      playScene(name);
    };
  }

  // ---------- Light and dark, for the page and the phone together ----------

  function setUpTheme() {
    var root = document.documentElement;
    var mode = document.querySelector("[data-mode]");
    var picks = document.querySelectorAll("[data-theme-pick]");
    var tint = document.querySelector('meta[name="theme-color"]');
    var scheme = document.querySelector('meta[name="color-scheme"]');

    function apply(dark, keep) {
      if (dark) root.setAttribute("data-theme", "dark");
      else root.removeAttribute("data-theme");
      if (tint) tint.setAttribute("content", dark ? "#0e0f0d" : "#e9ebe6");
      if (scheme) scheme.setAttribute("content", dark ? "dark" : "light");
      if (mode) {
        mode.setAttribute("aria-pressed", String(dark));
      }
      picks.forEach(function (b) {
        b.setAttribute("aria-pressed", String((b.getAttribute("data-theme-pick") === "dark") === dark));
      });
      if (keep) {
        try { window.localStorage.setItem("rain-theme", dark ? "dark" : "light"); } catch (e) { /* private mode */ }
      }
    }

    apply(root.getAttribute("data-theme") === "dark", false);
    if (mode) {
      mode.hidden = false;
      mode.addEventListener("click", function () {
        apply(root.getAttribute("data-theme") !== "dark", true);
      });
    }
    picks.forEach(function (button) {
      button.addEventListener("click", function () {
        apply(button.getAttribute("data-theme-pick") === "dark", true);
      });
    });
  }

  // ---------- The chats under each step slide in as they come into view ----------

  function setUpSnips() {
    var snips = document.querySelectorAll(".snip");
    if (!snips.length) return;
    if (!("IntersectionObserver" in window)) {
      snips.forEach(function (snip) { snip.classList.add("is-in"); });
      return;
    }
    var io = new IntersectionObserver(function (entries) {
      entries.forEach(function (entry) {
        if (!entry.isIntersecting) return;
        entry.target.classList.add("is-in");
        io.unobserve(entry.target);
      });
    }, { rootMargin: "0px 0px -12% 0px" });
    snips.forEach(function (snip) { io.observe(snip); });
  }

  // ---------- Models: one name at a time, the list stays still if asked ----------

  function setUpBrains() {
    var list = document.querySelector("[data-brains]");
    if (!list || reduce.matches) return;
    var items = list.querySelectorAll("li");
    if (items.length < 2) return;
    var at = 0;
    var timer = 0;
    var seen = false;
    list.classList.add("is-turning");
    items[0].classList.add("is-on");

    function next() {
      var old = items[at];
      at = (at + 1) % items.length;
      old.classList.remove("is-on");
      old.classList.add("is-off");
      window.setTimeout(function () { old.classList.remove("is-off"); }, 650);
      items[at].classList.add("is-on");
    }

    function run(on) {
      window.clearInterval(timer);
      if (on) timer = window.setInterval(next, 1900);
    }

    if ("IntersectionObserver" in window) {
      new IntersectionObserver(function (entries) {
        seen = entries[0].isIntersecting;
        run(seen && !document.hidden);
      }).observe(list);
    } else {
      run(true);
    }
    document.addEventListener("visibilitychange", function () {
      run(seen && !document.hidden);
    });
    var stop = function () {
      if (reduce.matches) {
        run(false);
        list.classList.remove("is-turning");
      }
    };
    if (reduce.addEventListener) reduce.addEventListener("change", stop);
  }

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

  function start() {
    setUpBar();
    setUpTheme();
    setUpDemo();
    setUpSnips();
    setUpBrains();
    Array.prototype.forEach.call(document.querySelectorAll("[data-film]"), setUpFilm);
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", start);
  } else {
    start();
  }
})();

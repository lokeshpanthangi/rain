// Chat page behaviour. The page works without this file (and without htmx):
// the composer posts a normal form and the server redirects back.
// With it: Ctrl or Cmd + Enter sends, the box empties after a send, the new
// messages scroll into view, and a refused message shows its reason.

(() => {
  "use strict";

  const form = document.querySelector("[data-composer]");
  if (!form) return;
  const box = form.querySelector("textarea");
  const error = form.querySelector("[data-composer-error]");
  const reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)");

  box.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      form.requestSubmit();
    }
  });

  form.addEventListener("htmx:afterRequest", (event) => {
    if (event.detail.elt !== form) return;
    const xhr = event.detail.xhr;
    if (event.detail.successful) {
      error.hidden = true;
      form.reset();
      box.focus();
      const list = document.getElementById("messages");
      const last = list && list.lastElementChild;
      if (last) {
        last.scrollIntoView({ block: "end", behavior: reduceMotion.matches ? "auto" : "smooth" });
      }
    } else if (xhr && xhr.status === 422) {
      error.textContent = xhr.responseText;
      error.hidden = false;
    } else {
      error.textContent = "The message didn't send. Check your connection and try again.";
      error.hidden = false;
    }
  });
})();

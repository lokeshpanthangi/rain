package saneai.rain

/**
 * Small page scripts for saved logins. They run in the page's top frame and
 * only find, fill or notice login boxes; the passwords they fill come from
 * RAIN's sealed store and never go to the model.
 */
internal object LoginScripts {
    private const val FIND = """
      function rainVisible(el) {
        if (!el || el.disabled || el.readOnly) return false;
        var r = el.getBoundingClientRect();
        var s = getComputedStyle(el);
        return r.width > 0 && r.height > 0 && s.visibility !== 'hidden' && s.display !== 'none';
      }
      function rainPassword() {
        var all = document.querySelectorAll('input[type=password]');
        for (var i = 0; i < all.length; i++) if (rainVisible(all[i]) && !/new-password/i.test(all[i].autocomplete || '')) return all[i];
        return null;
      }
      function rainUser(pw) {
        var boxes = Array.prototype.slice.call(document.querySelectorAll('input')).filter(function (el) {
          var t = (el.type || 'text').toLowerCase();
          return rainVisible(el) && (t === 'text' || t === 'email' || t === 'tel');
        });
        var named = boxes.filter(function (el) {
          return /username|email/i.test(el.autocomplete || '') || (el.type || '').toLowerCase() === 'email' ||
            /user|login|email|mail|account|identifier|phone|mobile/i.test([el.name, el.id, el.placeholder, el.getAttribute('aria-label')].join(' '));
        });
        if (pw) {
          var before = boxes.filter(function (el) { return el.compareDocumentPosition(pw) & Node.DOCUMENT_POSITION_FOLLOWING; });
          var namedBefore = named.filter(function (el) { return before.indexOf(el) >= 0; });
          return namedBefore.pop() || before.pop() || null;
        }
        return named[0] || null;
      }
    """

    /** "pw" when the page shows a password box, "user" for a first step that asks for a name or email. */
    val DETECT = """(function () { $FIND
      if (rainPassword()) return 'pw';
      return rainUser(null) ? 'user' : '';
    })()"""

    /** Notices a login being sent, once per page, and asks RAIN whether to save it. */
    val WATCH = """(function () { $FIND
      if (window.__rainWatch) return; window.__rainWatch = true;
      var lastUser = '';
      function send() {
        var pw = rainPassword();
        var u = rainUser(pw);
        if (u && u.value) lastUser = u.value;
        if (pw && pw.value && window.RainLogins) RainLogins.offer(lastUser, pw.value);
      }
      document.addEventListener('submit', send, true);
      document.addEventListener('click', function (e) {
        var b = e.target && e.target.closest && e.target.closest('button, input[type=submit], [role=button]');
        if (b) { var u = rainUser(rainPassword()); if (u && u.value) lastUser = u.value; send(); }
      }, true);
      document.addEventListener('keydown', function (e) {
        if (e.key === 'Enter') { var u = rainUser(rainPassword()); if (u && u.value) lastUser = u.value; send(); }
      }, true);
      var timer = null;
      new MutationObserver(function () {
        clearTimeout(timer);
        timer = setTimeout(function () {
          if (window.RainLogins) RainLogins.form(rainPassword() ? 'pw' : (rainUser(null) ? 'user' : ''));
        }, 400);
      }).observe(document.documentElement, { childList: true, subtree: true, attributes: true, attributeFilter: ['type', 'style', 'class', 'hidden'] });
    })()"""

    /** Types a saved login into the boxes the page shows, the way a person would. */
    val FILL = """(function () { $FIND
      function put(el, text) {
        if (!el) return;
        el.focus();
        var proto = Object.getPrototypeOf(el);
        var desc = Object.getOwnPropertyDescriptor(proto, 'value') || Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value');
        if (desc && desc.set) desc.set.call(el, text); else el.value = text;
        el.dispatchEvent(new Event('input', { bubbles: true }));
        el.dispatchEvent(new Event('change', { bubbles: true }));
      }
      var pw = rainPassword();
      var u = rainUser(pw);
      if (u && __USER__ && !u.value) put(u, __USER__);
      else if (u && __USER__ && !pw) put(u, __USER__);
      if (pw) put(pw, __PASS__);
      if (pw) pw.blur();
      return pw ? 'pw' : (u ? 'user' : '');
    })()"""
}

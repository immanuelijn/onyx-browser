// Onyx: notices logins, for the password manager. Runs before the page's own scripts.
// report('submit', username, password): the page sent a login form (Onyx asks to save it once
//   the page moves on or the form goes away, so a mistyped password isn't offered).
// report('done'): that login form went away without a new page (sites that log in by script).
// report('focus', left, bottom, width): the user clicked or tabbed into a login field; Onyx may
//   offer saved logins. Never for focus a script moves: only after a real click or Tab.
// report('scripted', username, password): as 'submit', for a password a script filled in.
// report('gesture', direction): a mouse gesture (page.js).
// report('close'): the user typed or clicked elsewhere, so the saved-logins menu goes away.
(() => {
  const report = window.__onyxLogin;
  delete window.__onyxLogin;
  if (typeof report !== 'function') return;
  // Taken before the page's scripts run, so a page can't fake where its fields are.
  const rectOf = Element.prototype.getBoundingClientRect;
  const shown = (el) => el.isConnected && el.getClientRects().length > 0;
  const TEXT = /^(text|email|tel|)$/;
  const scope = (el) => (el && (el.form || (el.closest && el.closest('form')))) || document;
  const passwordsIn = (root) => [...root.querySelectorAll('input[type=password]')].filter((i) => i.value && shown(i));

  // The username is the last filled-in text field before the password field. Sites that ask
  // for it on an earlier step leave none: then the one typed last on this page is used.
  let typedUser = '';
  addEventListener('change', (e) => {
    const i = e.target;
    if (i instanceof HTMLInputElement && TEXT.test(i.type) && i.value && /user|login|mail|account|ident|name|phone/i.test(`${i.name} ${i.id} ${i.autocomplete}`)) typedUser = i.value;
  }, true);
  // Password fields the user typed or pasted into. A page can submit a form by script with any
  // values it likes; only a password the user entered is offered for saving.
  const typed = new WeakSet();
  addEventListener('input', (e) => { if (e.isTrusted && e.target instanceof HTMLInputElement && e.target.type === 'password') typed.add(e.target); }, true);
  const usernameFor = (pw) => {
    let user = '';
    for (const i of scope(pw).querySelectorAll('input')) {
      if (i === pw) break;
      if (TEXT.test(i.type) && i.value && shown(i)) user = i.value;
    }
    return user || typedUser;
  };

  let last = '';
  let watching = null;
  const capture = (root) => {
    const fields = passwordsIn(root);
    if (!fields.length) return;
    const pw = fields[fields.length - 1]; // sign-up and change forms: the last field is the new password
    const user = usernameFor(pw);
    if (`${user}\n${pw.value}` === last) return;
    last = `${user}\n${pw.value}`;
    // 'scripted': a password the user didn't type. Onyx only keeps it if it is the strong password it just suggested.
    report(typed.has(pw) ? 'submit' : 'scripted', user, pw.value);
    clearInterval(watching);
    let checks = 0;
    watching = setInterval(() => {
      if (!shown(pw)) { clearInterval(watching); report('done'); }
      else if (++checks > 20) clearInterval(watching);
    }, 500);
  };
  addEventListener('submit', (e) => capture(scope(e.target)), true);
  addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && e.target instanceof HTMLInputElement) capture(scope(e.target));
  }, true);
  addEventListener('click', (e) => {
    const button = e.target instanceof Element && e.target.closest('button, input[type=submit], [role=button]');
    if (button) capture(scope(button));
  }, true);

  const isLoginField = (i) => i instanceof HTMLInputElement
    && (i.type === 'password' || (TEXT.test(i.type) && !!scope(i).querySelector('input[type=password]')));
  const offer = (i) => {
    const r = rectOf.call(i);
    // 'new': an empty field for choosing a password (sign-up, change password): Onyx can suggest one.
    const choosing = i.type === 'password' && !i.value && (i.autocomplete === 'new-password' || scope(i).querySelectorAll('input[type=password]').length > 1);
    report('focus', String(Math.round(r.left)), String(Math.round(r.bottom)), String(Math.round(r.width)), choosing ? 'new' : '');
  };
  // What the user last did with mouse or keyboard: focus that follows it is theirs.
  let armed = { el: null, at: 0 };
  addEventListener('pointerdown', (e) => {
    if (!e.isTrusted) return;
    armed = { el: e.target, at: Date.now() };
    if (isLoginField(e.target) && document.activeElement === e.target) offer(e.target); // clicking a field that has focus
    else report('close');
  }, true);
  addEventListener('keydown', (e) => {
    if (!e.isTrusted) return;
    if (e.key === 'Tab') armed = { el: null, at: Date.now() };
    else if (isLoginField(e.target) && e.key !== 'ArrowDown') report('close'); // typing: the menu gets out of the way
  }, true);
  addEventListener('focusin', (e) => {
    const i = e.target;
    if (!isLoginField(i) || Date.now() - armed.at > 1000) return;
    const byUser = armed.el === null || armed.el === i || (armed.el instanceof HTMLLabelElement && armed.el.control === i);
    if (byUser) offer(i);
  }, true);
})();

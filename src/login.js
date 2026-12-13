// Onyx: notices logins, for the password manager. Runs before the page's own scripts.
// report('submit', username, password): the page sent a login form (Onyx asks to save it once
//   the page moves on or the form goes away, so a mistyped password isn't offered).
// report('done'): that login form went away without a new page (sites that log in by script).
// report('focus', left, bottom, width): a login field got focus; Onyx may offer saved logins.
(() => {
  const report = window.__onyxLogin;
  delete window.__onyxLogin;
  if (typeof report !== 'function') return;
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
    report('submit', user, pw.value);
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

  addEventListener('focusin', (e) => {
    const i = e.target;
    if (!(i instanceof HTMLInputElement) || !e.isTrusted) return;
    const isPassword = i.type === 'password';
    if (!isPassword && !(TEXT.test(i.type) && scope(i).querySelector('input[type=password]'))) return;
    const r = i.getBoundingClientRect();
    report('focus', String(Math.round(r.left)), String(Math.round(r.bottom)), String(Math.round(r.width)));
  }, true);
})();

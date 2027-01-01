// Runs in a dedicated WKContentWorld for the top-level document only.
(() => {
  if (window !== top || location.protocol !== 'https:' || !isSecureContext) return;
  const bridge = window.webkit.messageHandlers.browserPasswords;
  const visible = input => input.isConnected && !input.matches(':disabled') &&
    input.getClientRects().length > 0 && getComputedStyle(input).visibility === 'visible';
  // Named controls can shadow form.action, form.method and form.elements.
  const property = key => Object.getOwnPropertyDescriptor(HTMLFormElement.prototype, key).get;
  const method = property('method'), action = property('action'), elements = property('elements');
  function sameOrigin(url) {
    try { return new URL(url, location.href).origin === location.origin; }
    catch { return false; }
  }
  const buttons = 'button,input[type="button"],input[type="submit"],[role="button"]';
  function loginButton(el) {
    const label = el.getAttribute('aria-label') || (el instanceof HTMLInputElement ? el.value : el.textContent);
    return /^(登录|登陆|登入|立即登录|账号登录|密码登录|登錄|登入帳戶|signin|login|ログイン|로그인)$/i
      .test(label.replace(/[\s-]+/g, ''));
  }
  function fieldsIn(controls) {
    const inputs = controls.filter(el => el instanceof HTMLInputElement);
    const passwords = inputs.filter(el => el.type === 'password');
    if (passwords.length !== 1) return;
    const password = passwords[0];
    if (password.readOnly || !visible(password) || /new-password|one-time-code/.test(password.autocomplete)) return;
    if (/signup|register|new[-_ ]?pass|confirm[-_ ]?pass|注册|註冊|新密码|確認密碼/i
        .test([password.name, password.id, password.placeholder].join(' '))) return;
    const names = inputs.slice(0, inputs.indexOf(password)).filter(el =>
      ['email','text','tel'].includes(el.type) && visible(el) && (!el.readOnly || el.value) &&
      !/one-time-code/.test(el.autocomplete) &&
      !/captcha|otp|verification|验证码|驗證碼/i.test([el.name, el.id, el.placeholder].join(' ')));
    const user = names.find(el => el.autocomplete.includes('username')) ??
      names.find(el => el.type === 'email' || el.type === 'tel') ?? names.at(-1);
    if (user) return {user, password};
  }
  function login(root, scripted = false) {
    if (root instanceof HTMLFormElement) {
      if (scripted && Element.prototype.hasAttribute.call(root, 'method')) return;
      // A JS handler may cancel the default GET. Never autofill a GET form.
      if ((!scripted && method.call(root) !== 'post') || !sameOrigin(action.call(root))) return;
      const controls = Array.from(elements.call(root));
      if (scripted && !controls.some(el => el.matches(buttons) && loginButton(el)) &&
          !controls.some(el => el.type === 'password' && el.autocomplete.includes('current-password'))) return;
      if (controls.some(el =>
        (el.hasAttribute('formaction') && !sameOrigin(el.formAction)) ||
        (el.hasAttribute('formmethod') && el.formMethod !== 'post'))) return;
      return fieldsIn(controls);
    }
    if (!(root instanceof Element) || root.closest('form')) return;
    const fields = fieldsIn(Array.from(root.querySelectorAll('input')));
    if (!fields || fields.user.form || fields.password.form) return;
    const submit = Array.from(root.querySelectorAll(buttons)).find(el =>
      !el.form && !el.closest('form') && !el.hasAttribute('formaction') &&
      el.getClientRects().length && loginButton(el));
    if (submit) return {...fields, submit};
  }
  // Use the smallest local group containing both fields and a labelled login action.
  function group(password) {
    if (password.form) return password.form;
    for (let el = password.parentElement; el && el !== document.body; el = el.parentElement) {
      if (el.matches('form,main') || el.querySelectorAll('input[type="password"]').length > 1) break;
      if (login(el)?.password === password) return el;
      if (el.matches('dialog,[role="dialog"],[role="form"]')) break;
    }
  }
  const edited = new WeakSet();
  document.addEventListener('input', event => {
    if (event.isTrusted && event.target instanceof HTMLInputElement) edited.add(event.target);
  }, true);
  const offered = new WeakSet();
  function afterCancellation(event, root, fields) {
    if (!fields || !edited.has(fields.password)) return;
    setTimeout(() => {
      if (!event.defaultPrevented) return;
      const current = login(root, true);
      if (current?.password === fields.password && current.user === fields.user) offer(current);
    }, 0);
  }
  function offer(fields) {
    if (!fields) return;
    const {user, password} = fields;
    if (!edited.has(password) || offered.has(password) || !user.value.trim() || !password.value) return;
    offered.add(password);
    setTimeout(() => offered.delete(password), 1500);
    void bridge.postMessage(JSON.stringify([user.value, password.value])).catch(() => {});
  }
  const activated = event => event.isTrusted && navigator.userActivation?.isActive;
  document.addEventListener('submit', event => {
    if (!activated(event) || !(event.target instanceof HTMLFormElement)) return;
    const form = event.target;
    if (method.call(form) === 'post') offer(login(form));
    else if (method.call(form) === 'get' && !Element.prototype.hasAttribute.call(form, 'method')) {
      const fields = login(form, true);
      // Wait for the site's submit handler to suppress native navigation.
      afterCancellation(event, form, fields);
    }
  }, true);
  document.addEventListener('click', event => {
    if (!activated(event)) return;
    const button = event.target.closest?.(buttons);
    if (!button || !loginButton(button) || button.matches(':disabled,[aria-disabled="true"]')) return;
    if (button.form || button.closest('form')) {
      if (button.type === 'button' || button.getAttribute('role') === 'button') {
        const form = button.form || button.closest('form');
        if (button.type === 'button' && !Element.prototype.hasAttribute.call(form, 'method')) offer(login(form, true));
        else offer(login(form));
      }
      return;
    }
    for (const password of document.querySelectorAll('input[type="password"]')) {
      if (password.form || !edited.has(password)) continue;
      const fields = login(group(password));
      if (fields?.submit === button) offer(fields);
    }
  }, true);
  document.addEventListener('keydown', event => {
    if (event.key !== 'Enter' || event.repeat || event.isComposing || !activated(event)) return;
    const input = event.target;
    if (!(input instanceof HTMLInputElement) || input.type !== 'password' || input.form) return;
    const root = group(input);
    const fields = login(root);
    if (fields?.password === input && !fields.submit.matches(':disabled,[aria-disabled="true"]')) {
      afterCancellation(event, root, fields);
    }
  }, true);
  const setValue = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
  function update(input, value) {
    setValue.call(input, value);
    input.dispatchEvent(new Event('input', {bubbles:true, composed:true}));
    input.dispatchEvent(new Event('change', {bubbles:true}));
  }
  let pending = false;
  const checked = new WeakSet();
  async function fill() {
    if (pending || document.hidden) return;
    let form, original;
    for (const password of document.querySelectorAll('input[type="password"]')) {
      if (checked.has(password) || password.value || edited.has(password) || !visible(password)) continue;
      const root = group(password);
      const fields = login(root);
      if (fields?.password !== password || edited.has(fields.user)) continue;
      form = root;
      original = fields;
      break;
    }
    if (!original) return;
    pending = true;
    let raw;
    try { raw = await bridge.postMessage(''); }
    finally { pending = false; }
    if (document.hidden) return;
    const fields = login(form);
    if (!fields || fields.password !== original.password || fields.user !== original.user) {
      scan();
      return;
    }
    checked.add(fields.password);
    if (!raw) return;
    const [name, secret] = JSON.parse(raw);
    if (fields.password.value || edited.has(fields.password) ||
        (fields.user.value && fields.user.value !== name) || edited.has(fields.user)) return;
    if (!fields.user.value) update(fields.user, name);
    const current = login(form);
    if (current?.password !== fields.password || current.user !== fields.user ||
        fields.user.value !== name || fields.password.value || edited.has(fields.password) ||
        document.hidden) return;
    update(fields.password, secret);
  }
  let scheduled = false;
  const scan = () => {
    if (scheduled || document.hidden) return;
    scheduled = true;
    requestAnimationFrame(() => {
      scheduled = false;
      void fill().catch(() => {});
    });
  };
  const observer = new MutationObserver(scan);
  document.addEventListener('DOMContentLoaded', () => {
    observer.observe(document.documentElement, {
      childList:true, subtree:true, attributes:true,
      attributeFilter:['hidden','class','style','disabled','readonly','type','autocomplete','method','action','open','form','formaction','formmethod','aria-label']
    });
    scan();
  }, {once:true});
  document.addEventListener('visibilitychange', scan);
  document.addEventListener('focusin', scan);
  window.addEventListener('pageshow', scan);
})();

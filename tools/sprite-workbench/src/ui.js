export const $ = (selector, root = document) => root.querySelector(selector);
export const $$ = (selector, root = document) => [...root.querySelectorAll(selector)];

export function el(tag, className = '', text = '') {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== '') node.textContent = text;
  return node;
}

export function clearElement(node) {
  if (!node) return;
  while (node.firstChild) node.removeChild(node.firstChild);
}

export function icon(name) {
  const icons = {
    plus: '＋',
    trash: '⌫',
    layers: '▤',
  };
  return icons[name] || '';
}

export function setButtonEnabled(button, enabled) {
  if (button) button.disabled = !enabled;
}

export function setActive(buttons, predicate) {
  buttons.forEach((button) => button.classList.toggle('active', predicate(button)));
}

export function toast(message, type = 'info', duration = 4200) {
  const container = $('#toastContainer');
  const node = el('div', `toast ${type}`, message);
  container.append(node);
  while (container.children.length > 4) container.firstElementChild.remove();
  setTimeout(() => {
    node.classList.add('fade');
    setTimeout(() => node.remove(), 280);
  }, duration);
  if (type === 'error') console.error(message);
}

export function setLoading(visible, title = '正在处理', detail = '请稍候…') {
  const overlay = $('#loadingOverlay');
  overlay.hidden = !visible;
  if (visible) {
    $('#loadingTitle').textContent = title;
    $('#loadingDetail').textContent = detail;
  }
}

function closeDialogOnCancel(dialog) {
  return new Promise((resolve) => {
    const onClose = () => {
      dialog.removeEventListener('close', onClose);
      resolve(dialog.returnValue);
    };
    dialog.addEventListener('close', onClose);
  });
}

export async function promptDialog({ title = '输入', description = '', value = '', placeholder = '', confirmText = '确定' } = {}) {
  const dialog = $('#promptDialog');
  $('#promptTitle').textContent = title;
  $('#promptDescription').textContent = description;
  $('#promptDescription').hidden = !description;
  const input = $('#promptInput');
  input.value = value;
  input.placeholder = placeholder;
  $('#promptConfirmBtn').textContent = confirmText;
  dialog.returnValue = '';
  const result = closeDialogOnCancel(dialog);
  dialog.showModal();
  setTimeout(() => {
    input.focus();
    input.select();
  }, 30);
  input.onkeydown = (event) => {
    if (event.key === 'Enter') {
      event.preventDefault();
      dialog.close('confirm');
    }
  };
  const returnValue = await result;
  input.onkeydown = null;
  return returnValue === 'confirm' ? input.value.trim() : null;
}

export async function confirmDialog({ title = '确认操作', message = '', confirmText = '确定', danger = false } = {}) {
  const dialog = $('#confirmDialog');
  $('#confirmTitle').textContent = title;
  $('#confirmMessage').textContent = message;
  $('#confirmOkBtn').textContent = confirmText;
  $('#confirmOkBtn').classList.toggle('danger-solid', danger);
  dialog.returnValue = '';
  const result = closeDialogOnCancel(dialog);
  dialog.showModal();
  const returnValue = await result;
  return returnValue === 'confirm';
}

export function formatDate(timestamp) {
  if (!timestamp) return '—';
  const date = new Date(timestamp);
  if (Number.isNaN(date.getTime())) return '—';
  return `${date.getMonth() + 1}/${date.getDate()} ${String(date.getHours()).padStart(2, '0')}:${String(date.getMinutes()).padStart(2, '0')}`;
}

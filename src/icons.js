// Значки интерфейса (линейные, 24×24, цвет — currentColor).
const svg = body => `<svg class="i" viewBox="0 0 24 24" aria-hidden="true">${body}</svg>`;

export const icons = {
  home: svg('<path d="M3 10l9-7 9 7v10H15v-7H9v7H3z"/>'),
  shield: svg('<path d="M12 2l9 4v5q0 7-9 11Q3 18 3 11V6z"/><path d="M8 12l3 3 5-6"/>'),
  router: svg('<rect x="3" y="13" width="18" height="7" rx="2"/><path d="M7 13V9M17 13V9"/><circle cx="7" cy="16.5" r=".6" fill="currentColor"/><circle cx="10" cy="16.5" r=".6" fill="currentColor"/>'),
  swap: svg('<path d="M5 8h13M14 4l4 4-4 4M19 16H6M10 12l-4 4 4 4"/>'),
  folder: svg('<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>'),
  help: svg('<circle cx="12" cy="12" r="9"/><path d="M9.5 9.5a2.5 2.5 0 1 1 3.5 2.3c-.6.3-1 .9-1 1.6v.3"/><circle cx="12" cy="17" r=".6" fill="currentColor"/>'),
  logout: svg('<path d="M14 4h4a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2h-4M10 16l-4-4 4-4M6 12h10"/>'),
  file: svg('<path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/><path d="M14 3v5h5M12 17v-6M9.5 13.5 12 11l2.5 2.5"/>'),
  check: svg('<path d="M5 12.5l4.5 4.5L19 7"/>'),
  info: svg('<circle cx="12" cy="12" r="9"/><path d="M12 11v6"/><circle cx="12" cy="7.8" r=".6" fill="currentColor"/>'),
  warn: svg('<path d="M12 3.5 2.8 19.5h18.4z"/><path d="M12 10v4.5"/><circle cx="12" cy="17" r=".6" fill="currentColor"/>'),
  error: svg('<circle cx="12" cy="12" r="9"/><path d="M9 9l6 6M15 9l-6 6"/>'),
  plus: svg('<path d="M12 6v12M6 12h12"/>'),
  route: svg('<circle cx="6" cy="18" r="2"/><circle cx="18" cy="6" r="2"/><path d="M8 18h5a3 3 0 0 0 3-3V8"/><path d="M6 16V9a3 3 0 0 1 3-3h7"/>'),
  refresh: svg('<path d="M20 11a8 8 0 0 0-14.5-4.5L4 8M4 4v4h4M4 13a8 8 0 0 0 14.5 4.5L20 16M20 20v-4h-4"/>'),
};

const noteIcons = { info: icons.info, warn: icons.warn, err: icons.error, ok: icons.check };

/** Показывает сообщение в элементе .note (пустой текст — скрыть). */
export function note(el, text, kind = "info") {
  if (!text) { el.className = "note"; el.innerHTML = ""; return; }
  el.className = `note show ${kind}`;
  el.innerHTML = `${noteIcons[kind]}<div></div>`;
  el.lastChild.textContent = text;
}

export function esc(s) {
  return String(s ?? "").replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
}

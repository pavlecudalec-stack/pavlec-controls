// Shared GTA VI-style UI primitives (dark "Vice Dusk" adaptation).
// See PROJECT_CONTEXT.md §6 for the design canon.

export function esc(text: string): string {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

export type StatusLevel = "ok" | "warn" | "err" | "idle";

export interface ViewCtx {
  getGameDir: () => string;
  notify: (msg: string, isError?: boolean) => void;
  setStatus: (text: string, level: StatusLevel) => void;
}

export interface Prompt {
  id: string;
  label: string;
  key: string;
  disabled?: boolean;
}

/** Bottom-right action prompt bar (like "RESTORE ALL △  RESTORE DEFAULT □  BACK ○"). */
export function promptBarHtml(items: Prompt[]): string {
  return `<div class="prompt-bar">${items
    .map(
      (p) =>
        `<button type="button" class="prompt" data-prompt="${esc(p.id)}" ${p.disabled ? "disabled" : ""}>
          <span class="prompt-label">${esc(p.label)}</span><kbd class="prompt-key">${esc(p.key)}</kbd>
        </button>`
    )
    .join("")}</div>`;
}

/** Horizontal settings tab strip with skewed separators and Q / E nav badges. */
export function tabStripHtml(tabs: { id: string; text: string }[], active: string): string {
  return `<div class="tabstrip" role="tablist">
    <button type="button" class="tab-nav" data-tab-nav="-1" title="Предыдущая вкладка (Q)">Q</button>
    <div class="tabstrip-track">
      ${tabs
        .map(
          (t) =>
            `<button type="button" role="tab" class="tabstrip-tab${t.id === active ? " is-active" : ""}" data-tab="${esc(t.id)}" aria-selected="${t.id === active}"><span>${esc(t.text)}</span></button>`
        )
        .join("")}
    </div>
    <button type="button" class="tab-nav" data-tab-nav="1" title="Следующая вкладка (E)">E</button>
  </div>`;
}

export function radioHtml(on: boolean): string {
  return `<span class="radio${on ? " is-on" : ""}" aria-hidden="true"></span>`;
}

export function stepperHtml(label: string, index: number, total: number): string {
  return `<span class="stepper">
    <span class="stepper-val">${esc(label)}</span>
    <span class="stepper-idx">${index + 1} / ${total}</span>
    <button type="button" class="chev" data-step="-1" aria-label="Назад">‹</button>
    <button type="button" class="chev" data-step="1" aria-label="Вперёд">›</button>
  </span>`;
}

export function sliderHtml(pct: number, text: string): string {
  const p = Math.max(0, Math.min(100, pct));
  return `<span class="slider">
    <span class="slider-track" data-slider-track><span class="slider-fill" style="width:${p}%"></span><span class="slider-thumb" style="left:${p}%"></span></span>
    <output class="slider-out">${esc(text)}</output>
  </span>`;
}

/** True when keyboard events should be left to a focused text input. */
export function isTyping(e: KeyboardEvent): boolean {
  const t = e.target as HTMLElement | null;
  return !!t && (t.tagName === "INPUT" || t.tagName === "TEXTAREA" || t.isContentEditable);
}

export const ICONS = {
  install: `<svg viewBox="0 0 16 16"><path d="M8 2v8M4.5 6.5 8 10l3.5-3.5M2.5 13.5h11"/></svg>`,
  controls: `<svg viewBox="0 0 16 16"><rect x="1.5" y="4" width="13" height="8.5"/><path d="M4 7h1M7 7h1M10 7h2M4 9.8h8"/></svg>`,
  tuning: `<svg viewBox="0 0 16 16"><path d="M2 4h7M12 4h2M2 8h2M7 8h7M2 12h8M13 12h1"/><path d="M9 2.5v3M4 6.5v3M10 10.5v3"/></svg>`,
  telegram: `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M21.5 4.2 2.9 11.4c-1.2.5-1.2 1.2-.2 1.5l4.7 1.5 11-6.9c.5-.3 1-.1.6.2l-8.9 8-.3 4.9c.5 0 .7-.2 1-.5l2.3-2.2 4.8 3.5c.9.5 1.5.2 1.7-.8l3.1-14.7c.3-1.3-.5-1.9-1.2-1.7z"/></svg>`,
};

export const MONOGRAM = `<svg class="monogram" viewBox="0 0 46 38" aria-hidden="true">
  <defs><linearGradient id="mg" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#e86ca0"/><stop offset="1" stop-color="#8b6bb8"/></linearGradient></defs>
  <path d="M1 1h8l6 23 6-23h8L18.5 37h-7z M33 1h8v36h-8z" fill="none" stroke="url(#mg)" stroke-width="1.5" stroke-linejoin="miter"/>
</svg>`;

/** Flat Vice City palm silhouettes for the bottom-right corner of the canvas. */
export const PALMS = `<svg class="palms" viewBox="0 0 560 420" preserveAspectRatio="xMaxYMax meet" aria-hidden="true">
  <defs>
    <symbol id="palm" viewBox="0 0 260 420">
      <path d="M118 420C121 330 128 230 146 130l7 1C137 232 131 332 132 420z"/>
      <path d="M150 128C118 96 72 92 22 122c50-18 92-12 126 12z"/>
      <path d="M150 128C124 78 84 58 34 62c46 8 84 32 112 70z"/>
      <path d="M150 128C150 80 172 42 210 20c-28 30-44 66-54 110z"/>
      <path d="M150 128C186 92 228 88 258 108c-38-8-74 0-104 26z"/>
      <path d="M150 128C196 128 230 150 246 190c-26-30-58-48-98-54z"/>
      <path d="M150 128C112 140 84 168 74 212c18-38 44-64 80-78z"/>
      <path d="M150 128C142 96 116 60 80 40c30 26 52 56 64 92z"/>
    </symbol>
  </defs>
  <use href="#palm" x="300" y="0" width="260" height="420"/>
  <use href="#palm" x="170" y="90" width="200" height="330"/>
  <use href="#palm" x="390" y="150" width="160" height="270" transform="translate(940 0) scale(-1 1)"/>
</svg>`;

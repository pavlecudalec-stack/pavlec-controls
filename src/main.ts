import { invoke } from "@tauri-apps/api/core";
import "./styles/base.css";
import "./styles/studio.css";
import { renderInstallView } from "./views/install";
import { renderBindingsView } from "./views/bindings";
import { renderTuningView } from "./views/tuning";
import { ICONS, MONOGRAM, PALMS, esc, type StatusLevel, type ViewCtx } from "./ui";

type TabId = "install" | "bindings" | "tuning";

const STORAGE_GAME_DIR = "pavlec_controls_game_dir";

const NAV: { id: TabId; text: string; icon: string }[] = [
  { id: "install", text: "Установка", icon: ICONS.install },
  { id: "bindings", text: "Управление", icon: ICONS.controls },
  { id: "tuning", text: "Настройки и пресеты", icon: ICONS.tuning },
];

const app = document.querySelector<HTMLDivElement>("#app");
if (app) {
  let activeTab: TabId = "install";
  let cleanupView: (() => void) | null = null;
  let toastTimer: number | null = null;

  app.innerHTML = `
    <div class="shell">
      <aside class="rail">
        <div class="rail-brand">
          ${MONOGRAM}
          <span class="rail-brand-name">Pavlec</span>
        </div>
        <nav class="rail-nav">
          ${NAV.map(
            (n) =>
              `<button type="button" class="rail-item" data-tab="${n.id}">${n.icon}<span>${esc(n.text)}</span></button>`
          ).join("")}
        </nav>
        <div class="rail-foot">
          <button type="button" class="rail-tg" id="tgChannelBtn" title="Открыть Telegram-канал https://t.me/Pc_Port_Gta6">
            <span class="rail-tg-head">
              <span class="rail-tg-icon">${ICONS.telegram}</span>
              <span class="rail-tg-title">Telegram-канал</span>
              <span class="rail-tg-arrow" aria-hidden="true">↗</span>
            </span>
            <span class="rail-tg-desc">GTA VI · Порты · Обновления</span>
            <span class="rail-tg-handle">@Pc_Port_Gta6</span>
          </button>
          <div class="rail-status" id="railStatus"><span class="dot is-idle"></span><span>Папка игры не выбрана</span></div>
          <div class="rail-ver">TrueKeys Custom v0.6.2</div>
        </div>
      </aside>
      <section class="canvas">
        ${PALMS}
        <main id="viewRoot" class="view-root"></main>
        <div id="toastBar" class="toast-bar" hidden></div>
      </section>
    </div>
  `;

  let viewRoot = app.querySelector<HTMLElement>("#viewRoot")!;
  const toastBar = app.querySelector<HTMLElement>("#toastBar")!;
  const railStatus = app.querySelector<HTMLElement>("#railStatus")!;

  const ctx: ViewCtx = {
    getGameDir: () => (localStorage.getItem(STORAGE_GAME_DIR) ?? "").trim(),
    notify: (msg, isError = false) => {
      toastBar.textContent = msg;
      toastBar.className = `toast-bar${isError ? " is-err" : ""}`;
      toastBar.hidden = false;
      if (toastTimer !== null) window.clearTimeout(toastTimer);
      toastTimer = window.setTimeout(() => {
        toastBar.hidden = true;
      }, 4500);
    },
    setStatus: (text: string, level: StatusLevel) => {
      railStatus.innerHTML = `<span class="dot is-${level}"></span><span>${esc(text)}</span>`;
    },
  };

  const mountTab = (tab: TabId) => {
    if (cleanupView) {
      cleanupView();
      cleanupView = null;
    }
    activeTab = tab;
    app.querySelectorAll<HTMLButtonElement>(".rail-item").forEach((btn) => {
      btn.classList.toggle("is-active", btn.dataset.tab === activeTab);
    });
    // Replace the node so per-view delegated listeners never leak between screens.
    const fresh = viewRoot.cloneNode(false) as HTMLElement;
    viewRoot.replaceWith(fresh);
    viewRoot = fresh;
    if (tab === "install") {
      cleanupView = renderInstallView(fresh, ctx);
    } else if (tab === "bindings") {
      cleanupView = renderBindingsView(fresh, ctx);
    } else {
      cleanupView = renderTuningView(fresh, ctx);
    }
  };

  app.querySelectorAll<HTMLButtonElement>(".rail-item").forEach((btn) => {
    btn.addEventListener("click", () => {
      const tab = btn.dataset.tab as TabId | undefined;
      if (tab && tab !== activeTab) mountTab(tab);
    });
  });

  const tgChannelBtn = app.querySelector<HTMLButtonElement>("#tgChannelBtn");
  tgChannelBtn?.addEventListener("click", async () => {
    try {
      await invoke("open_telegram_channel");
    } catch (err) {
      if (import.meta.env.DEV) {
        window.open("https://t.me/Pc_Port_Gta6", "_blank", "noopener,noreferrer");
      } else {
        ctx.notify(String(err), true);
      }
    }
  });

  // Block the webview's own F5 / Ctrl+R reload — views use F5 as "refresh".
  window.addEventListener("keydown", (e) => {
    if (e.key === "F5" || (e.ctrlKey && e.key.toLowerCase() === "r")) e.preventDefault();
  });

  // Dev-only deep link for visual checks: http://127.0.0.1:1421/?tab=bindings
  const devTab = import.meta.env.DEV ? (new URLSearchParams(location.search).get("tab") as TabId | null) : null;
  mountTab(devTab && NAV.some((n) => n.id === devTab) ? devTab : "install");
}

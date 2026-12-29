import { invoke } from "@tauri-apps/api/core";
import { TK_ACTIONS, TK_CATEGORIES, type TkActionDef, type TkCategory } from "../data/actions";
import { esc, isTyping, promptBarHtml, tabStripHtml, type ViewCtx } from "../ui";

export interface ConflictWarning {
  code: string;
  severity: "error" | "warning";
  key: string;
  message: string;
}

export interface TrueKeysStatus {
  version: string | null;
  loads: number | null;
  problems: number | null;
}

export interface NativeBindEntry {
  key: string;
  actions: string[];
}

export interface TrueKeysState {
  gameDir: string;
  iniPath: string;
  installed: boolean;
  dllPresent: boolean;
  iconsPresent: boolean;
  iniPresent: boolean;
  backupPresent: boolean;
  status: TrueKeysStatus | null;
  sections: Record<string, Record<string, string>>;
  native: NativeBindEntry[];
  options: Record<string, string>;
  mouse: Record<string, string>;
  conflicts: ConflictWarning[];
  error: string | null;
}

function formatKey(raw: string): string {
  const map: Record<string, string> = {
    Mouse1: "ЛКМ",
    Mouse2: "ПКМ",
    Mouse3: "СКМ",
    Mouse4: "MB4",
    Mouse5: "MB5",
    LShift: "Shift",
    LCtrl: "Ctrl",
    LAlt: "Alt",
    CapsLock: "Caps",
    Space: "Space",
    Wheel: "Колесо",
  };
  return map[raw] ?? raw;
}

function eventToToken(e: KeyboardEvent): string | null {
  if (/^Key[A-Z]$/.test(e.code)) return e.code.slice(3);
  if (/^Digit[0-9]$/.test(e.code)) return e.code.slice(5);
  if (/^F([1-9]|1[0-2])$/.test(e.code)) return e.code;
  const named: Record<string, string> = {
    Space: "Space",
    Tab: "Tab",
    ShiftLeft: "LShift",
    ShiftRight: "RShift",
    ControlLeft: "LCtrl",
    ControlRight: "RCtrl",
    AltLeft: "LAlt",
    AltRight: "RAlt",
    CapsLock: "CapsLock",
    Enter: "Enter",
    Backspace: "Backspace",
    ArrowUp: "Up",
    ArrowDown: "Down",
    ArrowLeft: "Left",
    ArrowRight: "Right",
    Insert: "Insert",
    Delete: "Delete",
    Home: "Home",
    End: "End",
    PageUp: "PageUp",
    PageDown: "PageDown",
  };
  return named[e.code] ?? null;
}

function mouseButtonToToken(button: number): string | null {
  switch (button) {
    case 0:
      return "Mouse1";
    case 1:
      return "Mouse3";
    case 2:
      return "Mouse2";
    case 3:
      return "Mouse4";
    case 4:
      return "Mouse5";
    default:
      return null;
  }
}

export function renderBindingsView(container: HTMLElement, ctx: ViewCtx): () => void {
  const { getGameDir, notify } = ctx;
  let state: TrueKeysState | null = null;
  let category: TkCategory = "all";
  let activeId = "move_sprint";
  let capturingId: string | null = null;
  let activeBuf: "a" | "b" = "a";
  let currentVideoSrc = "";
  let keyHandler: ((e: KeyboardEvent) => void) | null = null;
  let mouseHandler: ((e: MouseEvent) => void) | null = null;

  const stopCapture = () => {
    capturingId = null;
    if (keyHandler) {
      window.removeEventListener("keydown", keyHandler, true);
      keyHandler = null;
    }
    if (mouseHandler) {
      window.removeEventListener("mousedown", mouseHandler, true);
      mouseHandler = null;
    }
  };

  const resolvePrimaryKey = (def: TkActionDef): string | null => {
    if (!def.bind || !state) return null;
    if (def.bind.section === "native") {
      const entry = state.native.find((item) => item.actions.includes(def.bind!.action));
      return entry?.key ?? null;
    }
    const sec = state.sections[def.bind.section];
    if (!sec) return null;
    for (const [k, rhs] of Object.entries(sec)) {
      if (rhs.includes(def.bind.action)) return k;
    }
    return null;
  };

  const resolveKeys = (def: TkActionDef): string[] => {
    const live = resolvePrimaryKey(def);
    if (!live || !def.bind) return def.defaultKeys;
    const prefix = def.bind.prefix ?? [];
    if (def.id === "switch_char") return [live, "Q"];
    return [...prefix, live];
  };

  const renderKeyBadges = (keys: string[], editableActionId?: string): string =>
    keys
      .map((k, idx) => {
        const sep = idx > 0 ? '<span class="tk-plus">+</span>' : "";
        const isLast = idx === keys.length - 1;
        const isCap = editableActionId && isLast && capturingId === editableActionId;
        if (editableActionId && isLast) {
          const text = isCap ? "Нажмите…" : formatKey(k);
          return `${sep}<button type="button" class="tk-key${isCap ? " is-capturing" : ""}" data-tk-rebind="${esc(editableActionId)}" title="Нажмите для переназначения">${esc(text)}</button>`;
        }
        return `${sep}<kbd class="tk-key">${esc(formatKey(k))}</kbd>`;
      })
      .join("");

  /** Compact status next to the screen title + mirrored into the rail. */
  const renderStatus = (): string => {
    const line = (level: string, text: string) =>
      `<span class="head-status"><span class="dot is-${level}"></span>${esc(text)}</span>`;
    const dir = getGameDir();
    if (!dir) return line("warn", "Укажите папку Game в разделе «Установка»");
    if (!state) return line("idle", "Чтение truekeys.ini…");
    if (state.conflicts.some((c) => c.severity === "error")) {
      return line("err", `Конфликтов: ${state.conflicts.length}`);
    }
    if (state.installed) {
      const ver = state.status?.version ? `v${state.status.version}` : "v0.6.2";
      const probs = state.status?.problems ?? 0;
      return probs > 0 ? line("warn", `TrueKeys ${ver} · проблем: ${probs}`) : line("ok", `TrueKeys ${ver} · 0 конфликтов`);
    }
    if (state.iniPresent) return line("ok", "truekeys.ini загружен");
    return line("warn", "truekeys.ini не найден в папке Game");
  };

  const pushRailStatus = () => {
    if (!state) return;
    const errs = state.conflicts.filter((c) => c.severity === "error").length;
    const probs = state.status?.problems ?? 0;
    if (errs > 0) ctx.setStatus(`Конфликтов: ${errs}`, "err");
    else if (state.installed) ctx.setStatus(probs > 0 ? `TrueKeys · проблем: ${probs}` : "TrueKeys установлен", probs > 0 ? "warn" : "ok");
    else if (!state.iniPresent) ctx.setStatus("truekeys.ini не найден", "warn");
  };

  const renderConflictsHtml = (): string => {
    if (!state || state.conflicts.length === 0) return "";
    return state.conflicts
      .map(
        (c) =>
          `<div class="banner${c.severity === "warning" ? " is-warn" : ""}"><strong>[${esc(c.key)}]</strong> ${esc(c.message)}</div>`
      )
      .join("");
  };

  const visibleActions = (): TkActionDef[] =>
    category === "all" ? TK_ACTIONS : TK_ACTIONS.filter((a) => a.category === category);

  const renderRowsHtml = (): string =>
    visibleActions()
      .map((def) => {
        const active = def.id === activeId;
        const keys = resolveKeys(def);
        const editableId = def.bind && state?.iniPresent ? def.id : undefined;
        return `<div class="row tk-row${active ? " is-active" : ""}" data-tk-id="${esc(def.id)}" tabindex="-1" role="option" aria-selected="${active}">
          <span class="row-text">
            <span class="tk-row-title-line">
              <span class="row-title">${esc(def.heading)}</span>
              ${def.hasVideo ? '<span class="tk-has-video" title="Есть видео-демонстрация"></span>' : ""}
            </span>
            <span class="row-sub">${esc(def.subtitle)}</span>
          </span>
          <span class="tk-row-keys">${renderKeyBadges(keys, editableId)}</span>
        </div>`;
      })
      .join("");

  const renderCounter = (): string => {
    const list = visibleActions();
    const idx = list.findIndex((a) => a.id === activeId);
    return `${idx + 1} / ${list.length}`;
  };

  const renderCaptionHtml = (def: TkActionDef): string => {
    const keys = resolveKeys(def);
    return `<div class="tk-caption-title-row">
      <h3>${esc(def.heading)}</h3>
      <div class="tk-caption-keys">${renderKeyBadges(keys)}</div>
    </div>
    <p class="tk-caption-desc">${esc(def.tip)}</p>
    <div class="tk-caption-notes">
      ${def.badge ? `<span class="tk-caption-note">${esc(def.badge)}</span>` : ""}
      ${def.bind ? `<span class="tk-caption-note">[${esc(def.bind.section)}] ${esc(def.bind.action)}</span>` : ""}
    </div>`;
  };

  const showPreviewFor = (def: TkActionDef) => {
    const caption = container.querySelector<HTMLElement>("#tk-caption");
    if (caption) caption.innerHTML = renderCaptionHtml(def);
    const stageTitle = container.querySelector<HTMLElement>("#tk-stage-title");
    if (stageTitle) stageTitle.textContent = def.categoryLabel;
    const counter = container.querySelector<HTMLElement>("#tk-count");
    if (counter) counter.textContent = renderCounter();

    const fallback = container.querySelector<HTMLElement>("#tk-fallback");
    const fallbackKeys = container.querySelector<HTMLElement>("#tk-fallback-keys");
    const fallbackHint = container.querySelector<HTMLElement>("#tk-fallback-hint");
    const vidA = container.querySelector<HTMLVideoElement>("#tk-vid-a");
    const vidB = container.querySelector<HTMLVideoElement>("#tk-vid-b");
    if (!vidA || !vidB || !fallback) return;

    if (!def.hasVideo) {
      vidA.classList.remove("is-shown");
      vidB.classList.remove("is-shown");
      currentVideoSrc = "";
      if (fallbackKeys) fallbackKeys.innerHTML = renderKeyBadges(resolveKeys(def));
      if (fallbackHint) fallbackHint.textContent = "Видео-превью для этой механики появится позже";
      fallback.classList.add("is-shown");
      return;
    }

    fallback.classList.remove("is-shown");
    const nextSrc = `/media/controls/${def.id}.webm`;
    if (nextSrc === currentVideoSrc) return;
    currentVideoSrc = nextSrc;

    const incoming = activeBuf === "a" ? vidB : vidA;
    const outgoing = activeBuf === "a" ? vidA : vidB;
    activeBuf = activeBuf === "a" ? "b" : "a";

    incoming.src = nextSrc;
    incoming.currentTime = 0;
    const swap = () => {
      if (currentVideoSrc !== nextSrc) return;
      incoming.classList.add("is-shown");
      outgoing.classList.remove("is-shown");
      void incoming.play().catch(() => undefined);
    };
    if (incoming.readyState >= 2) {
      swap();
    } else {
      incoming.addEventListener("loadeddata", swap, { once: true });
      incoming.load();
    }
  };

  const refreshDynamicParts = () => {
    const statusHost = container.querySelector<HTMLElement>("#tk-status-host");
    if (statusHost) statusHost.innerHTML = renderStatus();

    const conflictsHost = container.querySelector<HTMLElement>("#tk-conflicts-host");
    if (conflictsHost) conflictsHost.innerHTML = renderConflictsHtml();

    const rowsHost = container.querySelector<HTMLElement>("#tk-rows");
    if (rowsHost) rowsHost.innerHTML = renderRowsHtml();

    const activeDef = TK_ACTIONS.find((a) => a.id === activeId) ?? TK_ACTIONS[0];
    showPreviewFor(activeDef);
  };

  const loadFromDisk = async () => {
    const dir = getGameDir();
    if (!dir) {
      state = null;
      refreshDynamicParts();
      return;
    }
    try {
      state = await invoke<TrueKeysState>("load_truekeys", { gameDir: dir });
      pushRailStatus();
      refreshDynamicParts();
    } catch (err) {
      notify(String(err), true);
    }
  };

  const commitBind = async (def: TkActionDef, newToken: string) => {
    const dir = getGameDir();
    const oldKey = resolvePrimaryKey(def) ?? "";
    stopCapture();
    if (!def.bind || !dir || !state?.iniPresent) {
      refreshDynamicParts();
      return;
    }
    try {
      state = await invoke<TrueKeysState>("save_truekeys_bind", {
        gameDir: dir,
        section: def.bind.section,
        oldKey,
        newKey: newToken,
        actionRhs: def.bind.action,
      });
      pushRailStatus();
      refreshDynamicParts();
      const suffix =
        def.bind.section === "native"
          ? " (применится при следующем запуске игры)"
          : " (применено на лету за 1 сек)";
      notify(`${def.heading}: ${formatKey(newToken)}${suffix}`);
    } catch (err) {
      refreshDynamicParts();
      notify(String(err), true);
    }
  };

  const startCapture = (id: string) => {
    const def = TK_ACTIONS.find((a) => a.id === id);
    if (!def?.bind || !state?.iniPresent) return;
    stopCapture();
    capturingId = id;
    const rowsHost = container.querySelector<HTMLElement>("#tk-rows");
    if (rowsHost) rowsHost.innerHTML = renderRowsHtml();

    keyHandler = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.code === "Escape") {
        stopCapture();
        refreshDynamicParts();
        return;
      }
      const token = eventToToken(e);
      if (token) void commitBind(def, token);
    };

    mouseHandler = (e: MouseEvent) => {
      const target = e.target as HTMLElement | null;
      if (target?.dataset.tkRebind === id) return;
      e.preventDefault();
      e.stopPropagation();
      const token = mouseButtonToToken(e.button);
      if (token) void commitBind(def, token);
    };

    // Defer so the Enter / click that started capture is not captured itself.
    window.setTimeout(() => {
      if (capturingId !== id || !keyHandler || !mouseHandler) return;
      window.addEventListener("keydown", keyHandler, true);
      window.addEventListener("mousedown", mouseHandler, true);
    }, 0);
  };

  const selectRow = (id: string, scroll = false) => {
    activeId = id;
    container.querySelectorAll<HTMLElement>("#tk-rows .tk-row").forEach((r) => {
      const isAct = r.dataset.tkId === activeId;
      r.classList.toggle("is-active", isAct);
      r.setAttribute("aria-selected", String(isAct));
      if (isAct && scroll) r.scrollIntoView({ block: "nearest" });
    });
    const def = TK_ACTIONS.find((a) => a.id === activeId);
    if (def) showPreviewFor(def);
  };

  const setCategory = (next: TkCategory) => {
    category = next;
    container.querySelectorAll<HTMLElement>(".tabstrip-tab").forEach((b) => {
      const on = b.dataset.tab === category;
      b.classList.toggle("is-active", on);
      b.setAttribute("aria-selected", String(on));
    });
    const list = visibleActions();
    if (!list.some((a) => a.id === activeId) && list[0]) {
      activeId = list[0].id;
    }
    refreshDynamicParts();
  };

  const shiftCategory = (dir: number) => {
    const idx = TK_CATEGORIES.findIndex((c) => c.id === category);
    const next = TK_CATEGORIES[(idx + dir + TK_CATEGORIES.length) % TK_CATEGORIES.length];
    setCategory(next.id);
  };

  const activeDef = TK_ACTIONS.find((a) => a.id === activeId) ?? TK_ACTIONS[0];
  container.innerHTML = `
    <div class="screen tk-studio">
      <div class="screen-head">
        <div class="screen-title-row">
          <h1 class="screen-title">Управление</h1>
          <span id="tk-status-host">${renderStatus()}</span>
        </div>
        ${tabStripHtml(
          TK_CATEGORIES.map((c) => ({ id: c.id, text: c.text })),
          category
        )}
      </div>

      <div class="screen-body">
        <div class="col-list">
          <div class="list-scroll">
            <div id="tk-conflicts-host"></div>
            <div class="tk-rows" id="tk-rows" role="listbox">${renderRowsHtml()}</div>
          </div>
          <div class="list-foot">
            <span class="list-count" id="tk-count">${renderCounter()}</span>
            <span>Клик по клавише — переназначить</span>
          </div>
        </div>

        <div class="col-stage tk-stage-col">
          <div class="stage-head">
            <span class="stage-title" id="tk-stage-title">${esc(activeDef.categoryLabel)}</span>
            <span class="stage-stem"></span>
          </div>
          <div class="tk-stage">
            <div class="tk-video-mask" aria-hidden="true">
              <video id="tk-vid-a" class="tk-video-buf" muted loop playsinline autoplay preload="metadata"></video>
              <video id="tk-vid-b" class="tk-video-buf" muted loop playsinline autoplay preload="metadata"></video>
            </div>
            <div class="tk-stage-fallback" id="tk-fallback">
              <div class="tk-fallback-keys" id="tk-fallback-keys">${renderKeyBadges(resolveKeys(activeDef))}</div>
              <span class="tk-fallback-hint" id="tk-fallback-hint"></span>
            </div>
          </div>
          <div class="tk-caption" id="tk-caption">${renderCaptionHtml(activeDef)}</div>
        </div>
      </div>

      ${promptBarHtml([
        { id: "rebind", label: "Переназначить", key: "Enter" },
        { id: "reload", label: "Перечитать INI", key: "F5" },
        { id: "cancel", label: "Отмена", key: "Esc" },
      ])}
    </div>
  `;

  container.addEventListener("click", (e) => {
    const target = e.target as HTMLElement | null;
    if (!target) return;

    const rebindBtn = target.closest<HTMLElement>("[data-tk-rebind]");
    if (rebindBtn?.dataset.tkRebind) {
      e.stopPropagation();
      selectRow(rebindBtn.dataset.tkRebind);
      startCapture(rebindBtn.dataset.tkRebind);
      return;
    }

    const navBtn = target.closest<HTMLElement>("[data-tab-nav]");
    if (navBtn) {
      shiftCategory(Number(navBtn.dataset.tabNav));
      return;
    }

    const catBtn = target.closest<HTMLElement>("[data-tab]");
    if (catBtn?.dataset.tab) {
      setCategory(catBtn.dataset.tab as TkCategory);
      return;
    }

    const row = target.closest<HTMLElement>(".tk-row");
    if (row?.dataset.tkId) {
      selectRow(row.dataset.tkId);
      return;
    }

    const prompt = target.closest<HTMLElement>("[data-prompt]");
    if (prompt) {
      const id = prompt.dataset.prompt;
      if (id === "rebind") startCapture(activeId);
      else if (id === "reload") void loadFromDisk();
      else if (id === "cancel") {
        stopCapture();
        refreshDynamicParts();
      }
    }
  });

  const onKey = (e: KeyboardEvent) => {
    if (capturingId || isTyping(e)) return;
    const list = visibleActions();
    const idx = list.findIndex((a) => a.id === activeId);
    switch (e.code) {
      case "ArrowDown":
        e.preventDefault();
        if (list.length) selectRow(list[Math.min(list.length - 1, idx + 1)].id, true);
        break;
      case "ArrowUp":
        e.preventDefault();
        if (list.length) selectRow(list[Math.max(0, idx - 1)].id, true);
        break;
      case "KeyQ":
        e.preventDefault();
        shiftCategory(-1);
        break;
      case "KeyE":
        e.preventDefault();
        shiftCategory(1);
        break;
      case "Enter":
      case "NumpadEnter":
        if ((e.target as HTMLElement | null)?.tagName === "BUTTON") return;
        e.preventDefault();
        startCapture(activeId);
        break;
      case "F5":
        e.preventDefault();
        void loadFromDisk();
        break;
    }
  };
  window.addEventListener("keydown", onKey);

  showPreviewFor(activeDef);
  void loadFromDisk();

  return () => {
    stopCapture();
    window.removeEventListener("keydown", onKey);
  };
}

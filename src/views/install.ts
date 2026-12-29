import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { esc, isTyping, promptBarHtml, radioHtml, type ViewCtx } from "../ui";

export interface VodkaFileStatus {
  path: string;
  exists: boolean;
  enabledOff: boolean;
  promptsXbox: boolean;
  needsFix: boolean;
}

export interface RuntimeStatusInfo {
  raw: string;
  version: string | null;
  loads: number | null;
  problems: number | null;
}

export interface InstallStatus {
  gameDir: string;
  gameExe: string | null;
  gameSupported: boolean;
  loader: "missing" | "original" | "truekeysCurrent" | "truekeysOutdated" | "unknown";
  originalKept: boolean;
  iconsPresent: boolean;
  iniPresent: boolean;
  iniBackups: string[];
  vodkaIniEnabled: boolean;
  vodkaFiles: VodkaFileStatus[];
  runtimeStatus: RuntimeStatusInfo | null;
  runtimeVersion: string;
  canInstall: boolean;
  canRollback: boolean;
  blockingReason: string | null;
}

export interface ActionResult {
  status: InstallStatus;
  log: string[];
}

const STORAGE_GAME_DIR = "pavlec_controls_game_dir";
const STORAGE_VODKA_DIR = "pavlec_controls_vodka_dir";

function loaderLabel(loader: InstallStatus["loader"], version: string): { text: string; cls: string } {
  switch (loader) {
    case "truekeysCurrent":
      return { text: `TrueKeys v${version}`, cls: "badge-ok" };
    case "truekeysOutdated":
      return { text: "Старая версия TrueKeys — доступно обновление", cls: "badge-warn" };
    case "original":
      return { text: "Оригинал игры — готово к установке", cls: "badge-ok" };
    case "missing":
      return { text: "Файл отсутствует", cls: "badge-err" };
    case "unknown":
      return { text: "Сторонняя DLL", cls: "badge-err" };
  }
}

export function renderInstallView(container: HTMLElement, ctx: ViewCtx): () => void {
  let gameDir = localStorage.getItem(STORAGE_GAME_DIR) ?? "";
  let vodkaDir = localStorage.getItem(STORAGE_VODKA_DIR) ?? "";
  let overwriteIni = false;
  let fixVodka = true;
  let status: InstallStatus | null = null;
  let logs: string[] = ["Выберите папку Game (с game_scarlett_master.exe / game.exe)."];
  let busy = false;
  let errorText: string | null = null;

  const pushRailStatus = () => {
    if (!status) {
      ctx.setStatus(gameDir.trim() ? "Папка не проверена" : "Папка игры не выбрана", "idle");
      return;
    }
    const probs = status.runtimeStatus?.problems ?? 0;
    if (status.loader === "truekeysCurrent") {
      ctx.setStatus(probs > 0 ? `TrueKeys · проблем: ${probs}` : "TrueKeys установлен", probs > 0 ? "warn" : "ok");
    } else if (status.loader === "truekeysOutdated") {
      ctx.setStatus("Доступно обновление", "warn");
    } else if (status.loader === "original") {
      ctx.setStatus("Готово к установке", "idle");
    } else {
      ctx.setStatus("Проблема с папкой Game", "err");
    }
  };

  const installLabel = () =>
    status?.loader === "truekeysCurrent"
      ? "Переустановить TrueKeys"
      : status?.loader === "truekeysOutdated"
        ? "Обновить TrueKeys"
        : "Установить TrueKeys";

  const draw = () => {
    const loaderInfo = status ? loaderLabel(status.loader, status.runtimeVersion) : null;
    const hostFiles = status?.vodkaFiles ?? [];
    const hostNeedsFix = hostFiles.some((f) => f.needsFix);
    const hostSummary =
      hostFiles.length === 0
        ? { text: "Универсальный режим", cls: "badge-ok" }
        : hostNeedsFix
          ? { text: "bindings.ini: нужно Enabled=0", cls: "badge-warn" }
          : { text: `OK · файлов: ${hostFiles.length}`, cls: "badge-ok" };
    const canInstall = !busy && !!status?.canInstall;
    const canRollback = !busy && !!status?.canRollback;
    const canCheck = !busy && !!gameDir.trim();

    const ctxRow = (k: string, v: string, cls = "") =>
      `<div class="ctx-row"><span class="ctx-key">${esc(k)}</span><span class="ctx-val ${cls}">${esc(v)}</span></div>`;

    container.innerHTML = `
      <div class="screen">
        <div class="screen-head">
          <div class="screen-title-row">
            <h1 class="screen-title">Установка</h1>
            ${busy ? `<span class="head-status"><span class="dot is-warn"></span>Выполняется…</span>` : ""}
          </div>
        </div>

        <div class="screen-body">
          <div class="col-list">
            <div class="list-scroll">
              <h3 class="sec-title">Папка игры</h3>
              <div class="field">
                <label class="field-label" for="gameDirInput">Папка Game · game_scarlett_master.exe / game.exe</label>
                <div class="path-field">
                  <input id="gameDirInput" type="text" value="${esc(gameDir)}" placeholder="D:\\...\\Game" spellcheck="false" />
                  <button id="browseGameBtn" class="btn-ghost" ${busy ? "disabled" : ""}>Обзор</button>
                </div>
              </div>
              <div class="field">
                <label class="field-label" for="vodkaDirInput">Папка VODKA / larp-хоста · необязательно</label>
                <div class="path-field">
                  <input id="vodkaDirInput" type="text" value="${esc(vodkaDir)}" placeholder="Пусто — авто-режим для любого порта" spellcheck="false" />
                  <button id="browseVodkaBtn" class="btn-ghost" ${busy ? "disabled" : ""}>Обзор</button>
                </div>
              </div>

              <h3 class="sec-title">Параметры установки</h3>
              <button type="button" class="row" id="fixVodkaRow">
                <span class="row-text">
                  <span class="row-title">Совместимость с хостом</span>
                  <span class="row-sub">Отключить КМ-эмуляцию VODKA / LarpCity в bindings.ini</span>
                </span>
                ${radioHtml(fixVodka)}
              </button>
              <button type="button" class="row" id="overwriteIniRow">
                <span class="row-text">
                  <span class="row-title">Заменить truekeys.ini эталоном</span>
                  <span class="row-sub">RDR2 + GTA VI, старый конфиг уйдёт в бэкап</span>
                </span>
                ${radioHtml(overwriteIni)}
              </button>

              <h3 class="sec-title">Действия</h3>
              ${errorText ? `<div class="banner">${esc(errorText)}</div>` : ""}
              ${status?.blockingReason ? `<div class="banner">${esc(status.blockingReason)}</div>` : ""}
              <button type="button" class="row${canInstall ? " is-active" : ""}" id="installBtn" ${canInstall ? "" : "disabled"}>
                <span class="row-title">${esc(installLabel())}</span>
                <kbd class="tk-key">Enter</kbd>
              </button>
              <button type="button" class="row" id="fixVodkaBtn" ${busy || !status ? "disabled" : ""}>
                <span class="row-text">
                  <span class="row-title">Патч bindings.ini</span>
                  <span class="row-sub">Принудительно Enabled=0, Prompts=xbox</span>
                </span>
              </button>
              <button type="button" class="row${canRollback ? " row-danger" : ""}" id="rollbackBtn" ${canRollback ? "" : "disabled"}>
                <span class="row-text">
                  <span class="row-title">Удалить / Полный откат</span>
                  <span class="row-sub">Вернуть оригинальную DLL и убрать файлы TrueKeys</span>
                </span>
                <kbd class="tk-key">Del</kbd>
              </button>
            </div>
            <div class="list-foot">
              <span>Сейвы и кэш шейдеров не затрагиваются</span>
            </div>
          </div>

          <div class="col-stage">
            <div class="ctx">
              <h2 class="ctx-title">Состояние папки Game</h2>
              ${
                status
                  ? `
                ${ctxRow("Исполняемый файл", status.gameSupported ? `${status.gameExe ?? "OK"} · поддерживается` : "Не найден", status.gameSupported ? "badge-ok" : "badge-err")}
                ${ctxRow("FidelityFX Loader", loaderInfo?.text ?? "", loaderInfo?.cls ?? "")}
                ${ctxRow("Бэкап оригинала", status.originalKept ? "Сохранён" : "Ещё не создан", status.originalKept ? "badge-ok" : "badge-warn")}
                ${ctxRow("Иконки · конфиг · бэкапы", `${status.iconsPresent ? "OK" : "нет"} · ${status.iniPresent ? "OK" : "нет"} · ${status.iniBackups.length}`)}
                ${ctxRow("Хост", hostSummary.text, hostSummary.cls)}
                ${
                  status.runtimeStatus
                    ? ctxRow(
                        "Рантайм",
                        `v${status.runtimeStatus.version ?? "?"} · загрузок ${status.runtimeStatus.loads ?? "?"} · проблем ${status.runtimeStatus.problems ?? "?"}`,
                        (status.runtimeStatus.problems ?? 0) === 0 ? "badge-ok" : "badge-err"
                      )
                    : ""
                }`
                  : `<div class="ctx-empty">Папка ещё не проверена</div>`
              }
            </div>
            <div class="ctx" style="flex:1;margin-top:26px;">
              <h2 class="ctx-title">Журнал операций</h2>
              <div class="log">${esc(logs.join("\n"))}</div>
            </div>
          </div>
        </div>

        ${promptBarHtml([
          { id: "check", label: "Проверить", key: "F5", disabled: !canCheck },
          { id: "install", label: "Установить", key: "Enter", disabled: !canInstall },
          { id: "rollback", label: "Откат", key: "Del", disabled: !canRollback },
        ])}
      </div>
    `;

    bindEvents();
  };

  const inspect = async () => {
    if (!gameDir.trim()) return;
    busy = true;
    errorText = null;
    draw();
    try {
      localStorage.setItem(STORAGE_GAME_DIR, gameDir.trim());
      localStorage.setItem(STORAGE_VODKA_DIR, vodkaDir.trim());
      status = await invoke<InstallStatus>("inspect_game_dir", {
        gameDir: gameDir.trim(),
        vodkaDir: vodkaDir.trim() || null,
      });
    } catch (err) {
      status = null;
      errorText = String(err);
    } finally {
      busy = false;
      pushRailStatus();
      draw();
    }
  };

  const runAction = async (command: string, args: Record<string, unknown>) => {
    busy = true;
    errorText = null;
    draw();
    try {
      const res = await invoke<ActionResult>(command, args);
      status = res.status;
      logs = res.log;
    } catch (err) {
      errorText = String(err);
    } finally {
      busy = false;
      pushRailStatus();
      draw();
    }
  };

  const syncInputs = () => {
    const gameInput = container.querySelector<HTMLInputElement>("#gameDirInput");
    const vodkaInput = container.querySelector<HTMLInputElement>("#vodkaDirInput");
    if (gameInput) gameDir = gameInput.value;
    if (vodkaInput) vodkaDir = vodkaInput.value;
  };

  const doCheck = () => {
    syncInputs();
    void inspect();
  };

  const doInstall = () => {
    if (busy || !status?.canInstall) return;
    void runAction("install_truekeys", {
      gameDir: gameDir.trim(),
      vodkaDir: vodkaDir.trim() || null,
      overwriteIni,
      fixVodka,
    });
  };

  const doRollback = () => {
    if (busy || !status?.canRollback) return;
    void runAction("rollback_truekeys", {
      gameDir: gameDir.trim(),
      vodkaDir: vodkaDir.trim() || null,
      removeIniAndBackups: true,
    });
  };

  const bindEvents = () => {
    const gameInput = container.querySelector<HTMLInputElement>("#gameDirInput");
    const vodkaInput = container.querySelector<HTMLInputElement>("#vodkaDirInput");
    gameInput?.addEventListener("change", () => {
      gameDir = gameInput.value;
    });
    vodkaInput?.addEventListener("change", () => {
      vodkaDir = vodkaInput.value;
    });

    container.querySelector("#fixVodkaRow")?.addEventListener("click", () => {
      syncInputs();
      fixVodka = !fixVodka;
      draw();
    });
    container.querySelector("#overwriteIniRow")?.addEventListener("click", () => {
      syncInputs();
      overwriteIni = !overwriteIni;
      draw();
    });

    container.querySelector("#browseGameBtn")?.addEventListener("click", async () => {
      const picked = await open({ directory: true, multiple: false, title: "Выберите папку Game" });
      if (typeof picked === "string") {
        gameDir = picked;
        await inspect();
      }
    });

    container.querySelector("#browseVodkaBtn")?.addEventListener("click", async () => {
      const picked = await open({ directory: true, multiple: false, title: "Выберите папку VODKA" });
      if (typeof picked === "string") {
        vodkaDir = picked;
        if (gameDir.trim()) {
          await inspect();
        } else {
          draw();
        }
      }
    });

    container.querySelector("#installBtn")?.addEventListener("click", doInstall);
    container.querySelector("#rollbackBtn")?.addEventListener("click", doRollback);
    container.querySelector("#fixVodkaBtn")?.addEventListener("click", () => {
      void runAction("fix_vodka_only", {
        gameDir: gameDir.trim(),
        vodkaDir: vodkaDir.trim() || null,
      });
    });

    container.querySelectorAll<HTMLButtonElement>("[data-prompt]").forEach((btn) => {
      btn.addEventListener("click", () => {
        const id = btn.dataset.prompt;
        if (id === "check") doCheck();
        else if (id === "install") doInstall();
        else if (id === "rollback") doRollback();
      });
    });
  };

  const onKey = (e: KeyboardEvent) => {
    if (e.key === "F5") {
      e.preventDefault();
      doCheck();
      return;
    }
    if (e.key === "Enter" && isTyping(e)) {
      e.preventDefault();
      doCheck();
      return;
    }
    if (isTyping(e)) return;
    if (e.key === "Enter") {
      // A focused button activates itself natively — don't double-fire.
      if ((e.target as HTMLElement | null)?.tagName === "BUTTON") return;
      e.preventDefault();
      doInstall();
    } else if (e.key === "Delete") {
      e.preventDefault();
      doRollback();
    }
  };
  window.addEventListener("keydown", onKey);

  draw();
  pushRailStatus();
  if (gameDir.trim()) {
    void inspect();
  }

  return () => {
    window.removeEventListener("keydown", onKey);
  };
}

import { invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import type { TrueKeysState } from "./bindings";
import { esc, isTyping, promptBarHtml, radioHtml, sliderHtml, stepperHtml, tabStripHtml, type ViewCtx } from "../ui";

interface PresetInfo {
  id: string;
  name: string;
  description: string;
}

type TabId = "mouse" | "flight" | "arm" | "pressure" | "presets";
type Sec = "mouse" | "options";

const TABS: { id: TabId; text: string }[] = [
  { id: "mouse", text: "Мышь и камера" },
  { id: "flight", text: "Авиа-штурвал" },
  { id: "arm", text: "Гидравлика" },
  { id: "pressure", text: "Курки" },
  { id: "presets", text: "Пресеты" },
];

interface BaseDef {
  id: string;
  tab: TabId;
  label: string;
  desc: string;
}
interface SliderDef extends BaseDef {
  kind: "slider";
  sec: Sec;
  key: string;
  min: number;
  max: number;
  step: number;
  def: number;
  int?: boolean;
}
interface ToggleDef extends BaseDef {
  kind: "toggle";
  sec: Sec;
  key: string;
  def: boolean;
  style: "tf" | "onoff";
}
interface StepperDef extends BaseDef {
  kind: "stepper";
  sec: Sec;
  key: string;
  def: string;
  options: { value: string; label: string }[];
}
interface InfoDef extends BaseDef {
  kind: "info";
  value: (m: Record<string, string>) => string;
}
interface ActionDef extends BaseDef {
  kind: "action";
  action: string;
  sub?: string;
}
type SettingDef = SliderDef | ToggleDef | StepperDef | InfoDef | ActionDef;

const SETTINGS: SettingDef[] = [
  // Мышь и камера
  { id: "sensitivity", tab: "mouse", kind: "slider", sec: "mouse", key: "sensitivity", min: 0.2, max: 3, step: 0.05, def: 1, label: "Общая чувствительность", desc: "Базовая скорость камеры пешком. Остальные множители считаются относительно неё." },
  { id: "aim_sensitivity", tab: "mouse", kind: "slider", sec: "mouse", key: "aim_sensitivity", min: 0.1, max: 2, step: 0.05, def: 0.7, label: "Чувствительность прицела", desc: "Множитель скорости камеры при прицеливании (ПКМ) и в оптике." },
  { id: "vehicle_sensitivity", tab: "mouse", kind: "slider", sec: "mouse", key: "vehicle_sensitivity", min: 0.2, max: 3, step: 0.05, def: 1, label: "Камера в транспорте", desc: "Скорость обзора мышью за рулём авто, байка и лодки." },
  { id: "vertical_sensitivity", tab: "mouse", kind: "slider", sec: "mouse", key: "vertical_sensitivity", min: 0.2, max: 2, step: 0.05, def: 1, label: "Вертикальная ось", desc: "Отдельный множитель для движения камеры вверх-вниз." },
  { id: "invert_y", tab: "mouse", kind: "toggle", sec: "mouse", key: "invert_y", def: false, style: "tf", label: "Инверсия оси Y", desc: "Мышь вверх — камера вниз. Как в авиасимуляторах." },
  { id: "vehicle_auto_center", tab: "mouse", kind: "stepper", sec: "mouse", key: "vehicle_auto_center", def: "auto", options: [ { value: "off", label: "Выкл" }, { value: "auto", label: "Авто" }, { value: "on", label: "Как в игре" } ], label: "Автоцентровка в транспорте", desc: "Выкл — камера остаётся там, куда вы её повернули. Авто — возвращается через 1.5 сек простоя мыши. Как в игре — всегда тянется назад." },
  { id: "host_pad", tab: "mouse", kind: "stepper", sec: "options", key: "host_pad", def: "auto", options: [ { value: "auto", label: "Авто" }, { value: "ignore", label: "Только КМ" }, { value: "keep", label: "Пропускать" } ], label: "Геймпад хоста", desc: "Авто — переключение между КМ и геймпадом на лету. Только КМ — геймпад хоста игнорируется. Пропускать — оба устройства активны одновременно." },
  // Авиа-штурвал
  { id: "fly_mouse", tab: "flight", kind: "toggle", sec: "mouse", key: "fly_mouse", def: true, style: "tf", label: "Штурвал мышью", desc: "Управление самолётом и вертолётом мышью как виртуальным штурвалом (flight.rs)." },
  { id: "fly_keys", tab: "flight", kind: "info", value: (m) => `${m.fly_mouse_key ?? "Mouse1"} / ${m.fly_mouse_toggle ?? "CapsLock"}`, label: "Удержание / фиксация", desc: "Удерживайте первую клавишу для штурвала или нажмите вторую, чтобы зафиксировать режим." },
  { id: "fly_sensitivity", tab: "flight", kind: "slider", sec: "mouse", key: "fly_sensitivity", min: 0.2, max: 2.5, step: 0.05, def: 1, label: "Отклик штурвала", desc: "Насколько сильно движение мыши отклоняет рули." },
  { id: "fly_return", tab: "flight", kind: "slider", sec: "mouse", key: "fly_return", min: 0, max: 2.5, step: 0.05, def: 1, label: "Возврат к центру", desc: "Скорость самоцентрирования штурвала. 0 — штурвал остаётся в отклонённом положении." },
  { id: "fly_invert_y", tab: "flight", kind: "toggle", sec: "mouse", key: "fly_invert_y", def: false, style: "tf", label: "Инверсия тангажа", desc: "Мышь на себя — нос вверх, как в настоящем самолёте." },
  // Гидравлика
  { id: "arm_mouse", tab: "arm", kind: "toggle", sec: "mouse", key: "arm_mouse", def: true, style: "tf", label: "Гидравлика мышью", desc: "Аналоговое управление стрелой и ковшом спецтехники мышью при зажатой СКМ (machinery.rs). R + СКМ — второе колено." },
  { id: "arm_key", tab: "arm", kind: "info", value: (m) => m.arm_mouse_key ?? "Mouse3", label: "Клавиша гидравлики", desc: "Кнопка, при удержании которой мышь управляет гидравликой." },
  { id: "arm_sensitivity", tab: "arm", kind: "slider", sec: "mouse", key: "arm_sensitivity", min: 0.2, max: 2.5, step: 0.05, def: 1, label: "Отклик гидравлики", desc: "Скорость движения стрелы относительно хода мыши." },
  { id: "arm_return", tab: "arm", kind: "slider", sec: "mouse", key: "arm_return", min: 0, max: 2.5, step: 0.05, def: 1, label: "Возврат гидравлики", desc: "Как быстро ось возвращается в нейтраль после отпускания." },
  { id: "arm_invert_y", tab: "arm", kind: "toggle", sec: "mouse", key: "arm_invert_y", def: false, style: "tf", label: "Инверсия оси Y", desc: "Переворачивает вертикальную ось управления стрелой." },
  // Курки
  { id: "pressure_key", tab: "pressure", kind: "stepper", sec: "options", key: "pressure_key", def: "Mouse5", options: [ { value: "Mouse5", label: "MB5" }, { value: "Mouse4", label: "MB4" }, { value: "F5", label: "F5" }, { value: "Pause", label: "Pause" }, { value: "", label: "Выкл" } ], label: "Клавиша шкалы", desc: "Зажмите и ведите мышь, чтобы плавно дозировать силу курка: спортзал, дрель сейфа, плавный газ." },
  { id: "pressure_counts", tab: "pressure", kind: "slider", sec: "options", key: "pressure_counts", min: 150, max: 1200, step: 25, def: 500, int: true, label: "Ход мыши 0–100%", desc: "Сколько отсчётов мыши нужно, чтобы пройти шкалу от нуля до полного нажатия." },
  { id: "pressure_note", tab: "pressure", kind: "toggle", sec: "options", key: "pressure_note", def: false, style: "onoff", label: "Подсказка при загрузке", desc: "Показывать напоминание о шкале курков при входе в мир." },
  // Пресеты (статичные действия; сами пресеты добавляются динамически)
  { id: "restore", tab: "presets", kind: "action", action: "restore", label: "Восстановить из бэкапа", sub: "Последний автобэкап truekeys.ini", desc: "Вернуть последний автоматически сохранённый truekeys.ini." },
  { id: "import", tab: "presets", kind: "action", action: "import", label: "Импорт truekeys.ini", sub: "Конфиг из чата или с другого ПК", desc: "Загрузить чужой конфиг. Текущий сохранится в бэкап." },
  { id: "export", tab: "presets", kind: "action", action: "export", label: "Экспорт truekeys.ini", sub: "Поделиться своим конфигом", desc: "Сохранить текущий truekeys.ini в выбранную папку." },
];

function parseBool(val: string | undefined, fallback: boolean): boolean {
  if (!val) return fallback;
  const v = val.trim().toLowerCase();
  if (v === "true" || v === "on" || v === "1" || v === "yes") return true;
  if (v === "false" || v === "off" || v === "0" || v === "no") return false;
  return fallback;
}

function parseNum(val: string | undefined, fallback: number): number {
  const n = Number.parseFloat(val ?? "");
  return Number.isFinite(n) ? n : fallback;
}

export function renderTuningView(container: HTMLElement, ctx: ViewCtx): () => void {
  const { getGameDir, notify } = ctx;
  let state: TrueKeysState | null = null;
  let presets: PresetInfo[] = [];
  let busy = false;
  let tab: TabId = "mouse";
  const activeByTab: Partial<Record<TabId, string>> = {};
  const local: Record<string, string> = {};
  const timers: Record<string, number> = {};

  const raw = (sec: Sec, key: string): string | undefined => local[`${sec}.${key}`] ?? state?.[sec]?.[key];

  const tabSettings = (): SettingDef[] => {
    if (tab !== "presets") return SETTINGS.filter((s) => s.tab === tab);
    const presetRows: ActionDef[] = presets.map((p) => ({
      id: `preset:${p.id}`,
      tab: "presets",
      kind: "action",
      action: `apply:${p.id}`,
      label: p.name,
      sub: "Применить эталон с автобэкапом",
      desc: p.description,
    }));
    return [...presetRows, ...SETTINGS.filter((s) => s.tab === "presets")];
  };

  const activeDef = (): SettingDef | undefined => {
    const list = tabSettings();
    return list.find((s) => s.id === activeByTab[tab]) ?? list[0];
  };

  const iniReady = () => !!state?.iniPresent;

  const isEnabled = (def: SettingDef): boolean => {
    if (busy) return false;
    if (def.kind === "action") {
      if (def.action === "restore") return !!state?.backupPresent;
      if (def.action === "export") return iniReady();
      return !!getGameDir();
    }
    if (def.kind === "info") return true;
    return iniReady();
  };

  const sliderValue = (def: SliderDef) => parseNum(raw(def.sec, def.key), def.def);
  const fmtSlider = (def: SliderDef, v: number) => (def.int ? String(Math.round(v)) : v.toFixed(2));
  const toggleValue = (def: ToggleDef) => parseBool(raw(def.sec, def.key), def.def);
  const stepperIndex = (def: StepperDef) => {
    const cur = (raw(def.sec, def.key) ?? def.def).toLowerCase();
    const i = def.options.findIndex((o) => o.value.toLowerCase() === cur);
    return i < 0 ? 0 : i;
  };

  const rowRightHtml = (def: SettingDef): string => {
    switch (def.kind) {
      case "slider": {
        const v = sliderValue(def);
        return sliderHtml(((v - def.min) / (def.max - def.min)) * 100, fmtSlider(def, v));
      }
      case "toggle": {
        const on = toggleValue(def);
        return `<span class="row-right">${on ? "Вкл" : "Выкл"} ${radioHtml(on)}</span>`;
      }
      case "stepper": {
        const i = stepperIndex(def);
        return stepperHtml(def.options[i].label, i, def.options.length);
      }
      case "info":
        return `<span class="row-right">${esc(def.value(state?.mouse ?? {}))}</span>`;
      case "action":
        return `<span class="row-right">›</span>`;
    }
  };

  const rowHtml = (def: SettingDef, active: boolean): string => {
    const enabled = isEnabled(def);
    const sub = def.kind === "action" && def.sub ? `<span class="row-sub">${esc(def.sub)}</span>` : "";
    return `<div class="row${active ? " is-active" : ""}${enabled ? "" : " is-disabled"}" data-id="${esc(def.id)}" role="option" aria-selected="${active}">
      <span class="row-text"><span class="row-title">${esc(def.label)}</span>${sub}</span>
      ${rowRightHtml(def)}
    </div>`;
  };

  const detailHtml = (def: SettingDef | undefined): string => {
    const tabText = TABS.find((t) => t.id === tab)?.text ?? "";
    if (!def) return `<h2 class="ctx-title">${esc(tabText)}</h2><div class="ctx-empty">Нет параметров</div>`;
    let big = "";
    let ini = "";
    if (def.kind === "slider") {
      big = fmtSlider(def, sliderValue(def));
      ini = `[${def.sec}] ${def.key} = ${raw(def.sec, def.key) ?? "—"}`;
    } else if (def.kind === "toggle") {
      big = toggleValue(def) ? "Вкл" : "Выкл";
      ini = `[${def.sec}] ${def.key} = ${raw(def.sec, def.key) ?? "—"}`;
    } else if (def.kind === "stepper") {
      big = def.options[stepperIndex(def)].label;
      ini = `[${def.sec}] ${def.key} = ${raw(def.sec, def.key) ?? "—"}`;
    } else if (def.kind === "info") {
      big = def.value(state?.mouse ?? {});
    }
    const hint =
      def.kind === "action"
        ? "Enter или повторный клик — выполнить"
        : def.kind === "slider" || def.kind === "stepper"
          ? "← / → — изменить значение"
          : def.kind === "toggle"
            ? "Enter или клик — переключить"
            : "";
    return `<h2 class="ctx-title">${esc(tabText)}</h2>
      <div class="tn-detail">
        <h3>${esc(def.label)}</h3>
        ${big ? `<div class="tn-big-value">${esc(big)}</div>` : ""}
        <p>${esc(def.desc)}</p>
        ${ini ? `<div class="tn-ini">${esc(ini)}</div>` : ""}
        ${hint ? `<div class="tn-ini">${esc(hint)}</div>` : ""}
      </div>`;
  };

  const draw = () => {
    const prevScroll = container.querySelector<HTMLElement>(".list-scroll")?.scrollTop ?? 0;
    const list = tabSettings();
    const act = activeDef();
    const idx = act ? list.indexOf(act) : -1;
    container.innerHTML = `
      <div class="screen">
        <div class="screen-head">
          <div class="screen-title-row">
            <h1 class="screen-title">Настройки</h1>
            ${busy ? `<span class="head-status"><span class="dot is-warn"></span>Выполняется…</span>` : ""}
          </div>
          ${tabStripHtml(TABS, tab)}
        </div>
        <div class="screen-body">
          <div class="col-list">
            <div class="list-scroll">
              ${
                !iniReady() && tab !== "presets"
                  ? `<div class="banner is-warn">Сначала выберите папку Game и установите TrueKeys в разделе «Установка».</div>`
                  : ""
              }
              ${list.map((d) => rowHtml(d, d === act)).join("")}
            </div>
            <div class="list-foot">
              <span class="list-count">${idx + 1} / ${list.length}</span>
              <span>Изменения применяются в игре на лету</span>
            </div>
          </div>
          <div class="col-stage">
            <div class="ctx">${detailHtml(act)}</div>
          </div>
        </div>
        ${promptBarHtml([
          { id: "activate", label: "Выбрать", key: "Enter" },
          { id: "dec", label: "Меньше", key: "←" },
          { id: "inc", label: "Больше", key: "→" },
        ])}
      </div>`;
    const scroller = container.querySelector<HTMLElement>(".list-scroll");
    if (scroller) scroller.scrollTop = prevScroll;
  };

  const load = async () => {
    const dir = getGameDir();
    try {
      presets = await invoke<PresetInfo[]>("list_presets");
      state = dir ? await invoke<TrueKeysState>("load_truekeys", { gameDir: dir }) : null;
    } catch (err) {
      notify(String(err), true);
    }
    draw();
  };

  const saveOpt = async (sec: Sec, key: string, value: string) => {
    const dir = getGameDir();
    if (!dir || !state?.iniPresent) return;
    try {
      state = await invoke<TrueKeysState>("save_truekeys_option", { gameDir: dir, section: sec, key, value });
      notify(`[${sec}] ${key} = ${value} (применено на лету)`);
    } catch (err) {
      notify(String(err), true);
    } finally {
      if (local[`${sec}.${key}`] === value) delete local[`${sec}.${key}`];
      draw();
    }
  };

  const setValue = (sec: Sec, key: string, value: string, debounceMs = 0) => {
    const k = `${sec}.${key}`;
    local[k] = value;
    draw();
    if (timers[k]) window.clearTimeout(timers[k]);
    if (debounceMs > 0) {
      timers[k] = window.setTimeout(() => void saveOpt(sec, key, value), debounceMs);
    } else {
      void saveOpt(sec, key, value);
    }
  };

  const runBusy = async (fn: () => Promise<void>) => {
    busy = true;
    draw();
    try {
      await fn();
    } catch (err) {
      notify(String(err), true);
    } finally {
      busy = false;
      draw();
    }
  };

  const runAction = async (def: ActionDef) => {
    const dir = getGameDir();
    if (!dir || !isEnabled(def)) return;
    if (def.action.startsWith("apply:")) {
      await runBusy(async () => {
        state = await invoke<TrueKeysState>("apply_preset", { gameDir: dir, presetId: def.action.slice(6) });
        notify("Эталонный пресет применён (старый truekeys.ini сохранён в бэкап)");
      });
    } else if (def.action === "restore") {
      await runBusy(async () => {
        const [nextState, backupName] = await invoke<[TrueKeysState, string]>("restore_latest_backup", { gameDir: dir });
        state = nextState;
        notify(`Конфиг восстановлен из ${backupName}`);
      });
    } else if (def.action === "export") {
      const dest = await save({
        title: "Экспорт truekeys.ini",
        defaultPath: "truekeys.ini",
        filters: [{ name: "INI config", extensions: ["ini"] }],
      });
      if (!dest) return;
      try {
        await invoke("export_truekeys_ini", { gameDir: dir, destPath: dest });
        notify(`Экспортировано в ${dest}`);
      } catch (err) {
        notify(String(err), true);
      }
    } else if (def.action === "import") {
      const src = await open({
        title: "Импорт truekeys.ini",
        multiple: false,
        filters: [{ name: "INI config", extensions: ["ini"] }],
      });
      if (typeof src !== "string") return;
      await runBusy(async () => {
        state = await invoke<TrueKeysState>("import_truekeys_ini", { gameDir: dir, srcPath: src });
        notify("Конфиг импортирован (предыдущий сохранён в бэкап)");
      });
    }
  };

  /** Left / right adjustment (dir = -1 | 1). */
  const adjust = (def: SettingDef, dir: number) => {
    if (!isEnabled(def)) return;
    if (def.kind === "slider") {
      const v = Math.min(def.max, Math.max(def.min, sliderValue(def) + dir * def.step));
      setValue(def.sec, def.key, fmtSlider(def, v), 350);
    } else if (def.kind === "stepper") {
      const n = def.options.length;
      const i = (stepperIndex(def) + dir + n) % n;
      setValue(def.sec, def.key, def.options[i].value);
    } else if (def.kind === "toggle") {
      toggle(def);
    }
  };

  const toggle = (def: ToggleDef) => {
    if (!isEnabled(def)) return;
    const on = !toggleValue(def);
    setValue(def.sec, def.key, def.style === "onoff" ? (on ? "on" : "off") : on ? "true" : "false");
  };

  const activate = (def: SettingDef) => {
    if (def.kind === "toggle") toggle(def);
    else if (def.kind === "stepper") adjust(def, 1);
    else if (def.kind === "action") void runAction(def);
  };

  const select = (id: string) => {
    activeByTab[tab] = id;
    draw();
  };

  const shiftTab = (dir: number) => {
    const i = TABS.findIndex((t) => t.id === tab);
    tab = TABS[(i + dir + TABS.length) % TABS.length].id;
    draw();
  };

  const findDef = (id: string) => tabSettings().find((s) => s.id === id);

  container.addEventListener("click", (e) => {
    const target = e.target as HTMLElement | null;
    if (!target) return;

    const navBtn = target.closest<HTMLElement>("[data-tab-nav]");
    if (navBtn) return shiftTab(Number(navBtn.dataset.tabNav));

    const tabBtn = target.closest<HTMLElement>("[data-tab]");
    if (tabBtn?.dataset.tab) {
      tab = tabBtn.dataset.tab as TabId;
      draw();
      return;
    }

    const prompt = target.closest<HTMLElement>("[data-prompt]");
    if (prompt) {
      const def = activeDef();
      if (!def) return;
      if (prompt.dataset.prompt === "activate") activate(def);
      else adjust(def, prompt.dataset.prompt === "inc" ? 1 : -1);
      return;
    }

    const row = target.closest<HTMLElement>(".row[data-id]");
    if (!row?.dataset.id) return;
    const def = findDef(row.dataset.id);
    if (!def) return;
    const wasActive = activeDef() === def;
    activeByTab[tab] = def.id;

    const chev = target.closest<HTMLElement>("[data-step]");
    if (chev && def.kind === "stepper") {
      adjust(def, Number(chev.dataset.step));
      return;
    }
    if (def.kind === "toggle") return toggle(def);
    if (def.kind === "action" && wasActive) {
      draw();
      void runAction(def);
      return;
    }
    draw();
  });

  // Slider drag: live DOM update, save on release.
  container.addEventListener("pointerdown", (e) => {
    const track = (e.target as HTMLElement | null)?.closest<HTMLElement>("[data-slider-track]");
    const row = track?.closest<HTMLElement>(".row[data-id]");
    if (!track || !row?.dataset.id) return;
    const def = findDef(row.dataset.id);
    if (!def || def.kind !== "slider" || !isEnabled(def)) return;
    e.preventDefault();
    if (activeByTab[tab] !== def.id) {
      activeByTab[tab] = def.id;
      row.classList.add("is-active");
      container.querySelectorAll<HTMLElement>(".row.is-active").forEach((r) => {
        if (r !== row) r.classList.remove("is-active");
      });
    }
    let value = sliderValue(def);
    const apply = (clientX: number) => {
      const rect = track.getBoundingClientRect();
      const t = Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
      const steps = Math.round((t * (def.max - def.min)) / def.step);
      value = Math.min(def.max, def.min + steps * def.step);
      const pct = ((value - def.min) / (def.max - def.min)) * 100;
      track.querySelector<HTMLElement>(".slider-fill")!.style.width = `${pct}%`;
      track.querySelector<HTMLElement>(".slider-thumb")!.style.left = `${pct}%`;
      const out = row.querySelector<HTMLElement>(".slider-out");
      if (out) out.textContent = fmtSlider(def, value);
      const big = container.querySelector<HTMLElement>(".tn-big-value");
      if (big) big.textContent = fmtSlider(def, value);
    };
    apply(e.clientX);
    track.setPointerCapture(e.pointerId);
    const move = (ev: PointerEvent) => apply(ev.clientX);
    const up = () => {
      track.removeEventListener("pointermove", move);
      track.removeEventListener("pointerup", up);
      track.removeEventListener("pointercancel", up);
      setValue(def.sec, def.key, fmtSlider(def, value));
    };
    track.addEventListener("pointermove", move);
    track.addEventListener("pointerup", up);
    track.addEventListener("pointercancel", up);
  });

  const onKey = (e: KeyboardEvent) => {
    if (isTyping(e)) return;
    const list = tabSettings();
    const def = activeDef();
    const idx = def ? list.indexOf(def) : -1;
    switch (e.code) {
      case "ArrowDown":
        e.preventDefault();
        if (list.length) select(list[Math.min(list.length - 1, idx + 1)].id);
        break;
      case "ArrowUp":
        e.preventDefault();
        if (list.length) select(list[Math.max(0, idx - 1)].id);
        break;
      case "ArrowLeft":
        e.preventDefault();
        if (def) adjust(def, -1);
        break;
      case "ArrowRight":
        e.preventDefault();
        if (def) adjust(def, 1);
        break;
      case "Enter":
      case "NumpadEnter":
      case "Space":
        if ((e.target as HTMLElement | null)?.tagName === "BUTTON") return;
        e.preventDefault();
        if (def) activate(def);
        break;
      case "KeyQ":
        e.preventDefault();
        shiftTab(-1);
        break;
      case "KeyE":
        e.preventDefault();
        shiftTab(1);
        break;
      case "F5":
        e.preventDefault();
        void load();
        break;
    }
    if (e.code === "ArrowDown" || e.code === "ArrowUp") {
      container.querySelector<HTMLElement>(".row.is-active")?.scrollIntoView({ block: "nearest" });
    }
  };
  window.addEventListener("keydown", onKey);

  draw();
  void load();

  return () => {
    window.removeEventListener("keydown", onKey);
    // Flush pending debounced slider saves instead of dropping them.
    Object.entries(timers).forEach(([k, t]) => {
      window.clearTimeout(t);
      const value = local[k];
      if (value === undefined) return;
      const [sec, key] = k.split(".") as [Sec, string];
      void saveOpt(sec, key, value);
    });
  };
}

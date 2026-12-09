import { registerAction } from "../core/actions.ts";
import { announce, clearFailure, reportFailure } from "../core/announce.ts";
import { lightDismiss } from "../core/dismiss.ts";
import { HexElement, readPrefs, socketUrl } from "../core/element.ts";
import { listKeys, registerKeyHandler } from "../core/keymap.ts";
import type { KeyInfo } from "../core/keymap.ts";
import { needsPhrase, onNeeds, seedNeeds } from "../core/needs.ts";
import { onAck, onEvent, send } from "../core/socket.ts";
import { badgeLabel } from "../core/unread.ts";
import { CHANGED, seedUnread } from "../core/unread.ts";

const THEMES = ["auto", "light", "dark"] as const;
type Theme = (typeof THEMES)[number];

// The wire names the theme `system` where the page says `auto`.
const WIRE: Record<Theme, "system" | "light" | "dark"> = { auto: "system", light: "light", dark: "dark" };

const SESSION_STATE: Record<string, string> = { working: "active", idle: "idle", waiting: "open" };

const SESSION_PILL: Record<string, readonly [string, string]> = {
  working: ["active", "Working"],
  waiting: ["pending", "Waiting for input"],
  idle: ["info", "Idle"],
};

const CONNECTION: Record<string, readonly [string, string]> = {
  none: ["idle", "No live session"],
  connecting: ["pending", "Connecting"],
  open: ["active", "Live"],
  reconnecting: ["pending", "Reconnecting"],
  stopped: ["parked", "Console stopped"],
};

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function stringField(data: unknown, name: string): string | undefined {
  if (!isRecord(data)) return undefined;
  const value = data[name];
  return typeof value === "string" ? value : undefined;
}

function kbd(text: string): HTMLElement {
  const element = document.createElement("kbd");
  element.textContent = text;
  return element;
}

// One cell for a binding: "g i" is a sequence, "Ctrl+K" one chord.
function keysCell(specs: readonly string[]): HTMLTableCellElement {
  const cell = document.createElement("td");
  specs.forEach((spec, index) => {
    if (index > 0) cell.append(" or ");
    spec.split(" ").forEach((step, at) => {
      if (at > 0) cell.append(" then ");
      cell.append(kbd(step));
    });
  });
  return cell;
}

function textCell(text: string): HTMLTableCellElement {
  const cell = document.createElement("td");
  cell.textContent = text;
  return cell;
}

export class HexShell extends HexElement {
  #theme: Theme = "auto";
  readonly #openers = new WeakMap<HTMLDialogElement, HTMLElement>();
  // Open dialogs in the order they opened; the last is the topmost layer.
  #layers: HTMLDialogElement[] = [];
  #lastPrefsId: string | undefined;

  protected override upgrade(): void {
    const prefs = readPrefs();
    this.#theme = prefs.theme === "light" || prefs.theme === "dark" ? prefs.theme : "auto";
    this.#applyTheme();

    registerAction("theme.cycle", ({ type }) => {
      if (type === "click") this.#cycleTheme();
    });
    registerAction("keys.show", ({ type, control }) => {
      if (type === "click") this.#showKeys(control);
    });
    registerAction("layer.close", ({ type }) => {
      if (type === "click") this.#closeLayer();
    });

    registerKeyHandler("theme.cycle", () => {
      this.#cycleTheme();
    });
    registerKeyHandler("keys.show", () => {
      this.#showKeys(document.activeElement instanceof HTMLElement ? document.activeElement : undefined);
    });
    registerKeyHandler("layer.close", () => {
      this.#closeLayer();
    });
    registerKeyHandler("nav.inbox", () => {
      this.#navigate("inbox");
    });
    registerKeyHandler("nav.home", () => {
      this.#navigate("home");
    });
    registerKeyHandler("nav.records", () => {
      location.assign("/records");
    });
    registerKeyHandler("next.pending", () => {
      this.#focusNextPending();
    });

    new MutationObserver((records) => {
      for (const { target } of records) {
        if (!(target instanceof HTMLDialogElement)) continue;
        this.#layers = this.#layers.filter((dialog) => dialog !== target);
        if (target.open) this.#layers.push(target);
      }
    }).observe(document, { attributes: true, attributeFilter: ["open"], subtree: true });

    const sheet = this.#sheet();
    if (sheet !== null) lightDismiss(sheet);
    this.#showConnection();
    new MutationObserver(() => {
      this.#showConnection();
    }).observe(this, { attributes: true, attributeFilter: ["data-conn", "data-conn-reason"] });
    seedNeeds(this.querySelector("[data-needs]")?.textContent);
    onNeeds((count) => {
      const link = this.querySelector("[data-needs]");
      if (link !== null) link.textContent = needsPhrase(count);
    });
    // The inbox link's badge: the count and its name follow the unread items.
    const inbox = this.querySelector<HTMLElement>('a[data-nav="inbox"]');
    document.addEventListener(CHANGED, (event) => {
      const count = event instanceof CustomEvent && typeof event.detail === "number" ? event.detail : 0;
      const badge = inbox?.querySelector<HTMLElement>("[data-unread-badge]");
      if (inbox === null || badge === null || badge === undefined) return;
      badge.hidden = count === 0;
      badge.textContent = count > 99 ? "99+" : String(count);
      const name = inbox.querySelector("[data-unread-name]");
      if (name !== null) name.textContent = badgeLabel(count);
    });
    seedUnread(inbox?.dataset["unreadSeed"]);
    onEvent("session", (event) => {
      this.#session(event.data);
    });
    onEvent("notice", (event) => {
      const message = stringField(event.data, "message");
      if (message !== undefined) announce(message);
    });
  }

  #applyTheme(): void {
    const root = document.documentElement;
    if (this.#theme === "auto") root.removeAttribute("data-theme");
    else root.setAttribute("data-theme", this.#theme);
    for (const name of this.querySelectorAll("[data-theme-name]")) name.textContent = this.#theme;
  }

  #cycleTheme(): void {
    this.#theme = THEMES[(THEMES.indexOf(this.#theme) + 1) % THEMES.length] ?? "auto";
    this.#applyTheme();
    // data-prefs is the one live copy of the preferences; the palette reads it too.
    this.setAttribute("data-prefs", JSON.stringify({ theme: WIRE[this.#theme], shortcuts: readPrefs().shortcuts }));
    const toggle = this.querySelector<HTMLElement>('[data-act="theme.cycle"]');
    if (toggle !== null) clearFailure(toggle);
    if (socketUrl() === undefined) return;
    const id = send("prefs.set", { theme: WIRE[this.#theme], shortcuts: readPrefs().shortcuts });
    this.#lastPrefsId = id;
    onAck(id, (ack) => {
      // A late failure of an older toggle must not blame the newer one that succeeded.
      if (ack.ok || toggle === null || id !== this.#lastPrefsId) return;
      reportFailure(toggle, `Theme not saved: ${ack.error?.message ?? "the server refused it"}`);
    });
  }

  #navigate(view: string): void {
    this.querySelector<HTMLAnchorElement>(`header a[data-nav="${view}"]`)?.click();
  }

  // Focuses the next open or pending element after the focused one, wrapping.
  #focusNextPending(): void {
    // Status bar glyphs and toasts also carry data-s; only page content needs the user.
    const items = [...document.querySelectorAll<HTMLElement>('main [data-s="open"], main [data-s="pending"]')].filter(
      (item) => item.checkVisibility(),
    );
    if (items.length === 0) return;
    const current = document.activeElement;
    const next =
      items.find(
        (item) =>
          current !== null &&
          current !== item &&
          !item.contains(current) &&
          (current.compareDocumentPosition(item) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0,
      ) ?? items[0];
    if (next === undefined) return;
    const target = next.matches("a[href], button, [tabindex]")
      ? next
      : (next.querySelector<HTMLElement>("a[href], button") ?? next);
    if (target === next && !next.hasAttribute("tabindex")) next.setAttribute("tabindex", "-1");
    target.focus();
    target.scrollIntoView({ block: "center" });
  }

  #sheet(): HTMLDialogElement | null {
    return this.querySelector<HTMLDialogElement>("dialog#keys");
  }

  #showKeys(opener: HTMLElement | undefined): void {
    const sheet = this.#sheet();
    if (sheet === null || sheet.open) return;
    const rows = sheet.querySelector("[data-keys-rows]");
    rows?.replaceChildren(...this.#keyRows(listKeys()));
    const off = sheet.querySelector<HTMLElement>("[data-keys-off]");
    if (off !== null) off.hidden = readPrefs().shortcuts;
    if (opener !== undefined) this.#openers.set(sheet, opener);
    sheet.showModal();
  }

  #keyRows(keys: readonly KeyInfo[]): HTMLTableRowElement[] {
    const grouped = new Map<string, { label: string; group: KeyInfo["group"]; specs: string[] }>();
    for (const key of keys) {
      const id = `${key.group}:${key.label}`;
      const entry = grouped.get(id) ?? { label: key.label, group: key.group, specs: [] };
      if (!entry.specs.includes(key.keys)) entry.specs.push(key.keys);
      grouped.set(id, entry);
    }
    return [...grouped.values()].map((entry) => {
      const row = document.createElement("tr");
      row.append(
        keysCell(entry.specs),
        textCell(entry.label),
        textCell(entry.group === "global" ? "Everywhere" : "This page"),
      );
      return row;
    });
  }

  // Closes the topmost open dialog and gives focus back to what opened it.
  #closeLayer(): void {
    const top = this.#layers.filter((dialog) => dialog.open && dialog.isConnected).at(-1);
    if (top === undefined) return;
    top.close();
    const opener = this.#openers.get(top);
    if (opener?.isConnected === true) opener.focus();
  }

  // Mirrors the connection state the socket link keeps on this element.
  #showConnection(): void {
    const element = this.querySelector("[data-conn]");
    if (element === null) return;
    const link = this.getAttribute("data-conn") ?? (socketUrl() === undefined ? "none" : "connecting");
    const [state, word] = CONNECTION[link] ?? CONNECTION["connecting"] ?? ["pending", "Connecting"];
    element.setAttribute("data-s", state);
    // A terminal stop shows its reason and next step, not only "Console stopped".
    const reason = link === "stopped" ? this.getAttribute("data-conn-reason") : null;
    element.textContent = reason ?? word;
  }

  #session(data: unknown): void {
    const state = stringField(data, "state");
    const element = this.querySelector<HTMLElement>("[data-session]");
    if (state === undefined || element === null) return;
    const mapped = SESSION_STATE[state];
    if (mapped === undefined) return;
    element.setAttribute("data-s", mapped);
    element.textContent = `Session ${state}`;
    element.hidden = false;
    // Page-body readouts of the same session: the pill and the last-heard stamp.
    const [pill, word] = SESSION_PILL[state] ?? ["info", state];
    for (const live of document.querySelectorAll("[data-session-pill] > hex-pill")) {
      live.setAttribute("state", pill);
      live.setAttribute("data-s", pill);
      live.textContent = word;
    }
    const heard = stringField(data, "last_hook_seen");
    if (heard !== undefined) {
      for (const live of document.querySelectorAll("[data-last-heard]")) live.setAttribute("datetime", heard);
    }
  }
}

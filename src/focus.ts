/**
 * TV 遥控器 / 键盘空间焦点导航
 * 方向键按几何位置寻找最近候选元素，确认键触发点击，
 * 返回键逐层回退。Windows 端同样可用键盘操作，与电视端行为一致。
 */
import { isTv } from "./bridge";

let backHandler: (() => void) | null = null;
let enabled = false;

export function setBackHandler(handler: () => void) {
  backHandler = handler;
}

function focusables(): HTMLElement[] {
  return Array.from(document.querySelectorAll<HTMLElement>("[data-focusable]")).filter((el) => {
    const rect = el.getBoundingClientRect();
    if (rect.width === 0 || rect.height === 0) return false;
    const style = getComputedStyle(el);
    return style.visibility !== "hidden" && style.display !== "none" && !el.hasAttribute("disabled");
  });
}

let current: HTMLElement | null = null;

export function focusFirst() {
  const items = focusables();
  if (items.length === 0) return;
  setCurrent(items[0]);
}

function setCurrent(el: HTMLElement | null) {
  current?.classList.remove("focused");
  current = el;
  if (el) {
    el.classList.add("focused");
    el.scrollIntoView({ block: "nearest", inline: "nearest", behavior: "smooth" });
  }
}

function enterFocusMode() {
  document.body.classList.add("focus-mode");
  if (!current || !document.contains(current)) focusFirst();
}

function move(dx: number, dy: number) {
  const items = focusables();
  if (items.length === 0) return;
  if (!current || !document.contains(current)) {
    setCurrent(items[0]);
    return;
  }
  const from = current.getBoundingClientRect();
  const cx = from.x + from.width / 2;
  const cy = from.y + from.height / 2;

  let best: HTMLElement | null = null;
  let bestScore = Infinity;
  for (const el of items) {
    if (el === current) continue;
    const r = el.getBoundingClientRect();
    const ex = r.x + r.width / 2;
    const ey = r.y + r.height / 2;
    const vx = ex - cx;
    const vy = ey - cy;

    // 必须位于目标方向
    if (dx !== 0 && vx * dx <= 4) continue;
    if (dy !== 0 && vy * dy <= 4) continue;

    const primary = dx !== 0 ? Math.abs(vx) : Math.abs(vy);
    const secondary = dx !== 0 ? Math.abs(vy) : Math.abs(vx);
    // 主轴距离 + 垂直轴偏移惩罚
    const score = primary + secondary * 2.2;
    if (score < bestScore) {
      bestScore = score;
      best = el;
    }
  }
  if (best) setCurrent(best);
}

function onKeyDown(e: KeyboardEvent) {
  if (e.defaultPrevented) return;
  const tag = (e.target as HTMLElement)?.tagName;
  const typing = tag === "INPUT" || tag === "TEXTAREA";

  switch (e.key) {
    case "ArrowUp":
    case "ArrowDown":
    case "ArrowLeft":
    case "ArrowRight": {
      if (typing) return;
      e.preventDefault();
      enterFocusMode();
      move(
        e.key === "ArrowLeft" ? -1 : e.key === "ArrowRight" ? 1 : 0,
        e.key === "ArrowUp" ? -1 : e.key === "ArrowDown" ? 1 : 0,
      );
      break;
    }
    case "Enter": {
      if (typing) return;
      if (document.body.classList.contains("focus-mode") && current && document.contains(current)) {
        e.preventDefault();
        current.click();
      }
      break;
    }
    case "Escape":
    case "BrowserBack":
    case "GoBack": {
      e.preventDefault();
      backHandler?.();
      break;
    }
    case "Backspace": {
      if (typing || !isTv) return;
      e.preventDefault();
      backHandler?.();
      break;
    }
  }
}

export function initFocusNavigation() {
  if (enabled) return;
  enabled = true;
  window.addEventListener("keydown", onKeyDown);
  // 鼠标操作时退出焦点高亮模式
  window.addEventListener("mousemove", () => {
    if (!isTv) document.body.classList.remove("focus-mode");
  });
  // Android TV 壳返回键桥接
  window.__xcpBack = () => backHandler?.();
  if (isTv) {
    document.body.classList.add("tv-mode", "focus-mode");
    setTimeout(focusFirst, 400);
  }
}

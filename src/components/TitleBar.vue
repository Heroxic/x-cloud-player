<script setup lang="ts">
import { ref } from "vue";
import { store, goBack } from "../store";

const maximized = ref(false);

async function win() {
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  return getCurrentWindow();
}

async function minimize() {
  (await win()).minimize();
}

async function toggleMaximize() {
  const w = await win();
  await w.toggleMaximize();
  maximized.value = await w.isMaximized();
}

async function close() {
  (await win()).close();
}

async function startDrag(e: MouseEvent) {
  if ((e.target as HTMLElement).closest("button")) return;
  try {
    (await win()).startDragging();
  } catch (e) {
    console.warn("startDragging 失败:", e);
  }
}
</script>

<template>
  <div class="title-bar" data-tauri-drag-region @mousedown="startDrag" @dblclick="toggleMaximize">
    <div class="left">
      <button v-if="store.route !== 'home'" class="nav-btn" data-focusable @click="goBack" title="返回">
        <svg viewBox="0 0 24 24" width="18" height="18"><path fill="currentColor" d="M20 11H7.8l5.6-5.6L12 4l-8 8 8 8 1.4-1.4L7.8 13H20v-2z"/></svg>
      </button>
      <div class="app-logo">X</div>
      <span class="app-name">X网盘播放器</span>
    </div>
    <div class="window-actions">
      <button class="win-btn" @click="minimize" title="最小化">
        <svg viewBox="0 0 24 24" width="15" height="15"><path fill="currentColor" d="M5 11h14v2H5z"/></svg>
      </button>
      <button class="win-btn" @click="toggleMaximize" :title="maximized ? '还原' : '最大化'">
        <svg v-if="!maximized" viewBox="0 0 24 24" width="14" height="14"><path fill="currentColor" d="M5 5h14v14H5V5zm2 2v10h10V7H7z"/></svg>
        <svg v-else viewBox="0 0 24 24" width="14" height="14"><path fill="currentColor" d="M7 7h10v3h2V5H7v2zm-2 6h2v6h10v-6h2v8H5v-8z"/></svg>
      </button>
      <button class="win-btn close" @click="close" title="关闭">
        <svg viewBox="0 0 24 24" width="15" height="15"><path fill="currentColor" d="M19 6.4 17.6 5 12 10.6 6.4 5 5 6.4 10.6 12 5 17.6 6.4 19 12 13.4 17.6 19 19 17.6 13.4 12z"/></svg>
      </button>
    </div>
  </div>
</template>

<style scoped>
.title-bar {
  height: 48px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 0 10px 0 16px;
  flex-shrink: 0;
}

.left {
  display: flex;
  align-items: center;
  gap: 10px;
}

.app-logo {
  width: 26px;
  height: 26px;
  border-radius: 8px;
  display: flex;
  align-items: center;
  justify-content: center;
  font-size: 15px;
  font-weight: 800;
  color: var(--accent-text);
  background: linear-gradient(135deg, var(--accent), var(--accent-strong));
}

.app-name {
  font-size: 13px;
  font-weight: 600;
  letter-spacing: 1px;
  color: var(--text-secondary);
}

.nav-btn {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 32px;
  height: 32px;
  border-radius: 9px;
  color: var(--text);
}

.nav-btn:hover {
  background: var(--card-hover);
}

.window-actions {
  display: flex;
  gap: 4px;
}

.win-btn {
  width: 38px;
  height: 32px;
  display: flex;
  align-items: center;
  justify-content: center;
  border-radius: 8px;
  color: var(--text-secondary);
  transition: all 0.15s;
}

.win-btn:hover {
  background: var(--card-hover);
  color: var(--text);
}

.win-btn.close:hover {
  background: #e81123;
  color: #fff;
}
</style>

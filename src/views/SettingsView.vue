<script setup lang="ts">
import { onMounted, ref } from "vue";
import { core, platformLabel, readLog } from "../bridge";
import { applyTheme, refreshLibrary, setSetting, showToast, store, THEMES } from "../store";
import type { AccountInfo } from "../types";

const account = ref<AccountInfo | null>(null);
const tmdbKey = ref("");
const logs = ref("");
const activeTab = ref<"general" | "theme" | "logs">("general");

async function loadAccount() {
  try {
    account.value = await core<AccountInfo>("account.info");
  } catch {
    account.value = null;
  }
}

async function selectTheme(id: string) {
  applyTheme(id);
  await setSetting("theme", id);
  showToast("主题已切换");
}

async function toggle(key: "tmdb_enabled" | "prefer_original" | "hwdec" | "auto_incremental_on_start", value: boolean) {
  store.settings[key] = value;
  await setSetting(key, String(value));
}

async function saveSpeed(value: string) {
  store.settings.default_speed = Number(value);
  await setSetting("default_speed", value);
}

async function saveTmdbKey() {
  await setSetting("tmdb_api_key", tmdbKey.value.trim());
  store.settings.tmdb_api_key = tmdbKey.value.trim();
  showToast("TMDB API Key 已保存");
}

async function logout() {
  await core("auth.logout");
  store.loggedIn = false;
  store.route = "login";
}

async function generateCovers() {
  await core("library.generate_covers", { limit: 100 });
  showToast("封面补生成任务已启动");
}

async function loadLogs() {
  logs.value = await readLog(300);
}

onMounted(() => {
  loadAccount();
  tmdbKey.value = store.settings.tmdb_api_key;
});
</script>

<template>
  <div class="page">
    <header class="page-header">
      <h2>设置</h2>
      <div class="tabs">
        <button data-focusable :class="{ active: activeTab === 'general' }" @click="activeTab = 'general'">通用</button>
        <button data-focusable :class="{ active: activeTab === 'theme' }" @click="activeTab = 'theme'">主题</button>
        <button data-focusable :class="{ active: activeTab === 'logs' }" @click="activeTab = 'logs'; loadLogs()">日志</button>
      </div>
    </header>

    <div class="page-body">
      <template v-if="activeTab === 'general'">
        <section class="glass-card section">
          <h3>夸克账号</h3>
          <div class="account-row">
            <div class="avatar">{{ account?.nickname?.slice(0, 1) ?? "夸" }}</div>
            <div class="account-meta">
              <strong>{{ account?.nickname ?? "已登录" }}</strong>
              <span>{{ account?.is_member ? "夸克会员 · 可获取原画" : "普通账号 · 使用转码流播放" }}</span>
            </div>
            <button class="btn danger" data-focusable @click="logout">退出登录</button>
          </div>
        </section>

        <section class="glass-card section">
          <h3>网盘与媒体库</h3>
          <div class="setting-row">
            <div><strong>启动时自动增量刷新</strong><span>打开软件时自动同步网盘最新变更</span></div>
            <button class="switch" data-focusable :class="{ on: store.settings.auto_incremental_on_start }" @click="toggle('auto_incremental_on_start', !store.settings.auto_incremental_on_start)"><i></i></button>
          </div>
          <div class="setting-row">
            <div><strong>手动刷新</strong><span>全量刷新会重新生成所有专辑、封面与简介</span></div>
            <div class="row-actions">
              <button class="btn" data-focusable @click="refreshLibrary('incremental')">增量刷新</button>
              <button class="btn" data-focusable @click="refreshLibrary('full')">全量刷新</button>
              <button class="btn" data-focusable @click="generateCovers">补生成封面</button>
            </div>
          </div>
        </section>

        <section class="glass-card section">
          <h3>播放</h3>
          <div class="setting-row">
            <div><strong>原画优先</strong><span>账号支持时优先使用原画直链，失败自动回退转码流</span></div>
            <button class="switch" data-focusable :class="{ on: store.settings.prefer_original }" @click="toggle('prefer_original', !store.settings.prefer_original)"><i></i></button>
          </div>
          <div class="setting-row">
            <div><strong>硬件解码</strong><span>推荐开启，4K / 高码率视频更流畅</span></div>
            <button class="switch" data-focusable :class="{ on: store.settings.hwdec }" @click="toggle('hwdec', !store.settings.hwdec)"><i></i></button>
          </div>
          <div class="setting-row">
            <div><strong>默认倍速</strong><span>新视频打开时使用的播放倍速</span></div>
            <select data-focusable :value="store.settings.default_speed" @change="saveSpeed(($event.target as HTMLSelectElement).value)">
              <option v-for="s in [0.5, 0.75, 1, 1.25, 1.5, 2, 3]" :key="s" :value="s">{{ s }}x</option>
            </select>
          </div>
        </section>

        <section class="glass-card section">
          <h3>TMDB 刮削（可选增强）</h3>
          <div class="setting-row">
            <div><strong>启用 TMDB 刮削</strong><span>联网匹配官方海报与简介，失败自动回退本地生成</span></div>
            <button class="switch" data-focusable :class="{ on: store.settings.tmdb_enabled }" @click="toggle('tmdb_enabled', !store.settings.tmdb_enabled)"><i></i></button>
          </div>
          <div class="setting-row">
            <div><strong>TMDB API Key</strong><span>在 themoviedb.org 免费申请，仅保存在本机</span></div>
            <div class="row-actions">
              <input v-model="tmdbKey" placeholder="输入 API Key" style="width: 280px" />
              <button class="btn primary" data-focusable @click="saveTmdbKey">保存</button>
            </div>
          </div>
        </section>

        <p class="about">X网盘播放器 v0.1.0 · {{ platformLabel() }} · Rust + Tauri 2 + ExoPlayer</p>
      </template>

      <template v-else-if="activeTab === 'theme'">
        <div class="theme-grid">
          <div
            v-for="theme in THEMES"
            :key="theme.id"
            class="theme-card glass-card"
            :class="{ active: store.settings.theme === theme.id }"
            :data-theme-preview="theme.id"
            data-focusable
            @click="selectTheme(theme.id)"
          >
            <div class="theme-preview" :data-theme="theme.id">
              <div class="preview-bar"></div>
              <div class="preview-body">
                <div class="preview-card"></div>
                <div class="preview-lines"><i></i><i></i></div>
              </div>
            </div>
            <div class="theme-meta">
              <strong>{{ theme.name }}</strong>
              <span>{{ theme.desc }}</span>
            </div>
            <span v-if="store.settings.theme === theme.id" class="theme-check">✓</span>
          </div>
        </div>
      </template>

      <template v-else>
        <section class="glass-card section log-section">
          <div class="log-header">
            <h3>运行日志</h3>
            <button class="btn" data-focusable @click="loadLogs">刷新日志</button>
          </div>
          <pre class="log-view">{{ logs || "今日暂无日志" }}</pre>
        </section>
      </template>
    </div>
  </div>
</template>

<style scoped>
.page {
  height: 100%;
  display: flex;
  flex-direction: column;
  padding: 0 28px;
}

.page-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 14px 0 20px;
}

h2 {
  font-size: 22px;
}

.tabs {
  display: flex;
  gap: 6px;
}

.tabs button {
  padding: 8px 20px;
  border-radius: 10px;
  font-size: 14px;
  color: var(--text-secondary);
}

.tabs button.active {
  background: var(--card);
  color: var(--accent);
  border: 1px solid var(--card-border);
}

.page-body {
  flex: 1;
  overflow-y: auto;
  padding-bottom: 40px;
}

.section {
  padding: 22px 26px;
  margin-bottom: 18px;
}

.section h3 {
  font-size: 16px;
  margin-bottom: 18px;
}

.account-row {
  display: flex;
  align-items: center;
  gap: 16px;
}

.avatar {
  width: 48px;
  height: 48px;
  border-radius: 50%;
  display: flex;
  align-items: center;
  justify-content: center;
  font-size: 22px;
  background: linear-gradient(135deg, var(--accent), var(--accent-strong));
  color: var(--accent-text);
}

.account-meta {
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.account-meta span {
  font-size: 12px;
  color: var(--text-faint);
}

.setting-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 20px;
  padding: 12px 0;
}

.setting-row > div:first-child {
  display: flex;
  flex-direction: column;
  gap: 5px;
}

.setting-row strong {
  font-size: 14px;
  font-weight: 500;
}

.setting-row span {
  font-size: 12px;
  color: var(--text-faint);
}

.row-actions {
  display: flex;
  gap: 10px;
  align-items: center;
}

.switch {
  width: 46px;
  height: 26px;
  border-radius: 999px;
  background: var(--progress-track);
  position: relative;
  transition: background 0.2s;
  flex-shrink: 0;
}

.switch i {
  position: absolute;
  top: 3px;
  left: 3px;
  width: 20px;
  height: 20px;
  border-radius: 50%;
  background: #fff;
  transition: transform 0.2s;
}

.switch.on {
  background: var(--accent);
}

.switch.on i {
  transform: translateX(20px);
}

.about {
  text-align: center;
  color: var(--text-faint);
  font-size: 12px;
  padding: 10px 0 20px;
}

.theme-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(210px, 1fr));
  gap: 18px;
  padding: 4px;
}

.theme-card {
  position: relative;
  overflow: hidden;
  cursor: pointer;
}

.theme-card.active {
  border-color: var(--accent);
}

.theme-preview {
  height: 110px;
  padding: 12px;
  background: var(--bg);
}

.preview-bar {
  height: 10px;
  width: 60%;
  border-radius: 4px;
  background: var(--accent);
  opacity: 0.85;
}

.preview-body {
  display: flex;
  gap: 10px;
  margin-top: 12px;
}

.preview-card {
  width: 44px;
  height: 56px;
  border-radius: 8px;
  background: var(--card);
  border: 1px solid var(--card-border);
}

.preview-lines {
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding-top: 6px;
}

.preview-lines i {
  height: 8px;
  border-radius: 4px;
  background: var(--card-border);
}

.preview-lines i:last-child {
  width: 60%;
}

.theme-meta {
  padding: 12px 16px 14px;
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.theme-meta strong {
  font-size: 14px;
}

.theme-meta span {
  font-size: 12px;
  color: var(--text-faint);
}

.theme-check {
  position: absolute;
  top: 10px;
  right: 10px;
  width: 24px;
  height: 24px;
  border-radius: 50%;
  background: var(--accent);
  color: var(--accent-text);
  display: flex;
  align-items: center;
  justify-content: center;
  font-size: 14px;
}

.log-section {
  min-height: 60%;
}

.log-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  margin-bottom: 14px;
}

.log-view {
  max-height: 55vh;
  overflow-y: auto;
  font-size: 12px;
  line-height: 1.8;
  color: var(--text-secondary);
  white-space: pre-wrap;
  word-break: break-all;
  user-select: text;
}
</style>

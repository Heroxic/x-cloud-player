<script setup lang="ts">
import { onMounted, onUnmounted, ref } from "vue";
import QRCode from "qrcode";
import { core, platformLabel } from "../bridge";
import { showToast, store, startScanPolling } from "../store";
import type { QrPollResult, QrSession } from "../types";

const qrDataUrl = ref("");
const statusText = ref("正在获取二维码…");
const scanning = ref(false);
const loading = ref(true);
let pollTimer: ReturnType<typeof setInterval> | null = null;
let session: QrSession | null = null;

async function createQr() {
  loading.value = true;
  statusText.value = "正在获取二维码…";
  try {
    session = await core<QrSession>("auth.qr_create");
    qrDataUrl.value = await QRCode.toDataURL(session.qr_content, {
      width: 260,
      margin: 2,
      color: { dark: "#111827", light: "#ffffff" },
    });
    statusText.value = "请使用手机夸克 App 扫码登录";
    scanning.value = false;
    startPolling();
  } catch (e) {
    statusText.value = `二维码获取失败：${e}`;
    qrDataUrl.value = "";
  } finally {
    loading.value = false;
  }
}

function startPolling() {
  stopPolling();
  pollTimer = setInterval(async () => {
    if (!session) return;
    try {
      const result = await core<QrPollResult>("auth.qr_poll", { token: session.token });
      if (result.status === "scanned") {
        scanning.value = true;
        statusText.value = "已扫码，请在手机上确认登录";
      } else if (result.status === "confirmed") {
        stopPolling();
        statusText.value = "登录成功，正在进入媒体库…";
        store.loggedIn = true;
        store.route = "home";
        // 登录成功后自动执行一次增量刷新
        core("library.refresh", { mode: "incremental" }).then(() => startScanPolling());
      } else if (result.status === "expired") {
        stopPolling();
        statusText.value = "二维码已过期，请点击刷新";
      }
    } catch {
      /* 网络抖动时忽略本轮轮询 */
    }
  }, 2000);
}

function stopPolling() {
  if (pollTimer) clearInterval(pollTimer);
  pollTimer = null;
}

onMounted(createQr);
onUnmounted(stopPolling);
</script>

<template>
  <div class="login-page">
    <div class="login-card glass-card">
      <div class="brand">
        <div class="logo-mark">X</div>
        <div>
          <h1>X网盘播放器</h1>
          <p class="subtitle">夸克网盘 · 私人影院 · {{ platformLabel() }}</p>
        </div>
      </div>

      <div class="qr-section">
        <div class="qr-box" :class="{ scanning }">
          <img v-if="qrDataUrl" :src="qrDataUrl" alt="夸克登录二维码" />
          <div v-else class="qr-placeholder">
            <div v-if="loading" class="spinner"></div>
          </div>
          <div v-if="scanning" class="scan-mask">
            <svg viewBox="0 0 24 24" width="52" height="52"><path fill="currentColor" d="M9 16.2 4.8 12l-1.4 1.4L9 19 21 7l-1.4-1.4z"/></svg>
            <span>扫码成功</span>
          </div>
        </div>
        <p class="status-text">{{ statusText }}</p>
        <button class="btn" data-focusable @click="createQr" :disabled="loading">刷新二维码</button>
      </div>

      <div class="login-tips">
        <p>· 使用夸克网盘官方扫码流程，Cookie 仅保存在本机</p>
        <p>· 登录后自动检索网盘全部视频并生成专辑</p>
        <p>· 原画播放取决于您的账号权限，非会员自动使用转码流</p>
      </div>
    </div>
  </div>
</template>

<style scoped>
.login-page {
  height: 100%;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 24px;
}

.login-card {
  width: 480px;
  max-width: 94vw;
  padding: 40px 44px;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 28px;
}

.brand {
  display: flex;
  align-items: center;
  gap: 16px;
}

.logo-mark {
  width: 62px;
  height: 62px;
  border-radius: 18px;
  display: flex;
  align-items: center;
  justify-content: center;
  font-size: 34px;
  font-weight: 800;
  color: var(--accent-text);
  background: linear-gradient(135deg, var(--accent), var(--accent-strong));
}

h1 {
  font-size: 24px;
  letter-spacing: 2px;
}

.subtitle {
  margin-top: 6px;
  font-size: 12px;
  color: var(--text-faint);
  letter-spacing: 1px;
}

.qr-section {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 16px;
}

.qr-box {
  position: relative;
  width: 280px;
  height: 280px;
  padding: 10px;
  background: #fff;
  border-radius: 20px;
  display: flex;
  align-items: center;
  justify-content: center;
}

.qr-box img {
  width: 100%;
  height: 100%;
  border-radius: 12px;
}

.qr-placeholder {
  width: 100%;
  height: 100%;
  display: flex;
  align-items: center;
  justify-content: center;
}

.scan-mask {
  position: absolute;
  inset: 0;
  border-radius: 20px;
  background: rgba(17, 24, 39, 0.86);
  color: #4ade80;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 10px;
  font-size: 16px;
}

.status-text {
  color: var(--text-secondary);
  font-size: 14px;
  text-align: center;
}

.login-tips {
  display: flex;
  flex-direction: column;
  gap: 8px;
  color: var(--text-faint);
  font-size: 12px;
  line-height: 1.7;
}
</style>

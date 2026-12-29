<script setup lang="ts">
import { computed, onMounted } from "vue";
import { platform } from "./bridge";
import { bootstrap, goBack, store } from "./store";
import { setBackHandler } from "./focus";
import TitleBar from "./components/TitleBar.vue";
import LoginView from "./views/LoginView.vue";
import HomeView from "./views/HomeView.vue";
import AlbumView from "./views/AlbumView.vue";
import PlayerView from "./views/PlayerView.vue";
import ImageViewerView from "./views/ImageViewerView.vue";
import RecentView from "./views/RecentView.vue";
import SettingsView from "./views/SettingsView.vue";

const currentView = computed(() => {
  if (!store.booted) return null;
  if (!store.loggedIn) return LoginView;
  switch (store.route) {
    case "album":
      return AlbumView;
    case "player":
      return PlayerView;
    case "image":
      return ImageViewerView;
    case "recent":
      return RecentView;
    case "settings":
      return SettingsView;
    case "login":
      return LoginView;
    default:
      return HomeView;
  }
});

onMounted(() => {
  setBackHandler(goBack);
  bootstrap();
});
</script>

<template>
  <div class="app-bg"></div>
  <TitleBar v-if="platform === 'windows' && store.route !== 'player' && store.route !== 'image'" />

  <div v-if="!store.booted" class="boot-screen">
    <div class="logo-mark">X</div>
    <div class="spinner"></div>
    <p>X网盘播放器 正在启动…</p>
  </div>

  <Transition name="fade" mode="out-in" v-else>
    <component :is="currentView" :key="store.route + store.loggedIn" />
  </Transition>

  <Transition name="fade">
    <div v-if="store.toast" class="toast" :class="{ error: store.toast.error }">
      {{ store.toast.text }}
    </div>
  </Transition>
</template>

<style scoped>
.boot-screen {
  height: 100%;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 22px;
  color: var(--text-secondary);
}

.logo-mark {
  width: 84px;
  height: 84px;
  border-radius: 24px;
  display: flex;
  align-items: center;
  justify-content: center;
  font-size: 44px;
  font-weight: 800;
  color: var(--accent-text);
  background: linear-gradient(135deg, var(--accent), var(--accent-strong));
  box-shadow: var(--shadow);
}
</style>

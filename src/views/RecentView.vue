<script setup lang="ts">
import { onMounted, ref } from "vue";
import { core } from "../bridge";
import { openPlayer, showToast } from "../store";
import type { RecentItem } from "../types";
import RecentCard from "../components/RecentCard.vue";

const items = ref<RecentItem[]>([]);
const loading = ref(true);

async function load() {
  try {
    items.value = await core<RecentItem[]>("library.recent", { limit: 100 });
  } catch (e) {
    showToast(String(e), true);
  } finally {
    loading.value = false;
  }
}

function play(item: RecentItem) {
  openPlayer({
    fid: item.fid,
    albumId: item.album_id,
    episodeTitle: item.episode_title,
    albumTitle: item.album_title,
  });
}

async function remove(item: RecentItem) {
  await core("library.remove_recent", { fid: item.fid });
  items.value = items.value.filter((i) => i.fid !== item.fid);
  showToast("已从最近观看移除");
}

onMounted(load);
</script>

<template>
  <div class="page">
    <header class="page-header">
      <h2>最近观看</h2>
      <p class="hint">点击任意视频即可从上次进度继续播放</p>
    </header>
    <div class="page-body">
      <div v-if="loading" class="empty-hint"><div class="spinner"></div></div>
      <div v-else-if="items.length === 0" class="empty-hint">
        <p>还没有观看记录，去媒体库挑一部影片吧</p>
      </div>
      <div v-else class="recent-grid">
        <RecentCard v-for="item in items" :key="item.fid" :item="item" removable @play="play" @remove="remove" />
      </div>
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
  padding: 14px 0 20px;
}

h2 {
  font-size: 22px;
}

.hint {
  margin-top: 6px;
  font-size: 12px;
  color: var(--text-faint);
}

.page-body {
  flex: 1;
  overflow-y: auto;
  padding-bottom: 40px;
}

.recent-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
  gap: 20px;
  padding: 4px;
}
</style>

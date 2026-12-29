<script setup lang="ts">
import { onMounted, onUnmounted, ref } from "vue";
import { core } from "../bridge";
import { coverUrl } from "../bridge";

const props = defineProps<{ fid: string; name?: string }>();

const src = ref("");
const failed = ref(false);
const root = ref<HTMLElement | null>(null);

// ============ 模块级共享资源：避免 5892 张图各建一个 observer / 并发下载打满网络 ============
interface PendingTask {
  run: () => void;
}

const MAX_CONCURRENT = 4;
const DOWNLOAD_TIMEOUT_MS = 20000;
const observer = createSharedObserver();
const queue: PendingTask[] = [];
let active = 0;

function pump() {
  while (active < MAX_CONCURRENT && queue.length > 0) {
    const task = queue.shift();
    if (!task) return;
    active += 1;
    // 不 await：完成计数在任务内部收尾
    task.run();
  }
}

function schedule(fn: () => Promise<void>) {
  queue.push({
    run: () => {
      fn().catch(() => {}).finally(() => {
        active -= 1;
        pump();
      });
    },
  });
  pump();
}

function createSharedObserver(): IntersectionObserver {
  return new IntersectionObserver(
    (entries) => {
      for (const entry of entries) {
        if (entry.isIntersecting) {
          const target = entry.target as LoadableEl;
          target.__xcpLoad?.();
          observer.unobserve(target);
        }
      }
    },
    { rootMargin: "200px" },
  );
}

function withTimeout<T>(promise: Promise<T>, ms: number): Promise<T> {
  return new Promise<T>((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error("下载超时")), ms);
    promise.then(
      (v) => {
        clearTimeout(timer);
        resolve(v);
      },
      (e) => {
        clearTimeout(timer);
        reject(e);
      },
    );
  });
}

type LoadableEl = HTMLElement & { __xcpLoad?: () => void };

// ============ 组件状态 ============
let registered = false;

async function load() {
  try {
    const data = await withTimeout(
      core<{ local_path: string }>("image.open", { fid: props.fid }),
      DOWNLOAD_TIMEOUT_MS,
    );
    src.value = coverUrl(data.local_path);
  } catch {
    failed.value = true;
  }
}

onMounted(() => {
  if (!root.value) return;
  (root.value as LoadableEl).__xcpLoad = () => {
    if (registered) return;
    registered = true;
    schedule(load);
  };
  observer.observe(root.value);
});

onUnmounted(() => {
  if (root.value) observer.unobserve(root.value);
});
</script>

<template>
  <div ref="root" class="image-thumb">
    <img v-if="src" :src="src" :alt="name" loading="lazy" @error="failed = true" />
    <svg v-else-if="!failed" class="ph" viewBox="0 0 24 24" width="22" height="22">
      <path fill="currentColor" d="M21 19V5c0-1.1-.9-2-2-2H5c-1.1 0-2 .9-2 2v14c0 1.1.9 2 2 2h14c1.1 0 2-.9 2-2zM8.5 13.5l2.5 3 3.5-4.5 4.5 6H5l3.5-4.5z"/>
    </svg>
    <svg v-else class="ph warn" viewBox="0 0 24 24" width="22" height="22">
      <path fill="currentColor" d="M1 21h22L12 2 1 21zm12-3h-2v-2h2v2zm0-4h-2v-4h2v4z"/>
    </svg>
  </div>
</template>

<style scoped>
.image-thumb {
  width: 100%;
  height: 100%;
  display: flex;
  align-items: center;
  justify-content: center;
  overflow: hidden;
  background: linear-gradient(135deg, var(--card), var(--card-hover));
}

.image-thumb img {
  width: 100%;
  height: 100%;
  object-fit: cover;
  display: block;
}

.ph {
  color: var(--accent);
  opacity: 0.7;
}

.ph.warn {
  color: #d08080;
}
</style>

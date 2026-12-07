<template>
  <div v-if="state.mode !== 'hidden'" class="selection-root" :class="`is-${state.mode}`">
    <!-- 划词图标态：34x34 紧凑悬浮按钮 -->
    <button
      v-if="state.mode === 'icon'"
      type="button"
      class="sel-fab"
      title="翻译选中文本"
      aria-label="翻译选中文本"
      @mousedown.prevent.stop
      @click.stop="triggerTranslate"
    >
      <AppIcon name="translate" :size="18" />
    </button>

    <!-- 翻译卡片态：loading / result / error -->
    <section v-else class="sel-card" role="dialog" aria-label="划词翻译">
      <header class="sel-header" @mousedown="startDrag">
        <div class="sel-meta">
          <span class="sel-dir">{{ directionLabel }}</span>
          <span v-if="state.providerName" class="sel-provider">{{ state.providerName }}</span>
        </div>

        <div class="sel-actions">
          <button
            type="button"
            class="sel-icon-btn"
            :class="{ 'is-active': state.pinned }"
            :title="state.pinned ? '取消固定窗口' : '固定窗口'"
            :aria-pressed="state.pinned"
            @mousedown.stop
            @click.stop="togglePin"
          >
            <AppIcon name="pin" :size="16" />
          </button>

          <button
            type="button"
            class="sel-icon-btn"
            title="在主窗口中打开"
            aria-label="在主窗口中打开"
            @mousedown.stop
            @click.stop="openInMain"
          >
            <AppIcon name="external" :size="16" />
          </button>

          <button
            type="button"
            class="sel-icon-btn sel-close-btn"
            title="关闭 (Esc)"
            aria-label="关闭"
            @mousedown.stop
            @click.stop="hide"
          >
            <AppIcon name="x" :size="16" />
          </button>
        </div>
      </header>

      <!-- 原文预览区 -->
      <div v-if="state.sourceText" class="sel-source">
        <p
          class="sel-source-text"
          :class="{ 'is-expanded': sourceExpanded }"
          :title="sourceExpanded ? '点击收起' : '点击展开全文'"
          @click="sourceExpanded = !sourceExpanded"
        >
          {{ state.sourceText }}
        </p>
        <button
          type="button"
          class="sel-mini-btn"
          :class="{ 'is-speaking': speakingTarget === 'source' }"
          :title="speakingTarget === 'source' ? '停止朗读' : '朗读原文'"
          aria-label="朗读原文"
          @click="speak(state.sourceText, 'source')"
        >
          <AppIcon name="volume" :size="16" />
        </button>
      </div>

      <!-- 译文主体区 -->
      <div class="sel-body">
        <div v-if="state.mode === 'loading'" class="sel-loading" aria-busy="true">
          <div class="sel-skeleton-line w-92" />
          <div class="sel-skeleton-line w-78" />
          <div class="sel-skeleton-line w-56" />
          <span class="sel-loading-tip">正在翻译…</span>
        </div>

        <div v-else-if="state.mode === 'error'" class="sel-error" role="alert">
          <AppIcon name="alert" :size="16" class="sel-error-icon" />
          <p class="sel-error-msg">{{ state.error || "翻译失败，请稍后重试" }}</p>
        </div>

        <div v-else class="sel-result">
          <WordDictBlock
            v-if="state.dict"
            :dict="state.dict"
            compact
            :speaking-accent="speakingAccent"
            @speak="(accent) => playWord(state.dict!.word || state.sourceText, accent)"
          />
          <p class="sel-result-text">{{ state.translatedText }}</p>
        </div>
      </div>

      <!-- 底部操作栏 -->
      <footer v-if="state.mode === 'result' || state.mode === 'error'" class="sel-footer">
        <template v-if="state.mode === 'result'">
          <button
            type="button"
            class="sel-btn"
            :class="{ 'is-speaking': speakingTarget === 'target' }"
            :disabled="!state.translatedText"
            @click="speak(state.translatedText, 'target')"
          >
            <AppIcon name="volume" :size="16" />
            <span>{{ speakingTarget === "target" ? "停止" : "朗读" }}</span>
          </button>

          <button
            type="button"
            class="sel-btn sel-btn-primary"
            :class="{ 'is-copied': copied }"
            :disabled="!state.translatedText"
            @click="copyTranslation"
          >
            <AppIcon :name="copied ? 'check' : 'copy'" :size="16" />
            <span>{{ copied ? "已复制" : "复制译文" }}</span>
          </button>
        </template>

        <template v-else>
          <button type="button" class="sel-btn sel-btn-primary" @click="triggerTranslate">
            <AppIcon name="refresh" :size="16" />
            <span>重试</span>
          </button>
        </template>
      </footer>
    </section>
  </div>
</template>

<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import AppIcon from "../AppIcon.vue";
import WordDictBlock from "../translate/WordDictBlock.vue";
import { useSelectionPopover } from "../../composables/useSelectionPopover";
import { useWordPronunciation } from "../../composables/useWordPronunciation";
import "./selection.css";

const {
  state,
  copied,
  speakingTarget,
  triggerTranslate,
  togglePin,
  hide,
  copyTranslation,
  openInMain,
  speak,
} = useSelectionPopover();

const { speakingAccent, playWord, stopPronunciation } = useWordPronunciation();
const sourceExpanded = ref(false);

watch(
  () => state.value.mode,
  (mode) => {
    if (mode === "hidden" || mode === "icon") stopPronunciation();
  },
);

const directionLabel = computed(() => {
  if (state.value.direction === "en2zh") return "英 → 中";
  if (state.value.direction === "zh2en") return "中 → 英";
  return "自动识别";
});

function startDrag(event: MouseEvent): void {
  if (event.button !== 0) return;
  if ((event.target as HTMLElement | null)?.closest(".sel-actions")) return;
  void getCurrentWebviewWindow().startDragging();
}

watch(
  () => state.value.sourceText,
  () => {
    sourceExpanded.value = false;
  },
);
</script>

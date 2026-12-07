import { onBeforeUnmount, onMounted, ref } from "vue";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { api, events } from "../api";
import type { SelectionPopoverPayload } from "../types/config";
import { copyText } from "../utils/clipboard";
import { detectLang, ttsLang, useSpeechPlayback, type SpeakSide } from "./useSpeechPlayback";

const DEFAULT_STATE: SelectionPopoverPayload = {
  mode: "hidden",
  pinned: false,
  sourceText: "",
  translatedText: "",
  providerName: "",
  direction: "",
  error: "",
};

/**
 * 系统级划词悬浮翻译窗的状态与交互逻辑。
 * 负责同步后端状态、监听 Escape 快捷键、处理置顶/隐藏/复制/主窗口打开及语音朗读。
 */
export function useSelectionPopover() {
  const state = ref<SelectionPopoverPayload>({ ...DEFAULT_STATE });
  const copied = ref(false);

  const speechRate = ref(1);
  const { speakingSide: speakingTarget, toggle: toggleSpeech, stop: stopSpeech } =
    useSpeechPlayback(speechRate);

  let unlistenState: UnlistenFn | null = null;
  let copyResetTimer: ReturnType<typeof setTimeout> | null = null;
  let disposed = false;

  function clearCopyTimer(): void {
    if (copyResetTimer !== null) {
      clearTimeout(copyResetTimer);
      copyResetTimer = null;
    }
  }

  function applyState(payload: SelectionPopoverPayload): void {
    state.value = payload;
    if (payload.mode === "hidden" || payload.mode === "icon") {
      stopSpeech();
      copied.value = false;
      clearCopyTimer();
    }
  }

  async function triggerTranslate(): Promise<void> {
    await api.selectionTriggerTranslate();
  }

  async function togglePin(): Promise<void> {
    const prev = state.value.pinned;
    const next = !prev;
    state.value = { ...state.value, pinned: next };
    try {
      await api.selectionSetPin(next);
    } catch {
      state.value = { ...state.value, pinned: prev };
    }
  }

  async function hide(): Promise<void> {
    stopSpeech();
    copied.value = false;
    clearCopyTimer();
    await api.selectionHide();
  }

  async function copyTranslation(): Promise<void> {
    const text = state.value.translatedText;
    if (!text) return;
    await copyText(text);
    copied.value = true;
    clearCopyTimer();
    copyResetTimer = setTimeout(() => {
      copied.value = false;
      copyResetTimer = null;
    }, 1500);
  }

  async function openInMain(): Promise<void> {
    await api.selectionOpenInMain(state.value.sourceText, state.value.translatedText);
  }

  function speak(text: string, target: SpeakSide, lang?: string): boolean {
    const content = text.trim();
    if (!content) return false;
    const resolvedLang = lang ?? ttsLang(detectLang(content));
    return toggleSpeech(content, resolvedLang, target);
  }

  function onKeydown(event: KeyboardEvent): void {
    if (event.key === "Escape" && state.value.mode !== "hidden") {
      event.preventDefault();
      void hide();
    }
  }

  onMounted(async () => {
    window.addEventListener("keydown", onKeydown);
    unlistenState = await events.onSelectionState((payload) => {
      if (!disposed) applyState(payload);
    });
    try {
      const initial = await api.selectionGetState();
      if (!disposed) applyState(initial);
    } catch {
      // 初始化读取失败时保持默认 hidden 状态，等待后续事件推送
    }
  });

  onBeforeUnmount(() => {
    disposed = true;
    window.removeEventListener("keydown", onKeydown);
    unlistenState?.();
    unlistenState = null;
    clearCopyTimer();
    stopSpeech();
  });

  return {
    state,
    copied,
    speakingTarget,
    triggerTranslate,
    togglePin,
    hide,
    copyTranslation,
    openInMain,
    speak,
  };
}

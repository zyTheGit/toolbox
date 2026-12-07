import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import test from "node:test";

// Node 原生 ESM 要求相对路径显式扩展名，此处将 src/utils 内的无后缀导入映射到 .ts
registerHooks({
  resolve(specifier, context, nextResolve) {
    if (specifier.startsWith("./") && !/\.[a-z]+$/i.test(specifier) && context.parentURL?.includes("/src/")) {
      return nextResolve(`${specifier}.ts`, context);
    }
    return nextResolve(specifier, context);
  },
});

const { normalizeSettingsDraft } = await import("../src/utils/settingsPayload.ts");

function createDraft(selectionTranslate) {
  return {
    schemaVersion: 1,
    downloadDir: "",
    downloadConcurrency: 2,
    fragmentThreads: 4,
    proxy: "",
    toolDownloadMirror: "",
    toolPaths: { ytdlp: "", ffmpeg: "" },
    startup: { startMinimized: false, delaySeconds: 0 },
    translate: {
      provider: "microsoft",
      fallback: [],
      ttsRate: 1,
      openai: { baseUrl: "", apiKey: "", model: "gpt-4o-mini" },
      deepl: { apiKey: "", endpoint: "" },
      baidu: { appId: "", secretKey: "" },
      youdao: { appKey: "", appSecret: "" },
    },
    history: { enabled: true, maxEntries: 200 },
    security: { allowCommands: false },
    notify: {
      download: true,
      task: true,
      events: { success: true, failed: true, allDone: true },
      sound: true,
    },
    quickTranslate: { enabled: true, shortcut: "CommandOrControl+Shift+T" },
    selectionTranslate,
    shortcuts: { translateSubmit: "CommandOrControl+Enter", dbRun: "CommandOrControl+Enter" },
    llm: { providers: [], templates: [] },
  };
}

test("normalizeSettingsDraft 对 selectionTranslate.blacklist 做去空白、转小写、过滤空项与去重", () => {
  const draft = createDraft({
    enabled: true,
    blacklist: ["  MSTSC.EXE ", "", "   ", "cs2.exe", "Mstsc.exe", "CS2.EXE", "Code.exe", null, undefined],
  });
  const normalized = normalizeSettingsDraft(draft);

  assert.deepEqual(normalized.selectionTranslate.blacklist, ["mstsc.exe", "cs2.exe", "code.exe"]);
  // 不应污染原始 draft
  assert.equal(draft.selectionTranslate.blacklist[0], "  MSTSC.EXE ");
});

test("normalizeSettingsDraft 正确处理 selectionTranslate.enabled 的布尔值与默认值", () => {
  assert.equal(normalizeSettingsDraft(createDraft({ enabled: true, blacklist: [] })).selectionTranslate.enabled, true);
  assert.equal(normalizeSettingsDraft(createDraft({ enabled: false, blacklist: [] })).selectionTranslate.enabled, false);
  assert.equal(normalizeSettingsDraft(createDraft(undefined)).selectionTranslate.enabled, true);
  assert.equal(normalizeSettingsDraft(createDraft({ blacklist: [] })).selectionTranslate.enabled, true);
  assert.equal(normalizeSettingsDraft(createDraft({ enabled: 0, blacklist: [] })).selectionTranslate.enabled, false);
  assert.equal(normalizeSettingsDraft(createDraft({ enabled: "yes", blacklist: [] })).selectionTranslate.enabled, true);
});

test("normalizeSettingsDraft 在 blacklist 缺失或非数组时回退为空数组", () => {
  assert.deepEqual(normalizeSettingsDraft(createDraft(undefined)).selectionTranslate.blacklist, []);
  assert.deepEqual(normalizeSettingsDraft(createDraft({ enabled: false, blacklist: "mstsc.exe" })).selectionTranslate.blacklist, []);
});

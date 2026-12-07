//! 数据模型：按领域拆分，统一从 `models::` 重导出，调用方引用路径不变。

mod backup;
mod config;
mod db;
mod download;
mod llm;
mod snapshot;
mod task;
mod translate;

pub use backup::ImportOutcome;
pub use config::{
    AppConfig, BaiduConfig, ConfigConflictError, ConfigSaveError, DeepLConfig, HistoryConfig,
    NotifyConfig, OpenAiConfig, QuickTranslateConfig, SecurityConfig, ShortcutsConfig,
    StartupConfig, ToolPaths, TranslateConfig, YoudaoConfig, CONFIG_SCHEMA_VERSION,
};
pub use db::{
    DbColumn, DbDatabase, DbHistoryEntryView, DbOpenInput, DbQueryResult, DbSchema, DbSessionInfo,
    DbTable,
};
pub use download::{
    DownloadRequest, Job, JobProgress, JobRetryRequest, ToolInstallResult, ToolProgress,
    ToolStatus, ToolsStatus,
};
pub use llm::{
    LlmConfig, LlmProviderConfig, LlmRequest, LlmResponse, LlmTemplate, LlmUsageDay, LlmUsageModel,
    LlmUsageSummary,
};
pub use snapshot::{AppSnapshot, AutostartStatus, ConfigResult};
pub use task::{Task, TaskInput, TaskPayload, TaskRun};
pub use translate::{
    HistoryEntry, HistoryPage, HistoryQuery, ProviderInfo, TranslateRequest, TranslateResult,
    WordDictEntry, WordMeaning,
};

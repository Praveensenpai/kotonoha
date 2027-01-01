# CODEBASE.md: kotonoha Semantic Digest

> **Notice**: AI-optimized semantic index. Do not write narrative prose. Keep token density high.

## 1. System Topology & Data Flow
```text
Entrypoint ──> CLI/Parser ──> Domain Logic ──> Infra/IO
```

## 2. Global Constraints & Architecture Patterns
- **Primary Language**: Rust 2021 edition
- **Architectural Paradigm**: Role-based (domain/, infra/, api/cli/, tui/)
- **Hard Constraints**: <400 lines/file, <60 lines/fn, zero production unwrap(), 0 warnings.
- **Target Distribution**: Linux x86_64 standalone binary

## 3. Module & Interface Skeleton

### `src/ai/agy.rs` (Role: general, Lines: 132)
- **Responsibility**: Core general logic in src/ai/agy.rs
- **Imports**: use anyhow :: { bail , Context , Result } , use std :: process :: Stdio , use std :: time :: Duration , use tokio :: process :: Command , use super :: prompt :: build_batch_prompt , use super :: { format_timeout , parse_analysis_results , BatchAnalysisOutcome , CardBatchInput } 
- **Types & Enums**:
  ```rust
  pub struct AgyAiService
  ```
- **Public Functions & Signatures**:
  ```rust
  async fn analyze_batch (model : & str , effort : & str , cards : & [CardBatchInput < '_ >] , warnings : Vec < String > ,) -> Result < BatchAnalysisOutcome >
  ```

### `src/ai/gemini.rs` (Role: general, Lines: 217)
- **Responsibility**: Core general logic in src/ai/gemini.rs
- **Imports**: use anyhow :: Result , use std :: time :: Duration , use super :: prompt :: build_gemini_payload , use super :: { build_model_rotation , format_timeout , parse_analysis_results , AiAnalysisResult , AttemptFailure , BatchAnalysisOutcome , CardBatchInput , } 
- **Types & Enums**:
  ```rust
  pub struct GeminiAiService
  pub struct GeminiRequestOptions
  ```
- **Public Functions & Signatures**:
  ```rust
  async fn analyze_batch_internal (client : & reqwest :: Client , opts : & GeminiRequestOptions < '_ > , cards : & [CardBatchInput < '_ >] ,) -> Result < BatchAnalysisOutcome >
  ```

### `src/ai/grammar/prompt.rs` (Role: general, Lines: 58)
- **Responsibility**: Core general logic in src/ai/grammar/prompt.rs
- **Types & Enums**:
  ```rust
  pub struct GrammarPromptInput
  ```
- **Public Functions & Signatures**:
  ```rust
  fn build_grammar_prompt (input : & GrammarPromptInput < '_ >) -> String
  ```

### `src/ai/grammar/tests.rs` (Role: general, Lines: 141)
- **Responsibility**: Core general logic in src/ai/grammar/tests.rs
- **Imports**: use super :: * , use crate :: config :: AppConfig , use crate :: db :: Database 

### `src/ai/grammar.rs` (Role: general, Lines: 355)
- **Responsibility**: Core general logic in src/ai/grammar.rs
- **Imports**: use anyhow :: { bail , Context , Result } , use serde :: { Deserialize , Serialize } , use std :: process :: Stdio , use std :: time :: Duration , use tokio :: process :: Command , use crate :: config :: AppConfig , use crate :: db :: { Database , GrammarCacheWrite } , use super :: agy :: { extract_agy_text , format_agy_failure_detail } , use super :: opencode :: { extract_opencode_text , format_opencode_failure_detail } , use super :: prompt :: clean_json_text , use super :: { build_model_rotation , format_timeout , GeminiAiService } , pub use prompt :: { build_grammar_prompt , GrammarPromptInput , GRAMMAR_PROMPT_VERSION } 
- **Types & Enums**:
  ```rust
  pub struct GrammarToken
  pub struct GrammarPattern
  pub struct GrammarConjugation
  pub struct GrammarBreakdown
  pub struct GrammarExplanationOutcome
  pub struct GrammarRequest
  ```
- **Public Functions & Signatures**:
  ```rust
  fn grammar_cache_key (sentence : & str , target_word : & str , before_context : & [String] , after_context : & [String] , language : & str , prompt_version : & str ,) -> String
  fn parse_grammar_response (raw : & str) -> Result < GrammarBreakdown >
  async fn explain_grammar (client : & reqwest :: Client , cfg : & AppConfig , db : & Database , req : & GrammarRequest < '_ > ,) -> Result < GrammarExplanationOutcome >
  ```

### `src/ai/opencode.rs` (Role: general, Lines: 162)
- **Responsibility**: Core general logic in src/ai/opencode.rs
- **Imports**: use anyhow :: { bail , Context , Result } , use std :: process :: Stdio , use std :: time :: Duration , use tokio :: process :: Command , use super :: prompt :: build_batch_prompt , use super :: { format_timeout , parse_analysis_results , BatchAnalysisOutcome , CardBatchInput } 
- **Types & Enums**:
  ```rust
  pub struct OpenCodeAiService
  ```
- **Public Functions & Signatures**:
  ```rust
  async fn analyze_batch (model : & str , cards : & [CardBatchInput < '_ >] , warnings : Vec < String > ,) -> Result < BatchAnalysisOutcome >
  ```

### `src/ai/prompt.rs` (Role: general, Lines: 125)
- **Responsibility**: Core general logic in src/ai/prompt.rs
- **Imports**: use super :: CardBatchInput 

### `src/ai/tests.rs` (Role: general, Lines: 396)
- **Responsibility**: Core general logic in src/ai/tests.rs
- **Imports**: use super :: build_prompt , use tokio :: io :: { AsyncReadExt , AsyncWriteExt } 

### `src/ai/timeout_tests.rs` (Role: general, Lines: 102)
- **Responsibility**: Core general logic in src/ai/timeout_tests.rs
- **Imports**: use std :: time :: Duration , use tokio :: io :: { AsyncReadExt , AsyncWriteExt } , use super :: { CardBatchInput , GeminiAiService , GeminiRequestOptions } 

### `src/ai.rs` (Role: general, Lines: 298)
- **Responsibility**: Core general logic in src/ai.rs
- **Imports**: use anyhow :: Result , use serde :: { Deserialize , Serialize } , use std :: time :: Duration , use agy :: AgyAiService , # [cfg (test)] use gemini :: parse_gemini_response , pub use gemini :: { GeminiAiService , GeminiRequestOptions } , use opencode :: OpenCodeAiService , # [cfg (test)] use prompt :: build_prompt , use prompt :: clean_json_text 
- **Types & Enums**:
  ```rust
  pub struct AiAnalysisResult
  pub struct BatchAiAnalysisResponse
  pub struct BatchAnalysisOutcome
  pub struct CardBatchInput
  pub struct UnifiedAiService
  ```
- **Public Functions & Signatures**:
  ```rust
  fn build_http_client () -> reqwest :: Client
  async fn analyze_batch (client : & reqwest :: Client , cfg : & crate :: config :: AppConfig , cards : & [CardBatchInput < '_ >] ,) -> Result < BatchAnalysisOutcome >
  async fn analyze_batch_quiet (client : & reqwest :: Client , cfg : & crate :: config :: AppConfig , cards : & [CardBatchInput < '_ >] ,) -> Result < BatchAnalysisOutcome >
  fn build_cache_model_order (ai_cfg : & crate :: config :: AiSettings) -> Vec < String >
  fn build_model_rotation (primary : & str , fallbacks : & [String]) -> Vec < String >
  ```

### `src/anki/client.rs` (Role: cli, Lines: 174)
- **Responsibility**: Core cli logic in src/anki/client.rs
- **Imports**: use anyhow :: Result , use base64 :: engine :: general_purpose :: STANDARD as BASE64 , use base64 :: Engine , use std :: path :: Path , use super :: formatter :: anki_search_text 
- **Public Functions & Signatures**:
  ```rust
  async fn anki_connected (client : & reqwest :: Client , url : & str) -> bool
  async fn anki_request (client : & reqwest :: Client , url : & str , action : & str , params : serde_json :: Value ,) -> Result < serde_json :: Value >
  async fn upload_anki_media (client : & reqwest :: Client , url : & str , card_id : i64 , path : & str , extension : & str ,) -> Result < Option < String > >
  async fn find_existing_anki_note (client : & reqwest :: Client , url : & str , model_name : & str , sentence : & str , target_word : Option < & str > ,) -> Result < Option < i64 > >
  ```

### `src/anki/formatter.rs` (Role: general, Lines: 201)
- **Responsibility**: Core general logic in src/anki/formatter.rs
- **Imports**: use crate :: dict , use crate :: nlp :: JapaneseTokenizer 
- **Public Functions & Signatures**:
  ```rust
  fn escape_html (text : & str) -> String
  fn anki_search_text (text : & str) -> String
  fn format_definition_for_anki (def : & str) -> String
  fn sentence_with_furigana (tokenizer : & JapaneseTokenizer , sentence : & str , target_word : & str ,) -> String
  fn to_katakana (text : & str) -> String
  fn pitch_number (pitch_accent : & str , mora_count : usize) -> usize
  fn pitch_pattern (reading : & str , pitch_accent : & str) -> (String , String)
  fn format_sentence_translation_for_anki (natural : Option < & str > , literal : Option < & str > ,) -> String
  ```

### `src/anki/sync.rs` (Role: general, Lines: 393)
- **Responsibility**: Core general logic in src/anki/sync.rs
- **Imports**: use std :: time :: Duration , use anyhow :: Result , use indicatif :: { ProgressBar , ProgressStyle } , use crate :: config :: AppConfig , use crate :: db :: { Database , MinedCard } , use crate :: nlp :: JapaneseTokenizer , use super :: client :: { add_note_params , anki_connected , anki_request , find_existing_anki_note , upload_anki_media , } , use super :: formatter :: { format_definition_for_anki , format_sentence_translation_for_anki , pitch_pattern , sentence_with_furigana , } , pub (super) use super :: sync_types :: { SyncOutcome , SyncProgress , SyncStats } 
- **Public Functions & Signatures**:
  ```rust
  async fn sync_to_anki (cfg : & AppConfig , db : & Database) -> Result < () >
  async fn sync_to_anki_with_progress (cfg : & AppConfig , db : & Database , on_progress : impl Fn (SyncProgress) + Send + Sync ,) -> Result < SyncStats >
  ```

### `src/anki/sync_types.rs` (Role: general, Lines: 83)
- **Responsibility**: Core general logic in src/anki/sync_types.rs
- **Types & Enums**:
  ```rust
  pub struct SyncProgress
  pub enum SyncOutcome
  pub struct SyncStats
  ```
- **Public Functions & Signatures**:
  ```rust
  fn stage (message : impl Into < String >) -> Self
  fn card (done : usize , total : usize , message : impl Into < String >) -> Self
  fn label (self) -> & 'static str
  fn record (& mut self , outcome : SyncOutcome)
  fn summary (& self) -> String
  ```

### `src/anki/tests.rs` (Role: general, Lines: 178)
- **Responsibility**: Core general logic in src/anki/tests.rs
- **Imports**: use super :: client :: * , use super :: formatter :: * , use super :: sync :: { validate_model_fields , SyncOutcome , SyncStats } 

### `src/anki.rs` (Role: general, Lines: 11)
- **Responsibility**: Core general logic in src/anki.rs
- **Imports**: pub use client :: * , pub (crate) use sync :: validate_model_fields , pub use sync :: { sync_to_anki , sync_to_anki_with_progress } 

### `src/bundle/archive.rs` (Role: general, Lines: 150)
- **Responsibility**: Core general logic in src/bundle/archive.rs
- **Imports**: use anyhow :: { Context , Result } , use console :: style , use indicatif :: { ProgressBar , ProgressStyle } , use std :: fs :: File , use std :: path :: { Path , PathBuf } , use std :: time :: { Duration , Instant } , use tar :: Builder , use walkdir :: WalkDir , use zstd :: Encoder , use super :: unpack :: read_bundle_manifest , use super :: CreateBundleOptions , use crate :: format :: format_duration 
- **Types & Enums**:
  ```rust
  pub struct BundleDurations
  ```
- **Public Functions & Signatures**:
  ```rust
  async fn find_matching_bundle (final_output : & Path , video_fp : & str , sub_fp : & str , options : & CreateBundleOptions < '_ > ,) -> Option < PathBuf >
  fn package_bundle_archive (temp_dir : & Path , final_output : & Path) -> Result < Duration >
  fn print_bundle_summary (final_output : & Path , video_path : & Path , durations : BundleDurations)
  ```

### `src/bundle/create.rs` (Role: general, Lines: 317)
- **Responsibility**: Core general logic in src/bundle/create.rs
- **Imports**: use anyhow :: { Context , Result } , use console :: style , use indicatif :: { ProgressBar , ProgressStyle } , use std :: path :: { Path , PathBuf } , use std :: process :: { Command , Stdio } , use std :: time :: { Duration , Instant } , use crate :: format :: format_duration , use crate :: srt :: { parse_subtitle , SubtitleSentence } , use super :: archive :: { find_matching_bundle , package_bundle_archive , print_bundle_summary , BundleDurations , } , use super :: destination :: resolve_bundle_destination , use super :: fingerprint :: { compute_subtitle_fingerprint , compute_video_fingerprint } , use super :: { BundleManifest , CreateBundleOptions } 
- **Public Functions & Signatures**:
  ```rust
  async fn create_bundle (video_path : & Path , subtitle_path : & Path , options : CreateBundleOptions < '_ > ,) -> Result < PathBuf >
  ```

### `src/bundle/destination.rs` (Role: general, Lines: 156)
- **Responsibility**: Core general logic in src/bundle/destination.rs
- **Imports**: use anyhow :: { Context , Result } , use console :: style , use std :: path :: { Path , PathBuf } , use crate :: config :: BundleStorageStrategy 
- **Public Functions & Signatures**:
  ```rust
  fn is_directory_writable (dir : & Path) -> bool
  fn resolve_bundle_destination (source_path : & Path , clean_stem : & str , strategy : BundleStorageStrategy , central_dir : & Path ,) -> Result < PathBuf >
  ```

### `src/bundle/duplicate_guard.rs` (Role: general, Lines: 161)
- **Responsibility**: Core general logic in src/bundle/duplicate_guard.rs
- **Imports**: use anyhow :: { Context , Result } , use console :: style , use std :: path :: PathBuf , use super :: unpack :: read_bundle_manifest , use crate :: db :: Database 
- **Types & Enums**:
  ```rust
  pub struct DuplicateSubtitleMatch
  ```
- **Public Functions & Signatures**:
  ```rust
  async fn check_duplicate_subtitle (video_name : & str , video_fp : & str , sub_fp : & str , db : Option < & Database > , search_dirs : & [PathBuf] ,) -> Option < DuplicateSubtitleMatch >
  fn prompt_duplicate_subtitle_warning (dup : & DuplicateSubtitleMatch , current_video_name : & str , sub_fp : & str , force : bool ,) -> Result < bool >
  ```

### `src/bundle/fingerprint.rs` (Role: general, Lines: 78)
- **Responsibility**: Core general logic in src/bundle/fingerprint.rs
- **Imports**: use anyhow :: { Context , Result } , use std :: fs :: File , use std :: io :: { Read , Seek , SeekFrom } , use std :: path :: Path 
- **Public Functions & Signatures**:
  ```rust
  fn compute_subtitle_fingerprint (subtitle_path : & Path) -> Result < String >
  fn compute_video_fingerprint (video_path : & Path) -> Result < String >
  ```

### `src/bundle/manage.rs` (Role: general, Lines: 130)
- **Responsibility**: Core general logic in src/bundle/manage.rs
- **Imports**: use anyhow :: { Context , Result } , use std :: path :: { Path , PathBuf } , use crate :: db :: Database 
- **Types & Enums**:
  ```rust
  pub struct BundledSourceCleanupItem
  ```
- **Public Functions & Signatures**:
  ```rust
  fn format_size (bytes : u64) -> String
  async fn get_bundled_items_with_existing_sources (db : & Database ,) -> Result < Vec < BundledSourceCleanupItem > >
  fn delete_source_media_files (items : & [BundledSourceCleanupItem]) -> Result < u64 >
  async fn delete_bundle_archive (bundle_path : & Path , db : Option < & Database >) -> Result < () >
  ```

### `src/bundle/replace.rs` (Role: general, Lines: 209)
- **Responsibility**: Core general logic in src/bundle/replace.rs
- **Imports**: use anyhow :: { Context , Result } , use console :: style , use std :: fs :: File , use std :: path :: { Path , PathBuf } , use super :: archive :: package_bundle_archive , use super :: fingerprint :: compute_subtitle_fingerprint , use super :: { get_bundles_cache_dir , BundleManifest } , use crate :: srt :: { format_sentences_as_srt , parse_subtitle } 
- **Public Functions & Signatures**:
  ```rust
  async fn replace_bundle_subtitle (bundle_path : & Path , new_sub_path : & Path) -> Result < () >
  ```

### `src/bundle/screenshots.rs` (Role: general, Lines: 240)
- **Responsibility**: Core general logic in src/bundle/screenshots.rs
- **Imports**: use anyhow :: { Context , Result } , use indicatif :: ProgressBar , use rayon :: prelude :: * , use std :: path :: Path , use std :: process :: { Command , Stdio } , use crate :: media :: MediaExtractor , use crate :: srt :: SubtitleSentence 
- **Public Functions & Signatures**:
  ```rust
  fn detect_video_fps (video_path : & Path) -> f64
  fn find_best_keyframe (target_frame : u64 , kf_frames : & [u64]) -> u64
  fn extract_bundle_screenshots (video_path : & Path , sentences : & [SubtitleSentence] , dest_dir : & Path , pb : & ProgressBar ,) -> Result < () >
  ```

### `src/bundle/tests.rs` (Role: general, Lines: 345)
- **Responsibility**: Core general logic in src/bundle/tests.rs
- **Imports**: use super :: fingerprint :: * , use super :: * , use std :: fs :: File , use std :: io :: Write , use zip :: write :: SimpleFileOptions , use zip :: ZipWriter 

### `src/bundle/unpack.rs` (Role: general, Lines: 190)
- **Responsibility**: Core general logic in src/bundle/unpack.rs
- **Imports**: use anyhow :: { Context , Result } , use std :: fs :: File , use std :: io :: Read , use std :: path :: Path , use zip :: ZipArchive , use super :: { get_bundles_cache_dir , BundleManifest , UnpackedBundle } 
- **Public Functions & Signatures**:
  ```rust
  fn unpack_bundle (koto_path : & Path) -> Result < UnpackedBundle >
  fn read_bundle_manifest (koto_path : & Path) -> Result < BundleManifest >
  ```

### `src/bundle.rs` (Role: general, Lines: 76)
- **Responsibility**: Core general logic in src/bundle.rs
- **Imports**: pub use create :: create_bundle , pub use manage :: * , pub use replace :: replace_bundle_subtitle , pub use unpack :: { read_bundle_manifest , unpack_bundle } , use serde :: { Deserialize , Serialize } , use std :: path :: { Path , PathBuf } , use crate :: db :: Database 
- **Types & Enums**:
  ```rust
  pub struct CreateBundleOptions
  pub struct BundleManifest
  pub struct UnpackedBundle
  ```
- **Public Functions & Signatures**:
  ```rust
  fn get_bundles_cache_dir () -> PathBuf
  fn is_bundle_file (path : & Path) -> bool
  fn is_bundle_dir (path : & Path) -> bool
  ```

### `src/commands/backfill.rs` (Role: general, Lines: 130)
- **Responsibility**: Core general logic in src/commands/backfill.rs
- **Imports**: use anyhow :: Result , use console :: style , use crate :: ai :: { CardBatchInput , UnifiedAiService } , use crate :: config :: AppConfig , use crate :: db :: cards :: MinedCard , use crate :: db :: Database , use crate :: dict :: LookupResult 
- **Public Functions & Signatures**:
  ```rust
  async fn run_backfill_translations_command (cfg : & AppConfig , db : & Database) -> Result < () >
  ```

### `src/commands/pairing.rs` (Role: general, Lines: 313)
- **Responsibility**: Core general logic in src/commands/pairing.rs
- **Imports**: use anyhow :: Result , use std :: path :: { Path , PathBuf } 
- **Public Functions & Signatures**:
  ```rust
  fn find_paired_subtitle_for_video (vid_path : & Path) -> Option < PathBuf >
  fn find_paired_media (input_path : & Path) -> Result < (PathBuf , PathBuf) >
  fn find_paired_media_for_bundling (input_path : & Path) -> Result < (PathBuf , PathBuf) >
  ```

### `src/commands/reports.rs` (Role: general, Lines: 139)
- **Responsibility**: Core general logic in src/commands/reports.rs
- **Imports**: use anyhow :: Result , use console :: style , use std :: path :: Path , use crate :: format :: format_timestamp , use crate :: reports :: { clear_reports , read_reports , reports_file_path , ReportEntry } 
- **Public Functions & Signatures**:
  ```rust
  fn run_reports_command (args : & [String]) -> Result < () >
  ```

### `src/commands/update/auto_check.rs` (Role: general, Lines: 70)
- **Responsibility**: Core general logic in src/commands/update/auto_check.rs
- **Imports**: use serde :: { Deserialize , Serialize } , use std :: path :: { Path , PathBuf } , use std :: time :: { SystemTime , UNIX_EPOCH } 
- **Types & Enums**:
  ```rust
  pub struct UpdateCheckCache
  ```
- **Public Functions & Signatures**:
  ```rust
  fn update_check_cache_path () -> PathBuf
  fn current_unix_secs () -> u64
  fn should_skip_auto_update_check (first_arg : Option < & str >) -> bool
  fn is_check_due (cache_path : & Path , now_unix : u64) -> bool
  fn save_check_cache (cache_path : & Path , now_unix : u64 , latest_version : & str)
  ```

### `src/commands/update/installer.rs` (Role: general, Lines: 200)
- **Responsibility**: Core general logic in src/commands/update/installer.rs
- **Imports**: use anyhow :: { bail , Context , Result } , use flate2 :: read :: GzDecoder , use indicatif :: { ProgressBar , ProgressStyle } , use std :: io :: { Cursor , Read , Write } , use std :: os :: unix :: fs :: PermissionsExt , use std :: path :: Path , use tar :: Archive 
- **Types & Enums**:
  ```rust
  pub struct ExtractedArchive
  ```
- **Public Functions & Signatures**:
  ```rust
  async fn download_archive_bytes (client : & reqwest :: Client , url : & str , user_agent : & str , expected_size : u64 , quiet : bool ,) -> Result < Vec < u8 > >
  fn extract_release_archive (archive_bytes : & [u8]) -> Result < ExtractedArchive >
  fn install_binary_atomically (target_exe : & Path , binary_bytes : & [u8]) -> Result < () >
  fn install_companion_files (extracted : & ExtractedArchive , target_exe : & Path) -> Vec < String >
  ```

### `src/commands/update/tests.rs` (Role: general, Lines: 201)
- **Responsibility**: Core general logic in src/commands/update/tests.rs
- **Imports**: use super :: installer :: { extract_release_archive , install_binary_atomically } , use super :: * , use flate2 :: write :: GzEncoder , use flate2 :: Compression , use std :: os :: unix :: fs :: PermissionsExt , use tar :: Builder 

### `src/commands/update.rs` (Role: general, Lines: 364)
- **Responsibility**: Core general logic in src/commands/update.rs
- **Imports**: use anyhow :: { bail , Context , Result } , use console :: style , use installer :: { download_archive_bytes , extract_release_archive , install_binary_atomically , install_companion_files , } , use serde :: { Deserialize , Serialize } , use std :: path :: PathBuf 
- **Types & Enums**:
  ```rust
  pub struct UpdateOptions
  pub struct SemVer
  pub struct GitHubAsset
  pub struct GitHubRelease
  pub struct UpdateReport
  ```
- **Public Functions & Signatures**:
  ```rust
  fn parse_update_args (args : & [String]) -> Result < UpdateOptions >
  fn parse_semver (raw : & str) -> Result < SemVer >
  fn is_outdated (current : & str , latest : & str) -> Result < bool >
  fn select_release_asset (release : & GitHubRelease) -> Result < & GitHubAsset >
  async fn run_update_command (args : & [String]) -> Result < () >
  ```

### `src/commands.rs` (Role: general, Lines: 234)
- **Responsibility**: Core general logic in src/commands.rs
- **Imports**: pub use backfill :: * , pub use pairing :: * , use anyhow :: Result , use console :: style , use std :: path :: PathBuf , use crate :: anki , use crate :: config :: AppConfig , use crate :: db :: Database , use crate :: format :: format_duration , use crate :: gui :: LaunchMode 
- **Public Functions & Signatures**:
  ```rust
  async fn handle_cli_args (args : & [String]) -> Result < Option < LaunchMode > >
  ```

### `src/config/ai.rs` (Role: general, Lines: 228)
- **Responsibility**: Core general logic in src/config/ai.rs
- **Imports**: use serde :: { Deserialize , Serialize } 
- **Types & Enums**:
  ```rust
  pub struct AiSettings
  ```
- **Public Functions & Signatures**:
  ```rust
  fn has_valid_api_key (& self) -> bool
  fn has_agy_cli (& self) -> bool
  fn has_opencode_cli (& self) -> bool
  fn has_valid_gemini_key (& self) -> bool
  fn primary_provider_label (& self) -> String
  fn provider_chain_labels (& self) -> Vec < String >
  fn promote_model (& mut self , winning_model : & str) -> bool
  ```

### `src/config/card_quality.rs` (Role: general, Lines: 125)
- **Responsibility**: Core general logic in src/config/card_quality.rs
- **Imports**: use serde :: { Deserialize , Serialize } 
- **Types & Enums**:
  ```rust
  pub struct MiningSettings
  pub struct NadeshikoSettings
  pub struct GrammarSettings
  pub struct AudioEditorSettings
  ```
- **Public Functions & Signatures**:
  ```rust
  fn effective_max_alternatives (& self) -> usize
  fn effective_base_url (& self) -> & str
  fn effective_page_size (& self) -> usize
  fn effective_timeout_secs (& self) -> u64
  fn resolved_api_key (& self) -> Option < String >
  fn has_api_key (& self) -> bool
  ```

### `src/config/tests.rs` (Role: general, Lines: 111)
- **Responsibility**: Core general logic in src/config/tests.rs
- **Imports**: use super :: * 

### `src/config.rs` (Role: general, Lines: 350)
- **Responsibility**: Core general logic in src/config.rs
- **Imports**: use anyhow :: Result , use serde :: { Deserialize , Serialize } , use std :: path :: PathBuf , pub (crate) use ai :: cli_in_path , pub use ai :: AiSettings , pub use card_quality :: { AudioEditorSettings , GrammarSettings , MiningSettings , NadeshikoSettings } 
- **Types & Enums**:
  ```rust
  pub struct AnkiSettings
  pub struct DictionarySettings
  pub enum BundleStorageStrategy
  pub struct PreparationSettings
  pub struct AppConfig
  ```
- **Public Functions & Signatures**:
  ```rust
  fn parallelism (& self) -> usize
  fn default_data_dir () -> PathBuf
  fn default_config_dir () -> PathBuf
  fn inspect () -> Result < Self >
  fn load () -> Result < Self >
  fn save_auto_audio (enabled : bool) -> Result < () >
  fn save (& self) -> Result < () >
  fn persist_ai_model_order (winning_model : & str) -> Result < bool >
  ```

### `src/db/bundles.rs` (Role: general, Lines: 114)
- **Responsibility**: Core general logic in src/db/bundles.rs
- **Imports**: use anyhow :: { Context , Result } , use sea_orm :: { sea_query :: OnConflict , ColumnTrait , EntityTrait , QueryFilter , QueryOrder , Set } , use std :: path :: { Path , PathBuf } , use super :: entities :: * , use super :: Database 
- **Public Functions & Signatures**:
  ```rust
  async fn record_bundle (& self , bundle_path : & Path , source_video : & str , source_subtitle : & str , video_fingerprint : & str , subtitle_fingerprint : & str ,) -> Result < () >
  async fn find_existing_bundle (& self , video_fingerprint : & str , subtitle_fingerprint : & str ,) -> Result < Option < PathBuf > >
  async fn find_bundle_by_subtitle_fingerprint (& self , subtitle_fingerprint : & str ,) -> Result < Option < bundled_media :: Model > >
  async fn get_all_bundled_media (& self) -> Result < Vec < bundled_media :: Model > >
  async fn delete_bundled_media_by_path (& self , bundle_path : & str) -> Result < () >
  async fn prune_missing_bundles (& self) -> Result < usize >
  ```

### `src/db/cache.rs` (Role: general, Lines: 394)
- **Responsibility**: Core general logic in src/db/cache.rs
- **Imports**: use anyhow :: Result , use sea_orm :: { sea_query :: OnConflict , ColumnTrait , Condition , ConnectionTrait , EntityTrait , PaginatorTrait , QueryFilter , QueryOrder , QuerySelect , Set , TransactionTrait , } , use super :: entities :: * , use super :: Database 
- **Types & Enums**:
  ```rust
  pub struct GetCachedAiParams
  ```
- **Public Functions & Signatures**:
  ```rust
  async fn get_cached_definition (& self , expression : & str ,) -> Result < Option < (String , String , String) > >
  async fn cache_definition (& self , expression : & str , reading : & str , definition : & str , pitch : & str ,) -> Result < () >
  async fn get_cached_candidates (& self , expression : & str ,) -> Result < Option < Vec < crate :: dict :: LookupResult > > >
  async fn cache_candidates (& self , expression : & str , candidates : & [crate :: dict :: LookupResult] ,) -> Result < () >
  async fn get_cached_ai_analysis (& self , p : GetCachedAiParams < '_ > ,) -> Result < Option < crate :: ai :: AiAnalysisResult > >
  async fn cache_ai_analysis (& self , sentence : & str , target_word : & str , model : & str , res : & crate :: ai :: AiAnalysisResult ,) -> Result < () >
  async fn clean_expired_ai_cache (& self , ttl_minutes : usize) -> Result < usize >
  async fn is_offline_dict_indexed (& self) -> Result < bool >
  async fn insert_offline_terms_batch (& mut self , terms : & [(String , String , String , String , String , i64)] ,) -> Result < usize >
  async fn query_offline_terms (& self , word : & str , exact_only : bool ,) -> Result < Vec < crate :: dict :: LookupResult > >
  ```

### `src/db/cards/tests.rs` (Role: general, Lines: 68)
- **Responsibility**: Core general logic in src/db/cards/tests.rs
- **Imports**: use std :: path :: PathBuf , use super :: * 

### `src/db/cards.rs` (Role: general, Lines: 240)
- **Responsibility**: Core general logic in src/db/cards.rs
- **Imports**: use anyhow :: Result , use sea_orm :: { sea_query :: Expr , ColumnTrait , EntityTrait , PaginatorTrait , QueryFilter , QueryOrder , Set , } , use std :: collections :: HashSet , use std :: path :: PathBuf , use super :: entities :: * , use super :: Database 
- **Types & Enums**:
  ```rust
  pub struct MinedCard
  pub struct CardSourceMeta
  pub struct SaveMinedCardParams
  ```
- **Public Functions & Signatures**:
  ```rust
  async fn save_mined_card (& self , params : SaveMinedCardParams < '_ >) -> Result < i64 >
  async fn save_mined_card_with_meta (& self , params : SaveMinedCardParams < '_ > , meta : CardSourceMeta < '_ > ,) -> Result < (i64 , Option < (String , String) >) >
  async fn get_cards_pending_anki_sync (& self) -> Result < Vec < (MinedCard , Option < i64 >) > >
  async fn count_cards_pending_anki_sync (& self) -> Result < usize >
  async fn has_mined_cards (& self) -> Result < bool >
  async fn get_cards_missing_translations (& self) -> Result < Vec < MinedCard > >
  async fn update_card_translations (& self , card_id : i64 , english_natural : Option < & str > , english_literal : Option < & str > ,) -> Result < () >
  async fn mark_mined_card_synced (& self , card_id : i64 , anki_note_id : i64) -> Result < () >
  async fn get_unsynced_media_paths (& self) -> Result < HashSet < PathBuf > >
  ```

### `src/db/entities/ai_analysis_cache.rs` (Role: general, Lines: 24)
- **Responsibility**: Core general logic in src/db/entities/ai_analysis_cache.rs
- **Imports**: use sea_orm :: entity :: prelude :: * 
- **Types & Enums**:
  ```rust
  pub struct Model
  pub enum Relation
  ```

### `src/db/entities/all_candidates_cache.rs` (Role: general, Lines: 15)
- **Responsibility**: Core general logic in src/db/entities/all_candidates_cache.rs
- **Imports**: use sea_orm :: entity :: prelude :: * 
- **Types & Enums**:
  ```rust
  pub struct Model
  pub enum Relation
  ```

### `src/db/entities/bundled_media.rs` (Role: general, Lines: 20)
- **Responsibility**: Core general logic in src/db/entities/bundled_media.rs
- **Imports**: use sea_orm :: entity :: prelude :: * 
- **Types & Enums**:
  ```rust
  pub struct Model
  pub enum Relation
  ```

### `src/db/entities/dictionary_cache.rs` (Role: general, Lines: 17)
- **Responsibility**: Core general logic in src/db/entities/dictionary_cache.rs
- **Imports**: use sea_orm :: entity :: prelude :: * 
- **Types & Enums**:
  ```rust
  pub struct Model
  pub enum Relation
  ```

### `src/db/entities/grammar_cache.rs` (Role: general, Lines: 20)
- **Responsibility**: Core general logic in src/db/entities/grammar_cache.rs
- **Imports**: use sea_orm :: entity :: prelude :: * 
- **Types & Enums**:
  ```rust
  pub struct Model
  pub enum Relation
  ```

### `src/db/entities/ignored_words.rs` (Role: general, Lines: 14)
- **Responsibility**: Core general logic in src/db/entities/ignored_words.rs
- **Imports**: use sea_orm :: entity :: prelude :: * 
- **Types & Enums**:
  ```rust
  pub struct Model
  pub enum Relation
  ```

### `src/db/entities/known_words.rs` (Role: general, Lines: 15)
- **Responsibility**: Core general logic in src/db/entities/known_words.rs
- **Imports**: use sea_orm :: entity :: prelude :: * 
- **Types & Enums**:
  ```rust
  pub struct Model
  pub enum Relation
  ```

### `src/db/entities/mined_cards.rs` (Role: general, Lines: 36)
- **Responsibility**: Core general logic in src/db/entities/mined_cards.rs
- **Imports**: use sea_orm :: entity :: prelude :: * 
- **Types & Enums**:
  ```rust
  pub struct Model
  pub enum Relation
  ```

### `src/db/entities/normalized_lines.rs` (Role: general, Lines: 16)
- **Responsibility**: Core general logic in src/db/entities/normalized_lines.rs
- **Imports**: use sea_orm :: entity :: prelude :: * 
- **Types & Enums**:
  ```rust
  pub struct Model
  pub enum Relation
  ```

### `src/db/entities/offline_terms.rs` (Role: general, Lines: 19)
- **Responsibility**: Core general logic in src/db/entities/offline_terms.rs
- **Imports**: use sea_orm :: entity :: prelude :: * 
- **Types & Enums**:
  ```rust
  pub struct Model
  pub enum Relation
  ```

### `src/db/entities/online_search_cache.rs` (Role: general, Lines: 17)
- **Responsibility**: Core general logic in src/db/entities/online_search_cache.rs
- **Imports**: use sea_orm :: entity :: prelude :: * 
- **Types & Enums**:
  ```rust
  pub struct Model
  pub enum Relation
  ```

### `src/db/entities.rs` (Role: general, Lines: 23)
- **Responsibility**: Core general logic in src/db/entities.rs
- **Imports**: pub use ai_analysis_cache :: Entity as AiAnalysisCache , pub use all_candidates_cache :: Entity as AllCandidatesCache , pub use bundled_media :: Entity as BundledMedia , pub use dictionary_cache :: Entity as DictionaryCache , pub use grammar_cache :: Entity as GrammarCache , pub use ignored_words :: Entity as IgnoredWords , pub use known_words :: Entity as KnownWords , pub use mined_cards :: Entity as MinedCards , pub use normalized_lines :: Entity as NormalizedLines , pub use offline_terms :: Entity as OfflineTerms , pub use online_search_cache :: Entity as OnlineSearchCache 

### `src/db/normalized.rs` (Role: general, Lines: 60)
- **Responsibility**: Core general logic in src/db/normalized.rs
- **Imports**: use anyhow :: Result , use sea_orm :: { sea_query :: OnConflict , ColumnTrait , EntityTrait , QueryFilter , Set } , use std :: collections :: HashMap , use super :: entities :: normalized_lines , use super :: Database 
- **Public Functions & Signatures**:
  ```rust
  async fn get_all_normalized_lines (& self , model_version : & str ,) -> Result < HashMap < String , String > >
  async fn save_normalized_lines_batch (& self , model_version : & str , rows : & [(String , String)] ,) -> Result < () >
  ```

### `src/db/quality_cache.rs` (Role: general, Lines: 124)
- **Responsibility**: Core general logic in src/db/quality_cache.rs
- **Imports**: use anyhow :: Result , use sea_orm :: { sea_query :: OnConflict , EntityTrait , Set } , use super :: entities :: * , use super :: Database 
- **Types & Enums**:
  ```rust
  pub struct CachedOnlineSearch
  pub struct CachedGrammarEntry
  pub struct GrammarCacheWrite
  ```
- **Public Functions & Signatures**:
  ```rust
  async fn get_online_search_cache (& self , cache_key : & str ,) -> Result < Option < CachedOnlineSearch > >
  async fn put_online_search_cache (& self , cache_key : & str , provider : & str , query : & str , response_json : & str ,) -> Result < () >
  async fn get_grammar_cache (& self , cache_key : & str) -> Result < Option < CachedGrammarEntry > >
  async fn put_grammar_cache (& self , cache_key : & str , entry : GrammarCacheWrite < '_ > ,) -> Result < () >
  async fn table_accessible (& self , table_name : & str) -> bool
  ```

### `src/db/quality_tests.rs` (Role: general, Lines: 141)
- **Responsibility**: Core general logic in src/db/quality_tests.rs
- **Imports**: use super :: * 

### `src/db/undo.rs` (Role: general, Lines: 156)
- **Responsibility**: Core general logic in src/db/undo.rs
- **Imports**: use anyhow :: { bail , Result } , use sea_orm :: { sea_query :: OnConflict , ColumnTrait , EntityTrait , QueryFilter , Set , TransactionTrait , } , use super :: entities :: * , use super :: Database 
- **Types & Enums**:
  ```rust
  pub struct WordSnapshot
  pub struct UndoMinedCardRequest
  ```
- **Public Functions & Signatures**:
  ```rust
  async fn get_known_word_snapshot (& self , word : & str) -> Result < Option < WordSnapshot > >
  async fn get_ignored_word_added_at (& self , word : & str) -> Result < Option < String > >
  async fn undo_mined_card (& self , req : UndoMinedCardRequest < '_ >) -> Result < () >
  async fn restore_known_word_state (& self , word : & str , previous : Option < & WordSnapshot > ,) -> Result < () >
  async fn restore_ignored_word_state (& self , word : & str , previous_added_at : Option < & str > ,) -> Result < () >
  async fn is_media_path_referenced_by_other_card (& self , path : & str , exclude_card_id : Option < i64 > ,) -> Result < bool >
  ```

### `src/db/words.rs` (Role: general, Lines: 188)
- **Responsibility**: Core general logic in src/db/words.rs
- **Imports**: use anyhow :: Result , use sea_orm :: { sea_query :: OnConflict , ColumnTrait , EntityTrait , PaginatorTrait , QueryFilter , QueryOrder , Set , TransactionTrait , } , use std :: collections :: HashSet , use super :: entities :: * , use super :: Database 
- **Public Functions & Signatures**:
  ```rust
  async fn word_counts (& self) -> Result < (usize , usize , usize) >
  async fn bundle_count (& self) -> Result < usize >
  async fn get_known_words (& self) -> Result < HashSet < String > >
  async fn add_known_words (& self , words : & [String]) -> Result < usize >
  async fn add_known_words_with_source (& self , words : & [String] , source : & str ,) -> Result < usize >
  async fn get_known_words_sorted_by_source (& self , source : & str) -> Result < Vec < String > >
  async fn remove_known_words (& self , words : & [String]) -> Result < usize >
  async fn get_ignored_words (& self) -> Result < HashSet < String > >
  async fn add_ignored_word (& self , word : & str) -> Result < () >
  async fn add_ignored_words (& self , words : & [String]) -> Result < usize >
  async fn get_ignored_words_sorted (& self) -> Result < Vec < String > >
  async fn remove_ignored_words (& self , words : & [String]) -> Result < usize >
  ```

### `src/db.rs` (Role: general, Lines: 279)
- **Responsibility**: Core general logic in src/db.rs
- **Imports**: use anyhow :: { Context , Result } , use sea_orm :: { ConnectOptions , ConnectionTrait , Database as SeaDatabase , DatabaseConnection } , use std :: path :: Path , pub use cache :: * , pub use cards :: * , pub use entities :: * , pub use quality_cache :: * , pub use undo :: * 
- **Types & Enums**:
  ```rust
  pub struct Database
  ```
- **Public Functions & Signatures**:
  ```rust
  async fn open (db_path : & Path) -> Result < Self >
  async fn close (self) -> Result < () >
  ```

### `src/dict/context.rs` (Role: general, Lines: 257)
- **Responsibility**: Core general logic in src/dict/context.rs
- **Types & Enums**:
  ```rust
  pub enum ContextHint
  ```
- **Public Functions & Signatures**:
  ```rust
  fn context_hint (sentence : & str , target_word : & str) -> Option < ContextHint >
  fn sense_line_score (line : & str , hint : ContextHint) -> i32
  fn format_contextual_definition (definition : & str , hint : Option < ContextHint > , max_senses : usize , max_glosses : usize ,) -> String
  fn has_contextual_sense (definition : & str , hint : ContextHint) -> bool
  fn parse_senses (def : & str) -> Vec < String >
  fn is_placeholder_definition (definition : & str) -> bool
  fn truncate_definition (def : & str , max_senses : usize , max_glosses : usize) -> String
  fn sort_candidates_for_context (candidates : & mut [crate :: dict :: LookupResult] , target_word : & str , target_reading : & str ,)
  ```

### `src/dict/offline.rs` (Role: general, Lines: 287)
- **Responsibility**: Core general logic in src/dict/offline.rs
- **Imports**: use anyhow :: Result , use indicatif :: { ProgressBar , ProgressStyle } , use std :: io :: { Read , Write } 
- **Public Functions & Signatures**:
  ```rust
  async fn ensure_offline_dictionaries_ready_with_progress (client : & reqwest :: Client , db : & mut crate :: db :: Database , mut on_status : impl FnMut (& str) + Send + Sync ,) -> Result < () >
  async fn download_file_with_progress (client : & reqwest :: Client , url : & str , target_path : & std :: path :: Path ,) -> Result < () >
  fn extract_text_from_yomitan_json (v : & serde_json :: Value , out : & mut Vec < String >)
  ```

### `src/dict/pitch.rs` (Role: general, Lines: 64)
- **Responsibility**: Core general logic in src/dict/pitch.rs
- **Public Functions & Signatures**:
  ```rust
  fn split_morae (reading : & str) -> Vec < String >
  fn format_pitch_accent (reading : & str , pitch_num : usize) -> (String , String , usize)
  ```

### `src/dict/service.rs` (Role: general, Lines: 346)
- **Responsibility**: Core general logic in src/dict/service.rs
- **Imports**: use anyhow :: Result , use super :: context :: is_placeholder_definition , use super :: offline , use super :: LookupResult 
- **Types & Enums**:
  ```rust
  pub struct LookupLimits
  pub struct DictionaryService
  ```
- **Public Functions & Signatures**:
  ```rust
  async fn lookup_with_db (db : & crate :: db :: Database , word : & str , limits : LookupLimits ,) -> Result < LookupResult >
  fn parse_entry (data : & serde_json :: Value , word : & str , max_senses : usize , max_glosses : usize ,) -> LookupResult
  async fn lookup_all_candidates (client : & reqwest :: Client , word : & str , max_senses : usize , max_glosses : usize ,) -> Result < Vec < LookupResult > >
  async fn ensure_offline_dictionaries_ready_with_progress (client : & reqwest :: Client , db : & mut crate :: db :: Database , on_status : impl FnMut (& str) + Send + Sync ,) -> Result < () >
  async fn lookup_all_candidates_cached (client : & reqwest :: Client , db : Option < & crate :: db :: Database > , word : & str , limits : LookupLimits ,) -> Result < Vec < LookupResult > >
  ```

### `src/dict/tests.rs` (Role: general, Lines: 274)
- **Responsibility**: Core general logic in src/dict/tests.rs
- **Imports**: use super :: * 

### `src/dict.rs` (Role: general, Lines: 21)
- **Responsibility**: Core general logic in src/dict.rs
- **Imports**: pub use context :: * , pub use pitch :: * , pub use service :: * , use serde :: { Deserialize , Serialize } 
- **Types & Enums**:
  ```rust
  pub struct LookupResult
  ```

### `src/doctor/services.rs` (Role: general, Lines: 242)
- **Responsibility**: Core general logic in src/doctor/services.rs
- **Imports**: use super :: Report , use crate :: anki , use crate :: config :: { cli_in_path , AiSettings , AnkiSettings , GrammarSettings , NadeshikoSettings } , use std :: path :: Path , use std :: time :: Duration 

### `src/doctor/storage.rs` (Role: general, Lines: 191)
- **Responsibility**: Core general logic in src/doctor/storage.rs
- **Imports**: use super :: Report , use crate :: { config :: { self , AppConfig } , nlp :: JapaneseTokenizer , } , use anyhow :: { ensure , Result } , use rustix :: fs :: { access , Access } , use sea_orm :: sqlx :: { self , sqlite :: SqliteConnectOptions , ConnectOptions } , use std :: { fs :: File , io :: Read , path :: Path } , use sudachi :: dic :: header :: { Header , HeaderVersion } 

### `src/doctor.rs` (Role: general, Lines: 156)
- **Responsibility**: Core general logic in src/doctor.rs
- **Imports**: use crate :: config :: { self , AppConfig } , use anyhow :: Result , use serde :: Serialize 
- **Types & Enums**:
  ```rust
  pub enum Status
  pub struct Check
  pub struct Report
  ```
- **Public Functions & Signatures**:
  ```rust
  fn label (self) -> & 'static str
  fn summary (& self) -> String
  async fn inspect () -> Report
  async fn run (args : & [String]) -> Result < i32 >
  ```

### `src/domain/audio.rs` (Role: domain, Lines: 110)
- **Responsibility**: Core domain logic in src/domain/audio.rs
- **Imports**: use serde :: { Deserialize , Serialize } 
- **Types & Enums**:
  ```rust
  pub struct AudioBoundaries
  ```
- **Public Functions & Signatures**:
  ```rust
  fn for_local_cue (cue_start_ms : u64 , cue_end_ms : u64 , padding_secs : f64) -> Self
  fn for_sentence_clip (duration_ms : u64) -> Self
  fn duration_ms (& self) -> u64
  fn is_custom (& self) -> bool
  fn effective_min_duration (& self , configured_min_ms : u64) -> u64
  fn adjust_start (& mut self , delta_ms : i64 , min_duration_ms : u64)
  fn adjust_end (& mut self , delta_ms : i64 , min_duration_ms : u64)
  fn reset (& mut self)
  fn set_media_duration (& mut self , duration_ms : u64)
  fn media_stem (& self , base_stem : & str) -> String
  ```

### `src/domain/draft.rs` (Role: domain, Lines: 270)
- **Responsibility**: Core domain logic in src/domain/draft.rs
- **Imports**: use std :: path :: PathBuf , use crate :: ai :: AiAnalysisResult , use crate :: dict :: LookupResult , use super :: audio :: AudioBoundaries , use super :: example :: SentenceExample 
- **Types & Enums**:
  ```rust
  pub struct DraftEditableFields
  pub enum TranslationField
  pub struct CardDraft
  ```
- **Public Functions & Signatures**:
  ```rust
  fn new (example : & SentenceExample , source_dict : LookupResult , padding_secs : f64) -> Self
  fn set_ai_analysis (& mut self , analysis : AiAnalysisResult)
  fn select_dict_candidate (& mut self , cand : LookupResult)
  fn effective_dict_base (& self) -> & LookupResult
  fn effective_reading (& self) -> & str
  fn effective_pitch_accent (& self) -> & str
  fn effective_definition (& self) -> String
  fn ai_suggested_definition (& self) -> Option < String >
  fn effective_eng_natural (& self) -> Option < String >
  fn effective_eng_literal (& self) -> Option < String >
  fn effective_kan_natural (& self) -> Option < String >
  fn effective_kan_literal (& self) -> Option < String >
  fn effective_lookup (& self) -> LookupResult
  fn has_manual_definition (& self) -> bool
  fn editable_snapshot (& self) -> DraftEditableFields
  fn baseline_field_value (& self , field : TranslationField) -> String
  fn apply_edited_fields (& mut self , edited : & DraftEditableFields)
  fn reset_field (& mut self , field : TranslationField)
  ```

### `src/domain/example.rs` (Role: domain, Lines: 397)
- **Responsibility**: Core domain logic in src/domain/example.rs
- **Imports**: use serde :: { Deserialize , Serialize } , use std :: path :: PathBuf , use crate :: miner :: CandidateSentence 
- **Types & Enums**:
  ```rust
  pub enum SentenceSource
  pub enum ExampleIdentity
  pub struct SentenceExample
  pub enum SelectedExample
  pub struct CandidateGroup
  ```
- **Public Functions & Signatures**:
  ```rust
  fn as_str (self) -> & 'static str
  fn display_label (self) -> & 'static str
  fn from_local_candidate (cand : & CandidateSentence) -> Self
  fn source (& self) -> SentenceSource
  fn target_word (& self) -> & str
  fn stable_source_id (& self) -> String
  fn media_stem (& self) -> String
  fn from_local_candidate (cand : & CandidateSentence) -> Self
  fn difficulty_label (& self) -> String
  fn is_online (& self) -> bool
  fn source_attribution (& self) -> Option < String >
  fn to_candidate_sentence (& self) -> CandidateSentence
  fn from_single (cand : CandidateSentence) -> Self
  fn from_local_examples (examples : Vec < CandidateSentence >) -> Option < Self >
  fn local_count (& self) -> usize
  fn active_local_index (& self) -> usize
  fn active_example (& self) -> SentenceExample
  fn active_local_candidate (& self) -> Option < & CandidateSentence >
  fn primary_candidate (& self) -> & CandidateSentence
  fn active_identity (& self) -> ExampleIdentity
  fn cycle_next (& mut self) -> bool
  fn cycle_prev (& mut self) -> bool
  fn select_online (& mut self , example : SentenceExample)
  fn restore_local (& mut self)
  ```

### `src/domain/tests.rs` (Role: domain, Lines: 167)
- **Responsibility**: Core domain logic in src/domain/tests.rs
- **Imports**: use std :: path :: PathBuf , use super :: * , use crate :: ai :: AiAnalysisResult , use crate :: dict :: LookupResult , use crate :: domain :: draft :: TranslationField , use crate :: miner :: CandidateSentence , use crate :: srt :: SubtitleSentence 

### `src/domain.rs` (Role: domain, Lines: 12)
- **Responsibility**: Core domain logic in src/domain.rs
- **Imports**: pub use audio :: AudioBoundaries , pub use draft :: { CardDraft , DraftEditableFields } , pub use example :: { CandidateGroup , ExampleIdentity , SelectedExample , SentenceExample , SentenceSource , } 

### `src/format.rs` (Role: general, Lines: 135)
- **Responsibility**: Core general logic in src/format.rs
- **Imports**: use std :: cmp :: Ordering , use std :: io :: { self , IsTerminal , Write } , use std :: time :: Duration 
- **Public Functions & Signatures**:
  ```rust
  fn natural_cmp (left : & str , right : & str) -> Ordering
  fn format_timestamp (start_ms : u64) -> String
  fn format_ms_precise (ms : u64) -> String
  fn format_duration (d : Duration) -> String
  fn confirm_cli (message : & str , default_yes : bool) -> io :: Result < bool >
  ```

### `src/gui/audio.rs` (Role: tui, Lines: 310)
- **Responsibility**: Core tui logic in src/gui/audio.rs
- **Imports**: use std :: future :: Future , use std :: path :: PathBuf , use std :: process :: Stdio , use std :: sync :: Arc , use slint :: ComponentHandle , use tokio :: process :: Command , use tokio :: sync :: oneshot , use tokio :: task :: Id , use super :: state :: SharedState , use crate :: ui_types :: MainWindow 
- **Types & Enums**:
  ```rust
  pub enum Source
  pub enum Clip
  pub struct AudioPlayer
  ```
- **Public Functions & Signatures**:
  ```rust
  fn stop (& mut self)
  fn stop (ui : & MainWindow , state : & SharedState)
  fn toggle (ui : & MainWindow , state : & SharedState , source : Source , prepare : impl Future < Output = Result < Clip , String > > + Send + 'static ,)
  fn cue (ui : & MainWindow , state : & SharedState , source : Source , segment : Option < (PathBuf , u64 , u64) > ,)
  fn bind_auto_audio (ui : & MainWindow , state : & SharedState)
  fn autoplay (ui : & MainWindow , state : & SharedState , view : i32)
  ```

### `src/gui/bindings.rs` (Role: tui, Lines: 388)
- **Responsibility**: Core tui logic in src/gui/bindings.rs
- **Imports**: use std :: sync :: Arc , use slint :: { ComponentHandle , Image } , use crate :: gui :: state :: { pick_media_dialog , SharedState , VIEW_BUNDLES , VIEW_DOCTOR , VIEW_HOME , VIEW_QUEUE , VIEW_REPORTS , VIEW_SETTINGS , VIEW_VOCAB , } , use crate :: gui :: { explore_ctrl , home_ctrl , manage_ctrl , mining_ctrl , mining_media , nadeshiko_ctrl , queue_ctrl , settings_ctrl , } , use crate :: ui_types :: MainWindow 
- **Public Functions & Signatures**:
  ```rust
  fn bind_all (ui : & MainWindow , state : & SharedState)
  ```

### `src/gui/bindings_manage.rs` (Role: tui, Lines: 124)
- **Responsibility**: Core tui logic in src/gui/bindings_manage.rs
- **Imports**: use std :: sync :: Arc , use slint :: ComponentHandle , use crate :: gui :: state :: SharedState , use crate :: gui :: { manage_ctrl , settings_ctrl } , use crate :: ui_types :: MainWindow 
- **Public Functions & Signatures**:
  ```rust
  fn bind_all (ui : & MainWindow , state : & SharedState)
  ```

### `src/gui/explore_ctrl.rs` (Role: tui, Lines: 353)
- **Responsibility**: Core tui logic in src/gui/explore_ctrl.rs
- **Imports**: use std :: path :: PathBuf , use std :: sync :: Arc , use slint :: ComponentHandle , use crate :: db :: Database , use crate :: dict :: { DictionaryService , LookupLimits } , use crate :: gui :: explore_item :: { filter_lines , sort_lines } , use crate :: gui :: explore_prep :: prepare_explore , use crate :: gui :: explore_sync :: sync_ui , use crate :: gui :: mining_media :: start_single_word_session , use crate :: gui :: progress :: file_list_summary , use crate :: gui :: state :: { ExploreState , SharedState , VIEW_EXPLORE } , use crate :: miner :: { context , BuildCandidateParams , MiningEngine } , use crate :: nlp :: JapaneseTokenizer , use crate :: ui_types :: MainWindow 
- **Public Functions & Signatures**:
  ```rust
  fn start_explore (ui : & MainWindow , state : & SharedState , paths : Vec < PathBuf >)
  fn set_filter (ui : & MainWindow , state : & SharedState , tier : i32)
  fn toggle_sort (ui : & MainWindow , state : & SharedState)
  fn set_search (ui : & MainWindow , state : & SharedState , query : String)
  fn select_row (ui : & MainWindow , state : & SharedState , idx : i32)
  fn select_unknown (ui : & MainWindow , state : & SharedState , idx : i32)
  fn toggle_row_mine (ui : & MainWindow , state : & SharedState , idx : i32)
  fn preview_audio (ui : & MainWindow , state : & SharedState , idx : i32)
  fn mark_word (ui : & MainWindow , state : & SharedState , ignore : bool)
  fn mine_selected (ui : & MainWindow , state : & SharedState)
  ```

### `src/gui/explore_item.rs` (Role: tui, Lines: 115)
- **Responsibility**: Core tui logic in src/gui/explore_item.rs
- **Imports**: use std :: collections :: HashSet , use crate :: nlp :: JapaneseTokenizer , use crate :: srt :: SubtitleSentence 
- **Types & Enums**:
  ```rust
  pub struct UnknownEntry
  pub struct ExploreLine
  ```
- **Public Functions & Signatures**:
  ```rust
  fn tier_rank (& self) -> i32
  fn tier_label (& self) -> & 'static str
  fn refresh_unknowns (& mut self , known : & HashSet < String > , ignored : & HashSet < String >)
  fn build_explore_lines (subs : & [SubtitleSentence] , tokenizer : & JapaneseTokenizer , known : & HashSet < String > , ignored : & HashSet < String > ,) -> Vec < ExploreLine >
  fn sort_lines (lines : & mut [ExploreLine] , by_timeline : bool)
  fn filter_lines (lines : & [ExploreLine] , tier_filter : i32 , query : & str) -> Vec < usize >
  ```

### `src/gui/explore_prep.rs` (Role: tui, Lines: 134)
- **Responsibility**: Core tui logic in src/gui/explore_prep.rs
- **Imports**: use std :: collections :: HashMap , use std :: path :: PathBuf , use std :: sync :: Arc , use slint :: Weak , use crate :: config :: AppConfig , use crate :: db :: Database , use crate :: dict :: DictionaryService , use crate :: gui :: explore_item :: { build_explore_lines , filter_lines } , use crate :: gui :: progress :: { file_list_summary , plural , ProgressTarget , StepTracker } , use crate :: gui :: state :: ExploreState , use crate :: nlp :: JapaneseTokenizer , use crate :: ui_types :: MainWindow 
- **Public Functions & Signatures**:
  ```rust
  async fn prepare_explore (paths : & [PathBuf] , cfg : & AppConfig , http : & Arc < reqwest :: Client > , weak : & Weak < MainWindow > ,) -> anyhow :: Result < (Arc < JapaneseTokenizer > , ExploreState) >
  ```

### `src/gui/explore_sync.rs` (Role: tui, Lines: 109)
- **Responsibility**: Core tui logic in src/gui/explore_sync.rs
- **Imports**: use slint :: { ModelRc , SharedString , VecModel } , use crate :: format :: format_timestamp , use crate :: gui :: state :: SharedState , use crate :: ui_types :: { ExploreRow , MainWindow } 
- **Public Functions & Signatures**:
  ```rust
  fn sync_ui (ui : & MainWindow , state : & SharedState)
  ```

### `src/gui/home_ctrl.rs` (Role: tui, Lines: 342)
- **Responsibility**: Core tui logic in src/gui/home_ctrl.rs
- **Imports**: use std :: path :: PathBuf , use std :: sync :: Arc , use slint :: ComponentHandle , use crate :: anki , use crate :: commands , use crate :: config :: AppConfig , use crate :: db :: Database , use crate :: gui :: progress :: { file_list_summary , push_home_status } , use crate :: gui :: state :: { SharedState , VIEW_MINE } , use crate :: gui :: { explore_ctrl , mine_prep , mining_ctrl } , use crate :: nlp :: JapaneseTokenizer , use crate :: queue , use crate :: reports , use crate :: session :: controller :: SessionController , use crate :: srt :: SubtitleSentence , use crate :: ui_types :: { MainWindow , ProgressStep } 
- **Public Functions & Signatures**:
  ```rust
  fn refresh_home_stats (ui : & MainWindow , state : & SharedState)
  fn sync_anki_action (ui : & MainWindow , state : & SharedState)
  fn check_update_action (ui : & MainWindow , state : & SharedState)
  fn load_inputs_for_mine (ui : & MainWindow , state : & SharedState , paths : Vec < PathBuf >)
  async fn collect_paired_cues (paths : & [PathBuf] ,) -> anyhow :: Result < Vec < (PathBuf , Vec < SubtitleSentence >) > >
  fn load_inputs_for_explore (ui : & MainWindow , state : & SharedState , paths : Vec < PathBuf >)
  ```

### `src/gui/manage_ctrl.rs` (Role: tui, Lines: 388)
- **Responsibility**: Core tui logic in src/gui/manage_ctrl.rs
- **Imports**: use std :: path :: Path , use std :: sync :: Arc , use slint :: { ComponentHandle , ModelRc , VecModel } , use crate :: bundle :: { create_bundle , delete_bundle_archive , delete_source_media_files , format_size , get_bundled_items_with_existing_sources , read_bundle_manifest , CreateBundleOptions , } , use crate :: commands , use crate :: db :: Database , use crate :: format :: format_timestamp , use crate :: gui :: progress :: push_bundle_status , use crate :: gui :: state :: { pick_media_dialog , SharedState } , use crate :: reports , use crate :: ui_types :: { BundleRow , MainWindow , ReportRow } 
- **Public Functions & Signatures**:
  ```rust
  fn refresh_bundles (ui : & MainWindow , state : & SharedState)
  fn create_bundle_dialog (ui : & MainWindow , state : & SharedState)
  fn clean_bundle_source (ui : & MainWindow , state : & SharedState , idx : i32)
  fn delete_bundle (ui : & MainWindow , state : & SharedState , idx : i32)
  fn prune_bundles (ui : & MainWindow , state : & SharedState)
  fn refresh_reports (ui : & MainWindow , state : & SharedState)
  fn filter_reports (ui : & MainWindow , state : & SharedState , query : String)
  fn select_report (ui : & MainWindow , state : & SharedState , idx : i32)
  fn delete_selected_report (ui : & MainWindow , state : & SharedState)
  fn clear_all_reports (ui : & MainWindow , state : & SharedState)
  ```

### `src/gui/mine_prep.rs` (Role: tui, Lines: 276)
- **Responsibility**: Core tui logic in src/gui/mine_prep.rs
- **Imports**: use std :: path :: PathBuf , use std :: sync :: { Arc , Mutex } , use slint :: Weak , use tokio :: sync :: oneshot , use crate :: config :: AppConfig , use crate :: db :: Database , use crate :: dict :: DictionaryService , use crate :: gui :: progress :: { file_list_summary , plural , ProgressTarget , StepTracker } , use crate :: gui :: state :: SharedState , use crate :: miner :: MiningEngine , use crate :: nlp :: JapaneseTokenizer , use crate :: preparation :: { open_batch_with_hooks , ReviewHooks , ReviewPromptInfo } , use crate :: session :: controller :: SessionController , use crate :: ui_types :: MainWindow 
- **Public Functions & Signatures**:
  ```rust
  async fn prepare_mining_session (paths : & [PathBuf] , cfg : & AppConfig , http : & Arc < reqwest :: Client > , weak : & Weak < MainWindow > , state : & SharedState ,) -> anyhow :: Result < (Arc < JapaneseTokenizer > , SessionController) >
  ```

### `src/gui/mining_ctrl.rs` (Role: tui, Lines: 396)
- **Responsibility**: Core tui logic in src/gui/mining_ctrl.rs
- **Imports**: use std :: sync :: Arc , use slint :: { ComponentHandle , Image , ModelRc , VecModel } , use crate :: db :: Database , use crate :: domain :: DraftEditableFields , use crate :: format :: format_timestamp , use crate :: gui :: mining_media :: { apply_wave_bounds , finish_advance , prepare_card_media , run_session_transition , SessionOp , } , use crate :: gui :: state :: { build_pitch_morae , load_rgba_image , rgba_to_slint_image , split_sentence_highlight , SharedState , VIEW_MINE , } , use crate :: session :: controller :: { ActiveCardView , AdvanceState } , use crate :: ui_types :: { DictOption , MainWindow } 
- **Public Functions & Signatures**:
  ```rust
  fn load_active_card (ui : & MainWindow , state : & SharedState)
  fn trigger_mine (ui : & MainWindow , state : & SharedState)
  fn commit_mine_with_sense (ui : & MainWindow , state : & SharedState , idx : Option < i32 >)
  fn trigger_known (ui : & MainWindow , state : & SharedState)
  fn trigger_ignore (ui : & MainWindow , state : & SharedState)
  fn trigger_skip (ui : & MainWindow , state : & SharedState)
  fn trigger_undo (ui : & MainWindow , state : & SharedState)
  fn trigger_report (ui : & MainWindow , state : & SharedState)
  fn open_edit_modal (ui : & MainWindow , state : & SharedState)
  fn save_edit_modal (ui : & MainWindow , state : & SharedState)
  fn cycle_example (ui : & MainWindow , state : & SharedState , forward : bool)
  fn select_dict_candidate (ui : & MainWindow , state : & SharedState , idx : i32)
  ```

### `src/gui/mining_media.rs` (Role: tui, Lines: 368)
- **Responsibility**: Core tui logic in src/gui/mining_media.rs
- **Imports**: use std :: path :: PathBuf , use std :: sync :: Arc , use slint :: { ComponentHandle , Image , ModelRc , VecModel } , use crate :: ai :: grammar :: { explain_grammar , GrammarExplanationOutcome , GrammarRequest } , use crate :: db :: Database , use crate :: domain :: AudioBoundaries , use crate :: format :: format_ms_precise , use crate :: gui :: state :: { SharedState , VIEW_MINE } , use crate :: media :: { compute_waveform_peaks , DEFAULT_WAVEFORM_BUCKETS } , use crate :: session :: controller :: { ActiveCardView , AdvanceState , SessionController } , use crate :: session :: controller_media :: ensure_preview_media , use crate :: ui_types :: MainWindow 
- **Types & Enums**:
  ```rust
  pub enum SessionOp
  ```
- **Public Functions & Signatures**:
  ```rust
  async fn prepare_card_media (view : & ActiveCardView , cfg : & crate :: config :: AppConfig , http : & Arc < reqwest :: Client > ,) -> (Option < PathBuf > , Option < PathBuf > , Vec < f32 > , (u64 , u64))
  fn apply_wave_bounds (ui : & MainWindow , bounds : & AudioBoundaries , peaks : & [f32] , range : (u64 , u64) ,)
  fn toggle_grammar (ui : & MainWindow , state : & SharedState , force_refresh : bool)
  fn wave_toggle_play (ui : & MainWindow , state : & SharedState)
  fn wave_set_bound (ui : & MainWindow , state : & SharedState , is_start : bool , frac : f32)
  fn wave_reset (ui : & MainWindow , state : & SharedState)
  fn run_session_transition (ui : & MainWindow , state : & SharedState , op : SessionOp)
  fn finish_advance (ui : & MainWindow , state : & SharedState , adv : AdvanceState)
  fn start_single_word_session (ui : & MainWindow , state : & SharedState , candidates : Vec < crate :: miner :: CandidateSentence > ,)
  ```

### `src/gui/nadeshiko_ctrl.rs` (Role: tui, Lines: 334)
- **Responsibility**: Core tui logic in src/gui/nadeshiko_ctrl.rs
- **Imports**: use std :: collections :: HashSet , use std :: sync :: Arc , use slint :: { ComponentHandle , ModelRc , VecModel } , use crate :: db :: Database , use crate :: gui :: mining_ctrl , use crate :: gui :: state :: SharedState , use crate :: providers :: nadeshiko :: media :: fetch_and_normalize_audio , use crate :: providers :: nadeshiko :: rank :: { analyze_and_rank_examples , RankContext } , use crate :: providers :: nadeshiko :: NadeshikoProvider , use crate :: providers :: { SearchRequest , SentenceProvider } , use crate :: ui_types :: { MainWindow , OnlineRow } 
- **Public Functions & Signatures**:
  ```rust
  fn open_drawer (ui : & MainWindow , state : & SharedState)
  fn close_drawer (ui : & MainWindow , state : & SharedState)
  fn cycle_filter (ui : & MainWindow , state : & SharedState)
  fn load_more (ui : & MainWindow , state : & SharedState)
  fn preview_row (ui : & MainWindow , state : & SharedState , idx : i32)
  fn select_row (ui : & MainWindow , state : & SharedState , idx : i32 , mine_now : bool)
  ```

### `src/gui/progress.rs` (Role: tui, Lines: 247)
- **Responsibility**: Core tui logic in src/gui/progress.rs
- **Imports**: use std :: path :: PathBuf , use slint :: { ModelRc , VecModel , Weak } , use crate :: ui_types :: { MainWindow , ProgressStep } 
- **Types & Enums**:
  ```rust
  pub enum StepState
  pub enum ProgressTarget
  pub struct StepTracker
  ```
- **Public Functions & Signatures**:
  ```rust
  fn new (weak : Weak < MainWindow > , target : ProgressTarget , title : impl Into < String > , labels : & [& str] ,) -> Self
  fn activate (& mut self , idx : usize , detail : impl Into < String >)
  fn update_detail (& mut self , idx : usize , detail : impl Into < String >)
  fn update_step_progress (& mut self , idx : usize , detail : impl Into < String > , progress : f32)
  fn done (& mut self , idx : usize , detail : impl Into < String >)
  fn fail (& mut self , idx : usize , detail : impl Into < String >)
  fn step_label (& self) -> String
  fn push (& self)
  fn set_mine_card_loading (ui : & MainWindow , title : & str , detail : & str)
  fn push_mine_card_progress (weak : & Weak < MainWindow > , detail : impl Into < String > , progress : f32)
  fn push_home_status (weak : & Weak < MainWindow > , text : impl Into < String > , progress : f32)
  fn push_bundle_status (weak : & Weak < MainWindow > , text : impl Into < String >)
  fn push_nadeshiko_status (weak : & Weak < MainWindow > , text : impl Into < String >)
  fn push_grammar_status (weak : & Weak < MainWindow > , text : impl Into < String >)
  fn file_list_summary (paths : & [PathBuf]) -> String
  fn plural (count : usize , word : & str) -> String
  ```

### `src/gui/queue_build.rs` (Role: tui, Lines: 259)
- **Responsibility**: Core tui logic in src/gui/queue_build.rs
- **Imports**: use std :: collections :: HashSet , use slint :: { ModelRc , VecModel } , use crate :: format :: format_timestamp , use crate :: gui :: queue_ctrl :: { visible_words , GuiQueueLine , GuiQueueWord } , use crate :: gui :: state :: { QueueState , SharedState } , use crate :: nlp :: JapaneseTokenizer , use crate :: srt :: SubtitleSentence , use crate :: ui_types :: { MainWindow , QueueEntryRow , QueueLineRow , QueueWordChip } 
- **Public Functions & Signatures**:
  ```rust
  fn compute_offset_label (s : & SubtitleSentence , ts_ms : u64) -> String
  fn rebuild_lines_locked (q : & mut QueueState , tok : Option < & JapaneseTokenizer > , known : & HashSet < String > , ignored : & HashSet < String > ,)
  fn sync_ui (ui : & MainWindow , state : & SharedState)
  ```

### `src/gui/queue_ctrl.rs` (Role: tui, Lines: 362)
- **Responsibility**: Core tui logic in src/gui/queue_ctrl.rs
- **Imports**: use std :: collections :: HashSet , use std :: sync :: Arc , use slint :: ComponentHandle , use super :: state :: QueueState , use crate :: commands , use crate :: db :: Database , use crate :: gui :: mining_media :: start_single_word_session , use crate :: gui :: progress :: { plural , ProgressTarget , StepTracker } , use crate :: gui :: queue_build :: { rebuild_lines_locked , sync_ui } , use crate :: gui :: state :: { SharedState , VIEW_QUEUE } , use crate :: miner :: { context , BuildCandidateParams , MiningEngine } , use crate :: nlp :: JapaneseTokenizer , use crate :: queue :: { self , QueueEntry } , use crate :: srt , use crate :: ui_types :: MainWindow 
- **Types & Enums**:
  ```rust
  pub struct GuiQueueWord
  pub struct GuiQueueLine
  ```
- **Public Functions & Signatures**:
  ```rust
  fn refresh_queue (ui : & MainWindow , state : & SharedState)
  fn select_entry (ui : & MainWindow , state : & SharedState , idx : i32)
  fn window_changed (ui : & MainWindow , state : & SharedState , secs : f32)
  fn remove_entry (ui : & MainWindow , state : & SharedState , idx : i32)
  fn select_line (ui : & MainWindow , state : & SharedState , idx : i32)
  fn select_word (ui : & MainWindow , state : & SharedState , idx : i32)
  fn toggle_all_tokens (ui : & MainWindow , state : & SharedState)
  fn preview_line (ui : & MainWindow , state : & SharedState , idx : i32)
  fn mine_selected_word (ui : & MainWindow , state : & SharedState)
  fn visible_words (line : & GuiQueueLine , show_all : bool) -> Vec < & GuiQueueWord >
  ```

### `src/gui/settings_ctrl.rs` (Role: tui, Lines: 282)
- **Responsibility**: Core tui logic in src/gui/settings_ctrl.rs
- **Imports**: use std :: sync :: Arc , use slint :: { ComponentHandle , ModelRc , VecModel } , use crate :: config :: { AppConfig , BundleStorageStrategy } , use crate :: db :: Database , use crate :: doctor , use crate :: gui :: state :: SharedState , use crate :: ui_types :: { DoctorRow , MainWindow , VocabRow } 
- **Public Functions & Signatures**:
  ```rust
  fn refresh_vocab (ui : & MainWindow , state : & SharedState , mode : i32)
  fn filter_vocab (ui : & MainWindow , state : & SharedState , query : String)
  fn remove_vocab_word (ui : & MainWindow , state : & SharedState , word : String)
  fn load_settings_into_ui (ui : & MainWindow , state : & SharedState)
  fn save_settings_from_ui (ui : & MainWindow , state : & SharedState)
  fn reset_settings (ui : & MainWindow , state : & SharedState)
  fn run_doctor_ui (ui : & MainWindow , state : & SharedState)
  ```

### `src/gui/state.rs` (Role: tui, Lines: 289)
- **Responsibility**: Core tui logic in src/gui/state.rs
- **Imports**: use std :: collections :: HashMap , use std :: path :: { Path , PathBuf } , use std :: sync :: { Arc , Mutex } , use slint :: { Image , Rgba8Pixel , SharedPixelBuffer } , use super :: audio :: AudioPlayer , use crate :: config :: AppConfig , use crate :: dict :: pitch :: split_morae , use crate :: domain :: { ExampleIdentity , SentenceExample } , use crate :: nlp :: JapaneseTokenizer , use crate :: providers :: nadeshiko :: rank :: OnlineFilter , use crate :: queue :: QueueEntry , use crate :: reports :: ReportEntry , use crate :: session :: controller :: SessionController , use crate :: srt :: SubtitleSentence , use crate :: ui_types :: PitchMora 
- **Types & Enums**:
  ```rust
  pub enum LaunchMode
  pub struct NadeshikoState
  pub struct ExploreState
  pub struct QueueState
  pub struct GuiState
  ```
- **Public Functions & Signatures**:
  ```rust
  fn new (runtime : tokio :: runtime :: Handle , cfg : AppConfig) -> Self
  fn release_heavy_state (& mut self)
  fn load_rgba_image (path : & Path) -> Option < (Vec < u8 > , u32 , u32) >
  fn rgba_to_slint_image (raw : (Vec < u8 > , u32 , u32)) -> Image
  fn split_sentence_highlight (text : & str , surface : & str , lemma : & str ,) -> (String , String , String)
  fn build_pitch_morae (reading : & str , pitch_str : & str) -> (String , Vec < PitchMora >)
  fn pick_media_dialog () -> Vec < PathBuf >
  ```

### `src/gui.rs` (Role: tui, Lines: 81)
- **Responsibility**: Core tui logic in src/gui.rs
- **Imports**: use anyhow :: Result , use slint :: ComponentHandle , use std :: sync :: { Arc , Mutex } , use crate :: config :: AppConfig , use crate :: ui_types :: MainWindow , pub use state :: LaunchMode , use state :: { GuiState , SharedState , VIEW_BUNDLES , VIEW_EXPLORE , VIEW_HOME , VIEW_MINE , VIEW_QUEUE , VIEW_REPORTS , VIEW_SETTINGS , VIEW_VOCAB , } 
- **Public Functions & Signatures**:
  ```rust
  fn run_gui (mode : LaunchMode , runtime : tokio :: runtime :: Handle) -> Result < () >
  ```

### `src/main.rs` (Role: general, Lines: 46)
- **Responsibility**: Core general logic in src/main.rs
- **Imports**: use anyhow :: Result 

### `src/media/cache.rs` (Role: general, Lines: 151)
- **Responsibility**: Core general logic in src/media/cache.rs
- **Imports**: use anyhow :: Result , use std :: collections :: { HashMap , HashSet } , use std :: path :: { Path , PathBuf } , use std :: time :: SystemTime 
- **Public Functions & Signatures**:
  ```rust
  fn expected_preview_duration_ms (start_ms : u64 , end_ms : u64) -> u64
  fn preview_needs_refresh (audio_path : & Path , start_ms : u64 , end_ms : u64) -> bool
  fn ogg_opus_duration_ms (path : & Path) -> Option < u64 >
  fn clean_old_media (media_dir : & Path , max_cards : usize , protected_paths : & HashSet < PathBuf > ,) -> Result < usize >
  ```

### `src/media/tests.rs` (Role: general, Lines: 160)
- **Responsibility**: Core general logic in src/media/tests.rs
- **Imports**: use super :: * , use std :: collections :: HashSet , use std :: fs :: File 

### `src/media/title.rs` (Role: general, Lines: 81)
- **Responsibility**: Core general logic in src/media/title.rs
- **Imports**: use regex :: Regex , use std :: path :: Path , use std :: sync :: LazyLock , use super :: MediaExtractor 
- **Public Functions & Signatures**:
  ```rust
  fn extract_clean_show_context (video_path : & Path) -> String
  ```

### `src/media/trim.rs` (Role: general, Lines: 233)
- **Responsibility**: Core general logic in src/media/trim.rs
- **Imports**: use anyhow :: { bail , Context , Result } , use std :: path :: Path , use std :: process :: { Command , Stdio } , use super :: cache 
- **Public Functions & Signatures**:
  ```rust
  fn inspect_media_duration_ms (path : & Path) -> Option < u64 >
  fn extract_audio_exact (source_path : & Path , start_ms : u64 , end_ms : u64 , output_path : & Path ,) -> Result < () >
  fn normalize_audio_to_opus (input_path : & Path , output_path : & Path) -> Result < () >
  fn is_jpeg_bytes (bytes : & [u8]) -> bool
  fn normalize_image_to_jpeg (input_path : & Path , output_path : & Path) -> Result < () >
  fn clean_abandoned_temp_media (media_dir : & Path , max_age_secs : u64) -> usize
  ```

### `src/media/waveform.rs` (Role: general, Lines: 107)
- **Responsibility**: Core general logic in src/media/waveform.rs
- **Imports**: use std :: path :: Path , use std :: process :: { Command , Stdio } 
- **Public Functions & Signatures**:
  ```rust
  fn bucket_pcm_peaks (pcm_bytes : & [u8] , buckets : usize) -> Vec < f32 >
  fn compute_waveform_peaks (source_path : & Path , start_ms : u64 , end_ms : u64 , buckets : usize ,) -> Vec < f32 >
  ```

### `src/media.rs` (Role: general, Lines: 156)
- **Responsibility**: Core general logic in src/media.rs
- **Imports**: use anyhow :: { Context , Result } , use std :: path :: Path , use std :: process :: { Command , Stdio } , pub use title :: extract_clean_show_context , pub use trim :: { clean_abandoned_temp_media , extract_audio_exact , inspect_media_duration_ms , normalize_audio_to_opus , normalize_image_to_jpeg , } , pub use waveform :: { compute_waveform_peaks , DEFAULT_WAVEFORM_BUCKETS } 
- **Types & Enums**:
  ```rust
  pub struct MediaExtractor
  ```
- **Public Functions & Signatures**:
  ```rust
  fn media_source_stem (video_path : & Path) -> String
  fn card_media_stem (target_word : & str , video_path : & Path , start_ms : u64 , index : usize ,) -> String
  fn extract_screenshot_with_index (video_path : & Path , timestamp_ms : u64 , sentence_index : Option < usize > , output_path : & Path ,) -> Result < () >
  fn extract_screenshot (video_path : & Path , timestamp_ms : u64 , output_path : & Path ,) -> Result < () >
  fn clean_old_media (media_dir : & Path , max_cards : usize , protected_paths : & std :: collections :: HashSet < std :: path :: PathBuf > ,) -> Result < usize >
  ```

### `src/miner/alternatives.rs` (Role: general, Lines: 117)
- **Responsibility**: Core general logic in src/miner/alternatives.rs
- **Imports**: use std :: cmp :: Ordering , use std :: collections :: HashMap , use super :: { is_better_candidate , CandidateSentence } , use crate :: domain :: CandidateGroup 
- **Public Functions & Signatures**:
  ```rust
  fn normalize_sentence_key (text : & str) -> String
  ```

### `src/miner/alternatives_tests.rs` (Role: general, Lines: 86)
- **Responsibility**: Core general logic in src/miner/alternatives_tests.rs
- **Imports**: use std :: collections :: HashSet , use std :: path :: PathBuf , use super :: * , use crate :: nlp :: JapaneseTokenizer , use crate :: srt :: SubtitleSentence 

### `src/miner/bucket_tests.rs` (Role: general, Lines: 149)
- **Responsibility**: Core general logic in src/miner/bucket_tests.rs
- **Imports**: use super :: * , use crate :: srt :: SubtitleSentence 

### `src/miner/context.rs` (Role: general, Lines: 59)
- **Responsibility**: Core general logic in src/miner/context.rs
- **Imports**: use crate :: srt :: SubtitleSentence 
- **Public Functions & Signatures**:
  ```rust
  fn extract_dialogue_context (sentences : & [SubtitleSentence] , target_idx : usize , max_lines_before : usize , max_lines_after : usize , max_gap_ms : u64 ,) -> (Vec < String > , Vec < String >)
  ```

### `src/miner/quality/tests.rs` (Role: general, Lines: 308)
- **Responsibility**: Core general logic in src/miner/quality/tests.rs
- **Imports**: use super :: * , use crate :: nlp :: TokenInfo 

### `src/miner/quality.rs` (Role: general, Lines: 258)
- **Responsibility**: Core general logic in src/miner/quality.rs
- **Imports**: use crate :: nlp :: TokenInfo 
- **Types & Enums**:
  ```rust
  pub struct QualityScorer
  ```
- **Public Functions & Signatures**:
  ```rust
  fn score (text : & str , target_word : & str , tokens : & [TokenInfo]) -> f32
  ```

### `src/miner/tests.rs` (Role: general, Lines: 253)
- **Responsibility**: Core general logic in src/miner/tests.rs
- **Imports**: use super :: * , use crate :: srt :: SubtitleSentence 

### `src/miner/tokens.rs` (Role: general, Lines: 106)
- **Responsibility**: Core general logic in src/miner/tokens.rs
- **Imports**: use std :: collections :: { HashMap , HashSet } , use super :: { content_lemmas , CandidateSentence } 

### `src/miner.rs` (Role: general, Lines: 344)
- **Responsibility**: Core general logic in src/miner.rs
- **Imports**: pub use self :: alternatives :: normalize_sentence_key , use self :: alternatives :: { insert_alternative_candidate , sort_candidate_groups } , use self :: tokens :: { classify_tokens , is_better_candidate } , # [cfg (test)] use self :: tokens :: { insert_best_candidate , sort_candidates } , use self :: context :: { extract_dialogue_context , DEFAULT_MAX_CONTEXT_LINES , DEFAULT_MAX_DIALOGUE_GAP_MS , } , use self :: quality :: QualityScorer , # [cfg (test)] use crate :: nlp :: JapaneseTokenizer , use crate :: srt :: SubtitleSentence , use std :: collections :: HashSet 
- **Types & Enums**:
  ```rust
  pub struct CandidateBuckets
  pub struct CandidateSentence
  pub struct MiningEngine
  pub struct BuildCandidateParams
  ```
- **Public Functions & Signatures**:
  ```rust
  fn content_lemmas < 'a > (tokens : & 'a [crate :: nlp :: TokenInfo] , ignored : & 'a HashSet < String > ,) -> impl Iterator < Item = & 'a crate :: nlp :: TokenInfo >
  fn new (tokenizer : JapaneseTokenizer) -> Self
  fn find_candidates (& self , sentences : & [SubtitleSentence] , known_words : & HashSet < String > , ignored_words : & HashSet < String > ,) -> Vec < CandidateSentence >
  fn find_candidate_buckets (& self , sentences : & [SubtitleSentence] , known_words : & HashSet < String > , ignored_words : & HashSet < String > ,) -> CandidateBuckets
  fn find_candidate_groups_from_tokens (sentences : & [SubtitleSentence] , tokenized : & [Vec < crate :: nlp :: TokenInfo >] , known_words : & HashSet < String > , ignored_words : & HashSet < String > , max_alternatives : usize ,) -> (Vec < crate :: domain :: CandidateGroup > , Vec < crate :: domain :: CandidateGroup > ,)
  fn find_candidate_buckets_from_tokens (sentences : & [SubtitleSentence] , tokenized : & [Vec < crate :: nlp :: TokenInfo >] , known_words : & HashSet < String > , ignored_words : & HashSet < String > ,) -> CandidateBuckets
  fn build_candidate (p : BuildCandidateParams < '_ >) -> CandidateSentence
  ```

### `src/nlp/dictionary.rs` (Role: general, Lines: 66)
- **Responsibility**: Core general logic in src/nlp/dictionary.rs
- **Imports**: use anyhow :: { bail , Context , Result } , use std :: fs :: File , use std :: path :: Path 
- **Public Functions & Signatures**:
  ```rust
  fn ensure_system_dict (dict_path : & Path) -> Result < () >
  ```

### `src/nlp/filters.rs` (Role: general, Lines: 78)
- **Responsibility**: Core general logic in src/nlp/filters.rs
- **Public Functions & Signatures**:
  ```rust
  fn is_non_content_pos (pos_category : & str , pos_sub : & str) -> bool
  fn is_content_pos (pos_category : & str) -> bool
  fn is_predicate_suffix (is_content_word : bool , surface : & str) -> bool
  fn is_predicate_lemma (dict_form : & str) -> bool
  ```

### `src/nlp/normalizer/assets.rs` (Role: general, Lines: 147)
- **Responsibility**: Core general logic in src/nlp/normalizer/assets.rs
- **Imports**: use anyhow :: { bail , Context , Result } , use flate2 :: read :: GzDecoder , use std :: path :: { Path , PathBuf } , use tar :: Archive 
- **Types & Enums**:
  ```rust
  pub struct NormalizerPaths
  ```
- **Public Functions & Signatures**:
  ```rust
  fn normalizer_dir () -> PathBuf
  fn ensure_normalizer_assets () -> Result < NormalizerPaths >
  ```

### `src/nlp/normalizer/guard.rs` (Role: general, Lines: 138)
- **Responsibility**: Core general logic in src/nlp/normalizer/guard.rs
- **Imports**: use std :: collections :: HashSet 
- **Public Functions & Signatures**:
  ```rust
  fn is_safe_rewrite (raw : & str , candidate : & str) -> bool
  fn sanitize_rewrite (raw : & str , candidate : String) -> String
  ```

### `src/nlp/normalizer/keys.rs` (Role: general, Lines: 109)
- **Responsibility**: Core general logic in src/nlp/normalizer/keys.rs

### `src/nlp/normalizer.rs` (Role: general, Lines: 391)
- **Responsibility**: Core general logic in src/nlp/normalizer.rs
- **Imports**: use anyhow :: { Context , Result } , use indicatif :: { ProgressBar , ProgressStyle } , use keys :: { DEC_PAST_NAMES , DEC_PRESENT_NAMES , ENC_PAST_NAMES , ENC_PRESENT_NAMES , NUM_DECODER_LAYERS , } , use ort :: session :: builder :: GraphOptimizationLevel , use ort :: session :: { Session , SessionInputValue } , use ort :: value :: { DynValue , Tensor } , use std :: borrow :: Cow , use std :: collections :: { HashMap , HashSet } , use std :: sync :: { Arc , Mutex , OnceLock } , use std :: time :: { Duration , Instant } , use tokenizers :: Tokenizer , pub use assets :: NORMALIZER_VERSION 
- **Types & Enums**:
  ```rust
  pub struct AnimeNormalizer
  ```
- **Public Functions & Signatures**:
  ```rust
  fn shared_normalizer () -> Option < Arc < AnimeNormalizer > >
  fn load_or_download () -> Result < Self >
  fn pre_normalize_batch (& self , lines : & [& str])
  fn preload_cache (& self , entries : HashMap < String , String >)
  fn drain_pending (& self) -> Vec < (String , String) >
  fn normalize (& self , raw : & str) -> Result < String >
  ```

### `src/nlp/tests.rs` (Role: general, Lines: 123)
- **Responsibility**: Core general logic in src/nlp/tests.rs
- **Imports**: use super :: JapaneseTokenizer 

### `src/nlp/user_dict/anilist.rs` (Role: general, Lines: 265)
- **Responsibility**: Core general logic in src/nlp/user_dict/anilist.rs
- **Imports**: use anyhow :: Result , use serde :: Deserialize , use std :: collections :: HashSet , use super :: romaji :: { hira_to_kata , is_all_kana , romaji_to_kata } 
- **Types & Enums**:
  ```rust
  pub struct NameEntry
  pub struct MediaNode
  pub struct MediaTitle
  pub struct CharacterConnection
  pub struct CharacterEdge
  pub struct CharacterNode
  pub struct CharacterName
  ```
- **Public Functions & Signatures**:
  ```rust
  fn extract_name_entries (media : & MediaNode) -> Vec < NameEntry >
  async fn fetch_anime_characters (client : & reqwest :: Client , show_query : & str ,) -> Result < Option < MediaNode > >
  ```

### `src/nlp/user_dict/builder.rs` (Role: tui, Lines: 94)
- **Responsibility**: Core tui logic in src/nlp/user_dict/builder.rs
- **Imports**: use anyhow :: { Context , Result } , use std :: fs :: File , use std :: path :: Path , use sudachi :: dic :: build :: DictBuilder , use sudachi :: dic :: dictionary :: JapaneseDictionary , use super :: anilist :: NameEntry 
- **Public Functions & Signatures**:
  ```rust
  fn format_user_dict_csv (entries : & [NameEntry] , given_ids : (i16 , i16) , surname_ids : (i16 , i16) ,) -> String
  fn compile_user_dict (sys_dict : JapaneseDictionary , entries : & [NameEntry] , out_path : & Path ,) -> Result < () >
  ```

### `src/nlp/user_dict/romaji.rs` (Role: general, Lines: 166)
- **Responsibility**: Core general logic in src/nlp/user_dict/romaji.rs
- **Public Functions & Signatures**:
  ```rust
  fn romaji_to_kata (input : & str) -> Option < String >
  fn hira_to_kata (s : & str) -> String
  fn is_all_kana (s : & str) -> bool
  ```

### `src/nlp/user_dict/tests.rs` (Role: general, Lines: 123)
- **Responsibility**: Core general logic in src/nlp/user_dict/tests.rs
- **Imports**: use std :: path :: Path , use super :: anilist :: { extract_name_entries , MediaNode , NameEntry } , use super :: builder :: { compile_user_dict , format_user_dict_csv } , use super :: romaji :: romaji_to_kata , use super :: { extract_show_query , show_dict_cache_path } , use crate :: nlp :: JapaneseTokenizer 

### `src/nlp/user_dict.rs` (Role: general, Lines: 108)
- **Responsibility**: Core general logic in src/nlp/user_dict.rs
- **Imports**: use anyhow :: Result , use std :: path :: { Path , PathBuf } , use crate :: media :: title :: extract_clean_show_context 
- **Types & Enums**:
  ```rust
  pub struct ShowUserDict
  ```
- **Public Functions & Signatures**:
  ```rust
  fn extract_show_query (video_path : & Path) -> Option < String >
  fn show_dict_cache_path (sudachi_dir : & Path , show_query : & str) -> PathBuf
  async fn ensure_show_user_dict (client : & reqwest :: Client , show_query : & str ,) -> Result < Option < ShowUserDict > >
  ```

### `src/nlp.rs` (Role: general, Lines: 358)
- **Responsibility**: Core general logic in src/nlp.rs
- **Imports**: pub use filters :: { is_predicate_lemma , is_predicate_suffix } , use anyhow :: Result , use filters :: { is_content_pos , is_non_content_pos } , use std :: path :: { Path , PathBuf } , use sudachi :: analysis :: stateless_tokenizer :: StatelessTokenizer , use sudachi :: analysis :: { Mode , Tokenize } , use sudachi :: config :: ConfigBuilder , use sudachi :: dic :: dictionary :: JapaneseDictionary 
- **Types & Enums**:
  ```rust
  pub struct TokenInfo
  pub struct JapaneseTokenizer
  ```
- **Public Functions & Signatures**:
  ```rust
  fn find_surface_for_lemma (tokens : & [TokenInfo] , lemma : & str) -> Option < String >
  fn kata_to_hira (s : & str) -> String
  fn new () -> Result < Self >
  fn for_cues (cues : & [crate :: srt :: SubtitleSentence] , user_dict : Option < & Path > ,) -> Result < Self >
  fn new_for_show (user_dict : Option < & Path >) -> Result < Self >
  fn new_without_normalizer () -> Result < Self >
  fn new_without_normalizer_for_show (user_dict : Option < & Path >) -> Result < Self >
  fn preload_normalizer_cache (& self , entries : std :: collections :: HashMap < String , String >)
  fn pre_normalize_lines (& self , lines : & [& str])
  fn drain_pending_normalizations (& self) -> Vec < (String , String) >
  fn tokenize_cue (& self , cue : & crate :: srt :: SubtitleSentence) -> Result < Vec < TokenInfo > >
  fn tokenize (& self , text : & str) -> Result < Vec < TokenInfo > >
  fn tokenize_raw (& self , text : & str) -> Result < Vec < TokenInfo > >
  ```

### `src/preparation/cache.rs` (Role: general, Lines: 134)
- **Responsibility**: Core general logic in src/preparation/cache.rs
- **Imports**: use super :: { season :: Episode , Decision , Provider } , use crate :: srt :: SubtitleSentence , use anyhow :: { ensure , Context , Result } , use serde :: { Deserialize , Serialize } , use std :: fs :: { self , File } , use std :: path :: { Path , PathBuf } 
- **Public Functions & Signatures**:
  ```rust
  fn load (ep : & Episode , cues : & mut [SubtitleSentence]) -> Result < Self >
  fn count (& self) -> usize
  fn commit (& mut self , (start , batch) : (usize , & mut [SubtitleSentence]) , decisions : Vec < Decision > , provider : Provider ,) -> Result < () >
  ```

### `src/preparation/codex.rs` (Role: general, Lines: 171)
- **Responsibility**: Core general logic in src/preparation/codex.rs
- **Imports**: use anyhow :: { anyhow , ensure , Context , Result } , use serde_json :: { json , Value } , use std :: process :: Stdio , use std :: time :: Duration , use tokio :: io :: { AsyncBufReadExt , AsyncWriteExt , BufReader } , use tokio :: process :: Command , use tokio :: time :: timeout 

### `src/preparation/plan_tests.rs` (Role: general, Lines: 61)
- **Responsibility**: Core general logic in src/preparation/plan_tests.rs
- **Imports**: use super :: * , use crate :: srt :: SubtitleSentence , use serde_json :: json 

### `src/preparation/progress.rs` (Role: general, Lines: 250)
- **Responsibility**: Core general logic in src/preparation/progress.rs
- **Imports**: use super :: { season :: Episode , Provider } , use console :: style , use indicatif :: { ProgressBar , ProgressStyle } , use std :: io :: IsTerminal , use std :: sync :: Arc , use std :: time :: { Duration , Instant } 
- **Public Functions & Signatures**:
  ```rust
  fn new (ep : & Episode , provider : Provider , total_lines : usize , cached : usize) -> Self
  fn new_with_status (ep : & Episode , provider : Provider , total_lines : usize , cached : usize , on_status : Option < StatusCb > ,) -> Self
  fn begin_batch (& mut self , range : (usize , usize))
  fn finish_batch (& mut self , range : (usize , usize) , done : usize)
  fn log_split (& self , range : (usize , usize) , mid : usize , err : & anyhow :: Error)
  fn finish_ok (& mut self , done_lines : usize)
  fn finish_paused (& mut self)
  ```

### `src/preparation/provider.rs` (Role: general, Lines: 104)
- **Responsibility**: Core general logic in src/preparation/provider.rs
- **Imports**: use super :: { codex , review :: { Decision , Reply } , } , use anyhow :: { ensure , Context , Result } , use serde :: { Deserialize , Serialize } , use std :: { fmt , process :: Stdio , time :: Duration } , use tokio :: { process :: Command , time :: timeout } 
- **Types & Enums**:
  ```rust
  pub enum Provider
  ```

### `src/preparation/provider_prompt.rs` (Role: general, Lines: 15)
- **Responsibility**: Core general logic in src/preparation/provider_prompt.rs
- **Types & Enums**:
  ```rust
  pub struct CodexDisabledInfo
  ```
- **Public Functions & Signatures**:
  ```rust
  fn format_codex_warning (info : & CodexDisabledInfo) -> String
  ```

### `src/preparation/review.rs` (Role: general, Lines: 214)
- **Responsibility**: Core general logic in src/preparation/review.rs
- **Imports**: use crate :: nlp :: { has_japanese_char , JapaneseTokenizer , TokenInfo } , use crate :: srt :: SubtitleSentence , use anyhow :: { ensure , Result } , use serde :: { Deserialize , Serialize } , use serde_json :: json 
- **Public Functions & Signatures**:
  ```rust
  fn validate (& self , id : usize , text : & str) -> Result < () >
  fn resolve (& self , text : & str , tokenizer : & JapaneseTokenizer) -> Result < Vec < TokenInfo > >
  ```

### `src/preparation/runner.rs` (Role: general, Lines: 191)
- **Responsibility**: Core general logic in src/preparation/runner.rs
- **Imports**: use super :: schedule :: { Quota , Schedule } , use super :: { can_split , progress , review , Episode , Progress , Provider , BATCH } , use crate :: { nlp :: JapaneseTokenizer , srt :: SubtitleSentence } , use anyhow :: Result , use futures :: { stream :: FuturesUnordered , StreamExt } , use std :: collections :: VecDeque , use std :: future :: Future 

### `src/preparation/schedule.rs` (Role: general, Lines: 197)
- **Responsibility**: Core general logic in src/preparation/schedule.rs
- **Imports**: use super :: { cache , codex , Provider , BATCH } , use anyhow :: { Context , Result } , use std :: { fs :: File , path :: { Path , PathBuf } , } 
- **Public Functions & Signatures**:
  ```rust
  async fn start (provider : Provider , parallelism : usize) -> Result < Self >
  ```

### `src/preparation/schedule_tests.rs` (Role: general, Lines: 326)
- **Responsibility**: Core general logic in src/preparation/schedule_tests.rs
- **Imports**: use super :: runner :: Runner , use super :: schedule :: { acquire_lock , read_cost , Budget , Quota , Schedule , COST_FILE , INITIAL_COST , RESERVE , } , use super :: { cache , progress , Episode , InvalidBatch , Progress , Provider } , use crate :: nlp :: JapaneseTokenizer , use crate :: srt :: SubtitleSentence , use anyhow :: { anyhow , Result } , use serde_json :: json , use std :: collections :: VecDeque , use std :: path :: Path , use std :: sync :: { atomic :: { AtomicUsize , Ordering } , Arc , Mutex , } , use std :: time :: Duration 

### `src/preparation/season.rs` (Role: general, Lines: 83)
- **Responsibility**: Core general logic in src/preparation/season.rs
- **Imports**: use crate :: { commands , config } , use regex :: Regex , use std :: path :: { Path , PathBuf } , use std :: sync :: LazyLock 
- **Public Functions & Signatures**:
  ```rust
  fn detect (input : & Path) -> Option < Self >
  ```

### `src/preparation/tests.rs` (Role: general, Lines: 336)
- **Responsibility**: Core general logic in src/preparation/tests.rs
- **Imports**: use super :: * , use crate :: nlp :: JapaneseTokenizer , use anyhow :: Result , use serde_json :: json 

### `src/preparation.rs` (Role: general, Lines: 292)
- **Responsibility**: Core general logic in src/preparation.rs
- **Imports**: use cache :: Progress , pub (crate) use progress :: StatusCb , pub (crate) use provider :: Provider , pub (crate) use provider_prompt :: { format_codex_warning , CodexDisabledInfo } , pub (crate) use review :: Decision , use season :: Episode , use crate :: { config , srt :: SubtitleSentence } , use anyhow :: Result , use std :: collections :: BTreeMap , use std :: path :: { Path , PathBuf } , use tokio :: sync :: oneshot 

### `src/providers/nadeshiko/media.rs` (Role: general, Lines: 126)
- **Responsibility**: Core general logic in src/providers/nadeshiko/media.rs
- **Imports**: use std :: path :: { Path , PathBuf } , use std :: time :: Duration , use crate :: media :: { normalize_audio_to_opus , normalize_image_to_jpeg } , use crate :: providers :: { redact_secret , ProviderError } 
- **Public Functions & Signatures**:
  ```rust
  async fn download_bounded_bytes (client : & reqwest :: Client , url : & str , timeout : Duration , max_bytes : usize , secret_to_redact : Option < & str > ,) -> Result < Vec < u8 > , ProviderError >
  async fn fetch_and_normalize_audio (client : & reqwest :: Client , url : & str , dest_opus : & Path , timeout : Duration ,) -> Result < PathBuf , ProviderError >
  async fn fetch_and_normalize_image (client : & reqwest :: Client , url : & str , dest_jpg : & Path , timeout : Duration ,) -> Result < PathBuf , ProviderError >
  ```

### `src/providers/nadeshiko/rank.rs` (Role: general, Lines: 169)
- **Responsibility**: Core general logic in src/providers/nadeshiko/rank.rs
- **Imports**: use std :: cmp :: Ordering , use std :: collections :: HashSet , use crate :: domain :: SentenceExample , use crate :: miner :: normalize_sentence_key , use crate :: miner :: quality :: QualityScorer , use crate :: nlp :: { self , JapaneseTokenizer } 
- **Types & Enums**:
  ```rust
  pub enum OnlineFilter
  pub struct RankContext
  ```
- **Public Functions & Signatures**:
  ```rust
  fn next (self) -> Self
  fn label (self) -> & 'static str
  fn matches (self , ex : & SentenceExample) -> bool
  fn analyze_and_rank_examples (raw : Vec < SentenceExample > , target_word : & str , ctx : & RankContext < '_ > ,) -> Vec < SentenceExample >
  ```

### `src/providers/nadeshiko/tests.rs` (Role: general, Lines: 226)
- **Responsibility**: Core general logic in src/providers/nadeshiko/tests.rs
- **Imports**: use std :: collections :: HashSet , use std :: sync :: atomic :: { AtomicUsize , Ordering } , use std :: sync :: Arc , use tokio :: io :: { AsyncReadExt , AsyncWriteExt } , use tokio :: net :: TcpListener , use super :: rank :: { analyze_and_rank_examples , OnlineFilter , RankContext } , use super :: * , use crate :: config :: NadeshikoSettings , use crate :: db :: Database , use crate :: nlp :: JapaneseTokenizer 

### `src/providers/nadeshiko/types.rs` (Role: general, Lines: 218)
- **Responsibility**: Core general logic in src/providers/nadeshiko/types.rs
- **Imports**: use serde :: { Deserialize , Serialize } , use std :: collections :: HashMap , use crate :: domain :: { ExampleIdentity , SentenceExample , SentenceSource } 
- **Types & Enums**:
  ```rust
  pub struct NadeshikoSearchBody
  pub struct NadeshikoQuery
  pub struct NadeshikoSearchResponse
  pub struct NadeshikoContextResponse
  pub struct NadeshikoIncludes
  pub struct NadeshikoPagination
  pub struct NadeshikoSegment
  pub struct NadeshikoTextJa
  pub struct NadeshikoTextEn
  pub struct NadeshikoUrls
  pub struct NadeshikoMedia
  pub struct NadeshikoErrorBody
  ```
- **Public Functions & Signatures**:
  ```rust
  fn display_title (& self) -> Option < String >
  fn normalize_segment (seg : & NadeshikoSegment , target_word : & str , media_map : Option < & HashMap < String , NadeshikoMedia > > , from_stale_cache : bool ,) -> Option < SentenceExample >
  ```

### `src/providers/nadeshiko.rs` (Role: general, Lines: 311)
- **Responsibility**: Core general logic in src/providers/nadeshiko.rs
- **Imports**: use std :: future :: Future , use std :: pin :: Pin , use std :: time :: Duration , use crate :: config :: NadeshikoSettings , use crate :: db :: Database , use super :: { redact_secret , ProviderError , SearchPage , SearchRequest , SegmentContext , SentenceProvider , } , use types :: { normalize_segment , NadeshikoContextResponse , NadeshikoErrorBody , NadeshikoQuery , NadeshikoSearchBody , NadeshikoSearchResponse , } 
- **Types & Enums**:
  ```rust
  pub struct NadeshikoProvider
  ```
- **Public Functions & Signatures**:
  ```rust
  fn from_settings (client : reqwest :: Client , settings : & NadeshikoSettings , db : Option < Database > ,) -> Self
  fn cache_key (req : & SearchRequest) -> String
  ```

### `src/providers.rs` (Role: general, Lines: 104)
- **Responsibility**: Core general logic in src/providers.rs
- **Imports**: use std :: fmt , use std :: future :: Future , use std :: pin :: Pin , use crate :: domain :: SentenceExample 
- **Types & Enums**:
  ```rust
  pub struct SearchPage
  pub struct SearchRequest
  pub enum ProviderError
  pub struct SegmentContext
  ```
- **Public Functions & Signatures**:
  ```rust
  fn redact_secret (text : & str , secret : Option < & str >) -> String
  ```

### `src/queue/tests.rs` (Role: general, Lines: 84)
- **Responsibility**: Core general logic in src/queue/tests.rs
- **Imports**: use super :: * , use std :: fs 

### `src/queue.rs` (Role: general, Lines: 104)
- **Responsibility**: Core general logic in src/queue.rs
- **Imports**: use anyhow :: Result , use serde :: { Deserialize , Serialize } , use std :: path :: { Path , PathBuf } 
- **Types & Enums**:
  ```rust
  pub struct QueueEntry
  ```
- **Public Functions & Signatures**:
  ```rust
  fn queue_file_path () -> PathBuf
  fn read_queue (path : & Path) -> Result < Vec < QueueEntry > >
  fn append_entry (path : & Path , entry : & QueueEntry) -> Result < () >
  fn companion_path () -> PathBuf
  fn ensure_mpv_companion_script_installed () -> Result < () >
  fn remove_entries (path : & Path , indices_to_remove : & [usize]) -> Result < () >
  ```

### `src/reports/tests.rs` (Role: general, Lines: 155)
- **Responsibility**: Core general logic in src/reports/tests.rs
- **Imports**: use super :: * , use crate :: srt :: SubtitleSentence 

### `src/reports.rs` (Role: general, Lines: 256)
- **Responsibility**: Core general logic in src/reports.rs
- **Imports**: use anyhow :: Result , use chrono :: Utc , use serde :: { Deserialize , Serialize } , use std :: fs :: { File , OpenOptions } , use std :: io :: { BufRead , BufReader , Write } , use std :: path :: { Path , PathBuf } , use crate :: dict :: LookupResult , # [cfg (test)] use crate :: miner :: CandidateSentence , use crate :: preparation :: Decision 
- **Types & Enums**:
  ```rust
  pub struct ReportEntry
  pub struct ReportAiMeta
  ```
- **Public Functions & Signatures**:
  ```rust
  fn from_card (cand : & CandidateSentence , dict_info : & LookupResult , meta : ReportAiMeta < '_ > ,) -> Self
  fn from_example (ex : & crate :: domain :: SentenceExample , dict_info : & LookupResult , meta : ReportAiMeta < '_ > ,) -> Self
  fn reports_file_path () -> PathBuf
  fn read_reports (path : & Path) -> Result < Vec < ReportEntry > >
  fn is_reported (path : & Path , video_path : & Path , cue_index : usize , target_word : & str) -> bool
  fn delete_report (path : & Path , target : & ReportEntry) -> Result < bool >
  fn append_report (path : & Path , entry : & ReportEntry) -> Result < bool >
  fn clear_reports (path : & Path) -> Result < usize >
  ```

### `src/session/ai_batch/waiter.rs` (Role: general, Lines: 15)
- **Responsibility**: Core general logic in src/session/ai_batch/waiter.rs
- **Imports**: use tokio :: task :: JoinHandle , use crate :: ai 

### `src/session/ai_batch/worker.rs` (Role: general, Lines: 223)
- **Responsibility**: Core general logic in src/session/ai_batch/worker.rs
- **Imports**: use anyhow :: Result , use std :: sync :: Arc , use tokio :: task :: JoinHandle , use crate :: ai , use crate :: config :: AppConfig , use crate :: db :: Database , use crate :: dict :: { self , DictionaryService , LookupLimits } 

### `src/session/ai_batch.rs` (Role: general, Lines: 268)
- **Responsibility**: Core general logic in src/session/ai_batch.rs
- **Imports**: use anyhow :: Result , use std :: collections :: HashMap , use std :: sync :: Arc , use tokio :: task :: JoinHandle , use crate :: ai , use crate :: config :: AppConfig , use crate :: db :: Database , use crate :: miner :: CandidateSentence , use waiter :: { wait_for_ai_task , WaitOutcome } , use worker :: { spawn_ai_batch_task , AiTaskParams } 
- **Types & Enums**:
  ```rust
  pub enum AiCollectOutcome
  pub struct AiBatchPreparation
  ```
- **Public Functions & Signatures**:
  ```rust
  async fn prepare_ai_batch (candidates_to_process : & [CandidateSentence] , cfg : & AppConfig , db : & Database , http_client : & Arc < reqwest :: Client > ,) -> AiBatchPreparation
  async fn collect_ai_results_with_progress (prep : AiBatchPreparation , candidates : & [CandidateSentence] , cfg : & mut AppConfig , db : & Database , mut on_status : impl FnMut (& str) + Send + Sync ,) -> AiCollectOutcome
  ```

### `src/session/controller.rs` (Role: general, Lines: 383)
- **Responsibility**: Core general logic in src/session/controller.rs
- **Imports**: use anyhow :: Result , use std :: collections :: { HashMap , HashSet } , use std :: sync :: Arc , use super :: controller_media :: { prepare_media_for_commit , save_mined_card } , use crate :: ai , use crate :: config :: AppConfig , use crate :: db :: Database , use crate :: dict :: { self , LookupResult } , use crate :: domain :: { CandidateGroup , CardDraft , DraftEditableFields , ExampleIdentity , SelectedExample , SentenceExample , } , use crate :: media :: clean_abandoned_temp_media , use crate :: reports :: { self , ReportAiMeta , ReportEntry } , use crate :: session :: dict_resolve :: resolve_card_dict , use crate :: session :: undo :: { revert_undo_entry , SessionCounters , UndoEntry , UndoKind , UndoStack } 
- **Types & Enums**:
  ```rust
  pub enum AdvanceState
  pub struct ActiveCardView
  pub struct SessionController
  ```
- **Public Functions & Signatures**:
  ```rust
  async fn new (groups : Vec < CandidateGroup > , db : & Database) -> Self
  fn is_empty (& self) -> bool
  fn current_group (& self) -> Option < & CandidateGroup >
  fn current_group_mut (& mut self) -> Option < & mut CandidateGroup >
  fn active_example (& self) -> Option < SentenceExample >
  fn set_ai_results (& mut self , map : HashMap < usize , ai :: AiAnalysisResult >)
  async fn ensure_active_draft (& mut self , cfg : & AppConfig , db : & mut Database , client : & Arc < reqwest :: Client > ,) -> Result < Option < ActiveCardView > >
  fn cycle_example (& mut self , forward : bool) -> bool
  fn select_online_example (& mut self , ex : SentenceExample)
  fn apply_edits (& mut self , identity : & ExampleIdentity , fields : & DraftEditableFields)
  fn select_dict_candidate (& mut self , identity : & ExampleIdentity , cand : LookupResult)
  fn advance (& mut self) -> AdvanceState
  async fn commit_mine (& mut self , chosen_sense : Option < String > , cfg : & AppConfig , db : & Database , client : & Arc < reqwest :: Client > ,) -> Result < AdvanceState >
  async fn commit_known (& mut self , db : & Database , mark_known : bool) -> Result < AdvanceState >
  async fn commit_ignore (& mut self , db : & Database) -> Result < AdvanceState >
  fn commit_skip (& mut self) -> AdvanceState
  async fn undo (& mut self , db : & Database)
  fn report_active (& mut self) -> String
  ```

### `src/session/controller_media.rs` (Role: general, Lines: 204)
- **Responsibility**: Core general logic in src/session/controller_media.rs
- **Imports**: use anyhow :: Result , use std :: path :: { Path , PathBuf } , use std :: sync :: Arc , use crate :: config :: AppConfig , use crate :: db :: { CardSourceMeta , Database , SaveMinedCardParams , WordSnapshot } , use crate :: domain :: { CardDraft , SentenceExample } , use crate :: media :: { extract_audio_exact , inspect_media_duration_ms , MediaExtractor } , use crate :: providers :: nadeshiko :: media :: { fetch_and_normalize_audio , fetch_and_normalize_image } 
- **Types & Enums**:
  ```rust
  pub struct PreparedCardMedia
  ```
- **Public Functions & Signatures**:
  ```rust
  async fn ensure_preview_media (example : & SentenceExample , draft : & mut CardDraft , cfg : & AppConfig , client : & Arc < reqwest :: Client > ,) -> (Option < PathBuf > , Option < PathBuf >)
  async fn prepare_media_for_commit (example : & SentenceExample , draft : & mut CardDraft , cfg : & AppConfig , client : & Arc < reqwest :: Client > ,) -> Result < Option < PreparedCardMedia > >
  async fn save_mined_card (example : & SentenceExample , draft : & CardDraft , final_def : & str , media : (Option < & Path > , Option < & Path >) , db : & Database ,) -> Result < (i64 , Option < WordSnapshot >) >
  ```

### `src/session/dict_resolve.rs` (Role: general, Lines: 192)
- **Responsibility**: Core general logic in src/session/dict_resolve.rs
- **Imports**: use anyhow :: Result , use std :: sync :: Arc , use crate :: ai , use crate :: config :: AppConfig , use crate :: db :: Database , use crate :: dict :: { self , DictionaryService , LookupLimits , LookupResult } , use crate :: miner :: CandidateSentence 

### `src/session/undo.rs` (Role: general, Lines: 127)
- **Responsibility**: Core general logic in src/session/undo.rs
- **Imports**: use anyhow :: Result , use std :: collections :: VecDeque , use std :: path :: PathBuf , use crate :: db :: { Database , UndoMinedCardRequest , WordSnapshot } , use crate :: domain :: { CardDraft , ExampleIdentity } 
- **Types & Enums**:
  ```rust
  pub enum UndoKind
  pub struct SessionCounters
  pub struct UndoEntry
  pub struct UndoStack
  ```
- **Public Functions & Signatures**:
  ```rust
  fn len (& self) -> usize
  fn push (& mut self , entry : UndoEntry)
  fn peek (& self) -> Option < & UndoEntry >
  fn pop (& mut self) -> Option < UndoEntry >
  async fn revert_undo_entry (db : & Database , entry : & UndoEntry) -> Result < String >
  ```

### `src/session.rs` (Role: general, Lines: 79)
- **Responsibility**: Core general logic in src/session.rs
- **Imports**: use anyhow :: Result , use console :: style , use crate :: db :: Database , use crate :: nlp :: JapaneseTokenizer , use crate :: srt :: SubtitleSentence 
- **Public Functions & Signatures**:
  ```rust
  async fn resolve_show_user_dict (http_client : & reqwest :: Client , sentences : & [SubtitleSentence] ,) -> Option < std :: path :: PathBuf >
  async fn prepare_session_tokenizer (db : & Database , sentences : & [SubtitleSentence] , user_dict_path : Option < & std :: path :: Path > ,) -> Result < JapaneseTokenizer >
  ```

### `src/srt/ocr.rs` (Role: general, Lines: 303)
- **Responsibility**: Core general logic in src/srt/ocr.rs
- **Imports**: use anyhow :: { bail , Context , Result } , use console :: style , use indicatif :: { ProgressBar , ProgressStyle } , use rayon :: prelude :: * , use std :: collections :: HashMap , use std :: io :: Write , use std :: path :: { Path , PathBuf } , use std :: process :: { Command , Stdio } , use super :: pgs :: { decode_sup_cues , DecodedSup , PgsCue } , use super :: { clean_text , format_sentences_as_srt , parse_srt , SubtitleSentence } 

### `src/srt/pgs.rs` (Role: general, Lines: 287)
- **Responsibility**: Core general logic in src/srt/pgs.rs
- **Imports**: use super :: pgs_render :: compose_cue_image , use anyhow :: { bail , Result } , use std :: collections :: HashMap 

### `src/srt/pgs_render.rs` (Role: general, Lines: 317)
- **Responsibility**: Core general logic in src/srt/pgs_render.rs
- **Imports**: use super :: pgs :: { CompositionObject , ObjectBuffer , PaletteEntry } , use std :: collections :: HashMap 

### `src/srt/tests.rs` (Role: general, Lines: 243)
- **Responsibility**: Core general logic in src/srt/tests.rs
- **Imports**: use super :: * 

### `src/srt.rs` (Role: general, Lines: 353)
- **Responsibility**: Core general logic in src/srt.rs
- **Imports**: use anyhow :: { Context , Result } , use regex :: Regex , use std :: path :: Path , use std :: sync :: LazyLock 
- **Types & Enums**:
  ```rust
  pub struct SubtitleSentence
  ```
- **Public Functions & Signatures**:
  ```rust
  fn is_subtitle_extension (ext : & str) -> bool
  fn parse_subtitle (path : & Path) -> Result < Vec < SubtitleSentence > >
  fn format_sentences_as_srt (sentences : & [SubtitleSentence]) -> String
  ```

## 4. Execution Lifecycle Trace
1. **Startup**: Entrypoint parses CLI flags & dispatches command.
2. **Execution**: Core domain logic processes inputs and evaluates rules.
3. **Persistence / I/O**: Domain logic calls infra for disk/terminal I/O.
4. **Exit**: Graceful termination with standard exit codes.

## 5. Build, Test & Lint Gates (Not Runtime Verification)
```bash
cargo build --release --target x86_64-unknown-linux-gnu
cargo test --all-targets
cargo clippy --all-targets -- -D warnings && cargo fmt --check
# Gates only; verify changed behavior by running the app/binary/UI.
```

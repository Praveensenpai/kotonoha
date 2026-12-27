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
- **Imports**: use std :: time :: Duration , use anyhow :: Result , use indicatif :: { ProgressBar , ProgressStyle } , use crate :: config :: AppConfig , use crate :: db :: { Database , MinedCard } , use crate :: nlp :: JapaneseTokenizer , use super :: client :: { add_note_params , anki_connected , anki_request , find_existing_anki_note , upload_anki_media , } , use super :: formatter :: { format_definition_for_anki , format_sentence_translation_for_anki , pitch_pattern , sentence_with_furigana , } 
- **Public Functions & Signatures**:
  ```rust
  async fn sync_to_anki (cfg : & AppConfig , db : & Database) -> Result < () >
  ```

### `src/anki/tests.rs` (Role: general, Lines: 178)
- **Responsibility**: Core general logic in src/anki/tests.rs
- **Imports**: use super :: client :: * , use super :: formatter :: * , use super :: sync :: { validate_model_fields , SyncOutcome , SyncStats } 

### `src/anki.rs` (Role: general, Lines: 10)
- **Responsibility**: Core general logic in src/anki.rs
- **Imports**: pub use client :: * , pub use sync :: sync_to_anki , pub (crate) use sync :: validate_model_fields 

### `src/bundle/archive.rs` (Role: general, Lines: 150)
- **Responsibility**: Core general logic in src/bundle/archive.rs
- **Imports**: use anyhow :: { Context , Result } , use console :: style , use indicatif :: { ProgressBar , ProgressStyle } , use std :: fs :: File , use std :: path :: { Path , PathBuf } , use std :: time :: { Duration , Instant } , use tar :: Builder , use walkdir :: WalkDir , use zstd :: Encoder , use super :: unpack :: read_bundle_manifest , use super :: CreateBundleOptions , use crate :: ui :: format_duration 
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
- **Imports**: use anyhow :: { Context , Result } , use console :: style , use indicatif :: { ProgressBar , ProgressStyle } , use std :: path :: { Path , PathBuf } , use std :: process :: { Command , Stdio } , use std :: time :: { Duration , Instant } , use crate :: srt :: { parse_subtitle , SubtitleSentence } , use crate :: ui :: format_duration , use super :: archive :: { find_matching_bundle , package_bundle_archive , print_bundle_summary , BundleDurations , } , use super :: destination :: resolve_bundle_destination , use super :: fingerprint :: { compute_subtitle_fingerprint , compute_video_fingerprint } , use super :: { BundleManifest , CreateBundleOptions } 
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

### `src/bundle/duplicate_guard.rs` (Role: general, Lines: 165)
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

### `src/bundle/manage.rs` (Role: general, Lines: 214)
- **Responsibility**: Core general logic in src/bundle/manage.rs
- **Imports**: use anyhow :: { Context , Result } , use std :: path :: { Path , PathBuf } , use crate :: db :: Database 
- **Types & Enums**:
  ```rust
  pub struct BundledSourceCleanupItem
  ```
- **Public Functions & Signatures**:
  ```rust
  fn total_source_size (& self) -> u64
  fn display_name (& self) -> String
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

### `src/bundle/tests.rs` (Role: general, Lines: 346)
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

### `src/commands/pairing.rs` (Role: general, Lines: 339)
- **Responsibility**: Core general logic in src/commands/pairing.rs
- **Imports**: use anyhow :: Result , use std :: path :: { Path , PathBuf } , use crate :: nlp :: JapaneseTokenizer 
- **Public Functions & Signatures**:
  ```rust
  fn words_with_readings (tokenizer : & JapaneseTokenizer , words : Vec < String > ,) -> Vec < (String , String) >
  fn find_paired_subtitle_for_video (vid_path : & Path) -> Option < PathBuf >
  fn find_paired_media (input_path : & Path) -> Result < (PathBuf , PathBuf) >
  fn find_paired_media_for_bundling (input_path : & Path) -> Result < (PathBuf , PathBuf) >
  ```

### `src/commands/queue/tests.rs` (Role: general, Lines: 219)
- **Responsibility**: Core general logic in src/commands/queue/tests.rs
- **Imports**: use super :: * , use crate :: ui :: queue :: render :: render_queue_browser , use crate :: ui :: queue :: state :: { filter_window_lines , format_offset , pick_initial_line , QueueFocus , WordStatus , } , use crate :: ui :: queue :: words :: cue_offset_ms , use crossterm :: event :: { KeyCode , KeyEvent , KeyModifiers } , use ratatui :: { backend :: TestBackend , Terminal } 

### `src/commands/queue.rs` (Role: general, Lines: 280)
- **Responsibility**: Core general logic in src/commands/queue.rs
- **Imports**: use anyhow :: Result , use console :: style , use std :: collections :: { HashMap , HashSet } , use std :: path :: { Path , PathBuf } , use crate :: commands , use crate :: config :: AppConfig , use crate :: db :: Database , use crate :: miner :: { context , BuildCandidateParams , CandidateSentence , MiningEngine } , use crate :: nlp :: JapaneseTokenizer , use crate :: queue :: { self , QueueEntry } , use crate :: srt :: { self , SubtitleSentence } , use crate :: ui :: queue :: { run_queue_browser , QueueAction , QueueBrowserContext , QueueBrowserState , QueueCursor , QueueViewMeta , WordFilterContext , } 
- **Public Functions & Signatures**:
  ```rust
  async fn run_queue_command (cfg : & AppConfig , db : & mut Database , http_client : reqwest :: Client ,) -> Result < Option < String > >
  ```

### `src/commands/reports.rs` (Role: general, Lines: 139)
- **Responsibility**: Core general logic in src/commands/reports.rs
- **Imports**: use anyhow :: Result , use console :: style , use std :: path :: Path , use crate :: reports :: { clear_reports , read_reports , reports_file_path , ReportEntry } , use crate :: ui :: helpers :: format_timestamp 
- **Public Functions & Signatures**:
  ```rust
  fn run_reports_command (args : & [String]) -> Result < () >
  ```

### `src/commands/update/auto_check.rs` (Role: general, Lines: 170)
- **Responsibility**: Core general logic in src/commands/update/auto_check.rs
- **Imports**: use console :: style , use serde :: { Deserialize , Serialize } , use std :: io :: IsTerminal , use std :: os :: unix :: process :: CommandExt , use std :: path :: { Path , PathBuf } , use std :: time :: { Duration , SystemTime , UNIX_EPOCH } , use super :: { fetch_latest_release , install_release_into_target , is_outdated , resolve_target_binary_path , CURRENT_VERSION , LATEST_RELEASE_API , } 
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
  async fn maybe_auto_check_for_updates (first_arg : Option < & str >)
  ```

### `src/commands/update/installer.rs` (Role: general, Lines: 156)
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
  fn install_companion_files (extracted : & ExtractedArchive) -> Vec < String >
  ```

### `src/commands/update/tests.rs` (Role: general, Lines: 184)
- **Responsibility**: Core general logic in src/commands/update/tests.rs
- **Imports**: use super :: installer :: { extract_release_archive , install_binary_atomically } , use super :: * , use flate2 :: write :: GzEncoder , use flate2 :: Compression , use std :: os :: unix :: fs :: PermissionsExt , use tar :: Builder 

### `src/commands/update.rs` (Role: general, Lines: 366)
- **Responsibility**: Core general logic in src/commands/update.rs
- **Imports**: pub use auto_check :: maybe_auto_check_for_updates , use anyhow :: { bail , Context , Result } , use console :: style , use installer :: { download_archive_bytes , extract_release_archive , install_binary_atomically , install_companion_files , } , use serde :: { Deserialize , Serialize } , use std :: path :: PathBuf 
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

### `src/commands.rs` (Role: general, Lines: 367)
- **Responsibility**: Core general logic in src/commands.rs
- **Imports**: pub use backfill :: * , pub use pairing :: * , use anyhow :: Result , use console :: style , use std :: path :: { Path , PathBuf } , use crate :: anki , use crate :: config :: AppConfig , use crate :: db :: Database , use crate :: nlp :: JapaneseTokenizer , use crate :: srt :: parse_subtitle , use crate :: ui :: TerminalUi 
- **Public Functions & Signatures**:
  ```rust
  fn resolve_inspect_pair (input_path : & Path) -> (PathBuf , Option < PathBuf >)
  async fn run_manage_words_command (mode : & str) -> Result < () >
  async fn handle_cli_flag (arg : & str) -> Result < bool >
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

### `src/config/card_quality.rs` (Role: general, Lines: 154)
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
  fn key_source_label (& self) -> & 'static str
  fn effective_step_ms (& self) -> u64
  fn effective_large_step_ms (& self) -> u64
  fn effective_min_duration_ms (& self) -> u64
  ```

### `src/config/tests.rs` (Role: general, Lines: 91)
- **Responsibility**: Core general logic in src/config/tests.rs
- **Imports**: use super :: * 

### `src/config.rs` (Role: general, Lines: 343)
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

### `src/db/words.rs` (Role: general, Lines: 196)
- **Responsibility**: Core general logic in src/db/words.rs
- **Imports**: use anyhow :: Result , use sea_orm :: { sea_query :: OnConflict , ColumnTrait , EntityTrait , PaginatorTrait , QueryFilter , QueryOrder , Set , TransactionTrait , } , use std :: collections :: HashSet , use super :: entities :: * , use super :: Database 
- **Public Functions & Signatures**:
  ```rust
  async fn word_counts (& self) -> Result < (usize , usize , usize) >
  async fn bundle_count (& self) -> Result < usize >
  async fn get_known_words (& self) -> Result < HashSet < String > >
  async fn get_known_words_by_source (& self , source : & str) -> Result < HashSet < String > >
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

### `src/dict/offline.rs` (Role: general, Lines: 278)
- **Responsibility**: Core general logic in src/dict/offline.rs
- **Imports**: use anyhow :: Result , use indicatif :: { ProgressBar , ProgressStyle } , use std :: io :: { Read , Write } 
- **Public Functions & Signatures**:
  ```rust
  async fn ensure_offline_dictionaries_ready (client : & reqwest :: Client , db : & mut crate :: db :: Database ,) -> Result < () >
  async fn download_file_with_progress (client : & reqwest :: Client , url : & str , target_path : & std :: path :: Path ,) -> Result < () >
  fn extract_text_from_yomitan_json (v : & serde_json :: Value , out : & mut Vec < String >)
  ```

### `src/dict/pitch.rs` (Role: general, Lines: 63)
- **Responsibility**: Core general logic in src/dict/pitch.rs
- **Public Functions & Signatures**:
  ```rust
  fn split_morae (reading : & str) -> Vec < String >
  fn format_pitch_accent (reading : & str , pitch_num : usize) -> (String , String , usize)
  ```

### `src/dict/service.rs` (Role: general, Lines: 345)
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
  async fn ensure_offline_dictionaries_ready (client : & reqwest :: Client , db : & mut crate :: db :: Database ,) -> Result < () >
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

### `src/domain/audio.rs` (Role: domain, Lines: 118)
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
  fn start_offset_ms (& self) -> i64
  fn end_offset_ms (& self) -> i64
  fn is_custom (& self) -> bool
  fn effective_min_duration (& self , configured_min_ms : u64) -> u64
  fn adjust_start (& mut self , delta_ms : i64 , min_duration_ms : u64)
  fn adjust_end (& mut self , delta_ms : i64 , min_duration_ms : u64)
  fn reset (& mut self)
  fn set_media_duration (& mut self , duration_ms : u64)
  fn media_stem (& self , base_stem : & str) -> String
  ```

### `src/domain/draft.rs` (Role: domain, Lines: 306)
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
  fn label (self) -> & 'static str
  fn new (example : & SentenceExample , source_dict : LookupResult , padding_secs : f64) -> Self
  fn set_ai_analysis (& mut self , analysis : AiAnalysisResult)
  fn select_dict_candidate (& mut self , cand : LookupResult)
  fn set_reading (& mut self , reading : String)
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
  fn is_field_modified (& self , field : TranslationField) -> bool
  fn editable_snapshot (& self) -> DraftEditableFields
  fn baseline_field_value (& self , field : TranslationField) -> String
  fn apply_edited_fields (& mut self , edited : & DraftEditableFields)
  fn reset_field (& mut self , field : TranslationField)
  ```

### `src/domain/example.rs` (Role: domain, Lines: 400)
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

### `src/domain/tests.rs` (Role: domain, Lines: 166)
- **Responsibility**: Core domain logic in src/domain/tests.rs
- **Imports**: use std :: path :: PathBuf , use super :: * , use crate :: ai :: AiAnalysisResult , use crate :: dict :: LookupResult , use crate :: miner :: CandidateSentence , use crate :: srt :: SubtitleSentence 

### `src/domain.rs` (Role: domain, Lines: 12)
- **Responsibility**: Core domain logic in src/domain.rs
- **Imports**: pub use audio :: AudioBoundaries , pub use draft :: { CardDraft , DraftEditableFields , TranslationField } , pub use example :: { CandidateGroup , ExampleIdentity , SelectedExample , SentenceExample , SentenceSource , } 

### `src/hub.rs` (Role: general, Lines: 197)
- **Responsibility**: Core general logic in src/hub.rs
- **Imports**: use anyhow :: Result , use crate :: config :: AppConfig , use crate :: db :: Database , use crate :: dict :: DictionaryService , use crate :: ui :: home :: { run_home_hub , HomeAction , HomeStats } , use crate :: ui :: kit :: { run_select , SelectItem , SelectSpec } , use crate :: ui :: theme :: Theme , use crate :: ui :: TerminalUi , use crate :: { ai , anki , commands , queue , reports , session } 
- **Public Functions & Signatures**:
  ```rust
  async fn run_home_loop () -> Result < () >
  ```

### `src/main.rs` (Role: general, Lines: 399)
- **Responsibility**: Core general logic in src/main.rs
- **Imports**: use anyhow :: Result , use config :: AppConfig , use console :: style , use db :: Database , use dict :: DictionaryService , use srt :: parse_subtitle , use std :: path :: { Path , PathBuf } , use ui :: TerminalUi 

### `src/media/cache.rs` (Role: general, Lines: 148)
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

### `src/media/title.rs` (Role: general, Lines: 72)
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

### `src/media.rs` (Role: general, Lines: 322)
- **Responsibility**: Core general logic in src/media.rs
- **Imports**: use anyhow :: { Context , Result } , use std :: path :: Path , use std :: process :: { Command , Stdio } , pub use title :: extract_clean_show_context , pub use trim :: { clean_abandoned_temp_media , extract_audio_exact , inspect_media_duration_ms , normalize_audio_to_opus , normalize_image_to_jpeg , } 
- **Types & Enums**:
  ```rust
  pub struct MediaExtractor
  ```
- **Public Functions & Signatures**:
  ```rust
  fn media_source_stem (video_path : & Path) -> String
  fn card_media_stem (target_word : & str , video_path : & Path , start_ms : u64 , index : usize ,) -> String
  fn ensure_preview_audio (video_path : & Path , start_ms : u64 , end_ms : u64 , output_path : & Path ,) -> Result < () >
  fn extract_preview_audio (video_path : & Path , start_ms : u64 , end_ms : u64 , output_path : & Path ,) -> Result < () >
  fn extract_screenshot_with_index (video_path : & Path , timestamp_ms : u64 , sentence_index : Option < usize > , output_path : & Path ,) -> Result < () >
  fn extract_screenshot (video_path : & Path , timestamp_ms : u64 , output_path : & Path ,) -> Result < () >
  fn play_preview_audio (audio_path : & Path) -> Option < std :: process :: Child >
  fn play_subtitle_segment (video_path : & Path , start_ms : u64 , end_ms : u64 ,) -> Option < std :: process :: Child >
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

### `src/miner/context.rs` (Role: general, Lines: 86)
- **Responsibility**: Core general logic in src/miner/context.rs
- **Imports**: use crate :: srt :: SubtitleSentence 
- **Public Functions & Signatures**:
  ```rust
  fn extract_dialogue_context (sentences : & [SubtitleSentence] , target_idx : usize , max_lines_before : usize , max_lines_after : usize , max_gap_ms : u64 ,) -> (Vec < String > , Vec < String >)
  fn extract_dialogue_context_for_sentence (sentences : & [SubtitleSentence] , target : & SubtitleSentence , max_lines_before : usize , max_lines_after : usize , max_gap_ms : u64 ,) -> (Vec < String > , Vec < String >)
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

### `src/preparation/progress.rs` (Role: general, Lines: 187)
- **Responsibility**: Core general logic in src/preparation/progress.rs
- **Imports**: use super :: { season :: Episode , Provider } , use console :: style , use indicatif :: { ProgressBar , ProgressStyle } , use std :: io :: IsTerminal , use std :: time :: { Duration , Instant } 
- **Public Functions & Signatures**:
  ```rust
  fn new (ep : & Episode , provider : Provider , total_lines : usize , cached : usize) -> Self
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

### `src/preparation/review.rs` (Role: general, Lines: 214)
- **Responsibility**: Core general logic in src/preparation/review.rs
- **Imports**: use crate :: nlp :: { has_japanese_char , JapaneseTokenizer , TokenInfo } , use crate :: srt :: SubtitleSentence , use anyhow :: { ensure , Result } , use serde :: { Deserialize , Serialize } , use serde_json :: json 
- **Public Functions & Signatures**:
  ```rust
  fn validate (& self , id : usize , text : & str) -> Result < () >
  fn resolve (& self , text : & str , tokenizer : & JapaneseTokenizer) -> Result < Vec < TokenInfo > >
  ```

### `src/preparation/runner.rs` (Role: general, Lines: 180)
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

### `src/preparation.rs` (Role: general, Lines: 197)
- **Responsibility**: Core general logic in src/preparation.rs
- **Imports**: use cache :: Progress , pub (crate) use provider :: Provider , pub (crate) use review :: Decision , use season :: Episode , use crate :: { config , srt :: SubtitleSentence } , use anyhow :: Result , use std :: collections :: BTreeMap , use std :: io :: IsTerminal , use std :: path :: { Path , PathBuf } 
- **Public Functions & Signatures**:
  ```rust
  fn reuse (input : & Path , cues : & mut [SubtitleSentence])
  async fn open_batch (items : & mut [(PathBuf , Vec < SubtitleSentence >)] , client : & reqwest :: Client , settings : & config :: PreparationSettings ,)
  ```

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

### `src/providers/nadeshiko.rs` (Role: general, Lines: 315)
- **Responsibility**: Core general logic in src/providers/nadeshiko.rs
- **Imports**: use std :: future :: Future , use std :: pin :: Pin , use std :: time :: Duration , use crate :: config :: NadeshikoSettings , use crate :: db :: Database , use super :: { redact_secret , ProviderError , SearchPage , SearchRequest , SegmentContext , SentenceProvider , } , use types :: { normalize_segment , NadeshikoContextResponse , NadeshikoErrorBody , NadeshikoQuery , NadeshikoSearchBody , NadeshikoSearchResponse , } 
- **Types & Enums**:
  ```rust
  pub struct NadeshikoProvider
  ```
- **Public Functions & Signatures**:
  ```rust
  fn from_settings (client : reqwest :: Client , settings : & NadeshikoSettings , db : Option < Database > ,) -> Self
  fn timeout (& self) -> Duration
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

### `src/reports.rs` (Role: general, Lines: 253)
- **Responsibility**: Core general logic in src/reports.rs
- **Imports**: use anyhow :: Result , use chrono :: Utc , use serde :: { Deserialize , Serialize } , use std :: fs :: { File , OpenOptions } , use std :: io :: { BufRead , BufReader , Write } , use std :: path :: { Path , PathBuf } , use crate :: dict :: LookupResult , use crate :: miner :: CandidateSentence , use crate :: preparation :: Decision 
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

### `src/session/ai_batch/tests.rs` (Role: general, Lines: 266)
- **Responsibility**: Core general logic in src/session/ai_batch/tests.rs
- **Imports**: use std :: path :: PathBuf , use std :: sync :: Arc , use std :: time :: { Duration , Instant } , use super :: { collect_ai_results , finalize_or_abort_prefetched , prepare_ai_batch_background , waiter :: { classify_wait_key , WaitKeyAction } , AiBatchPreparation , AiCollectOutcome , } , use crate :: ai :: { AiAnalysisResult , BatchAnalysisOutcome } , use crate :: config :: AppConfig , use crate :: db :: { Database , GetCachedAiParams } , use crate :: miner :: CandidateSentence , use crate :: srt :: SubtitleSentence , use crossterm :: event :: { KeyCode , KeyModifiers } 

### `src/session/ai_batch/waiter.rs` (Role: general, Lines: 148)
- **Responsibility**: Core general logic in src/session/ai_batch/waiter.rs
- **Imports**: use crossterm :: event :: { self , Event , KeyCode , KeyEventKind , KeyModifiers } , use crossterm :: terminal :: { disable_raw_mode , enable_raw_mode , size as terminal_size } , use std :: io :: { IsTerminal , Write } , use std :: time :: { Duration , Instant } , use tokio :: task :: JoinHandle , use unicode_width :: UnicodeWidthChar , use crate :: ai 

### `src/session/ai_batch/worker.rs` (Role: general, Lines: 223)
- **Responsibility**: Core general logic in src/session/ai_batch/worker.rs
- **Imports**: use anyhow :: Result , use std :: sync :: Arc , use tokio :: task :: JoinHandle , use crate :: ai , use crate :: config :: AppConfig , use crate :: db :: Database , use crate :: dict :: { self , DictionaryService , LookupLimits } 

### `src/session/ai_batch.rs` (Role: general, Lines: 294)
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
  async fn prepare_ai_batch_background (candidates_to_process : & [CandidateSentence] , cfg : & AppConfig , db : & Database , http_client : & Arc < reqwest :: Client > ,) -> AiBatchPreparation
  async fn finalize_or_abort_prefetched (prep : AiBatchPreparation , candidates : & [CandidateSentence] , cfg : & mut AppConfig , db : & Database ,)
  async fn collect_ai_results (prep : AiBatchPreparation , candidates : & [CandidateSentence] , cfg : & mut AppConfig , db : & Database ,) -> AiCollectOutcome
  ```

### `src/session/media_preload.rs` (Role: general, Lines: 207)
- **Responsibility**: Core general logic in src/session/media_preload.rs
- **Imports**: use indicatif :: { ProgressBar , ProgressStyle } , use std :: sync :: Arc , use crate :: config :: AppConfig , use crate :: db :: Database , use crate :: dict :: { self , DictionaryService , LookupLimits } , use crate :: media :: MediaExtractor , use crate :: miner :: CandidateSentence 
- **Public Functions & Signatures**:
  ```rust
  async fn preload_batch_media (candidates_to_process : & [CandidateSentence] , cfg : & AppConfig , db : & mut Database , http_client : & Arc < reqwest :: Client > ,)
  ```

### `src/session/mining/actions.rs` (Role: general, Lines: 286)
- **Responsibility**: Core general logic in src/session/mining/actions.rs
- **Imports**: use anyhow :: Result , use std :: sync :: Arc , use super :: dict_resolve :: resolve_card_dict , use super :: handlers :: { commit_ignore_action , commit_known_action , commit_skip_action , cycle_example , handle_mine_action , open_audio_editor , open_online_search , perform_undo , ActionDeps , } , use super :: save :: ensure_example_preview_audio , use super :: { BatchExit , SessionState } , use crate :: ai , use crate :: config :: AppConfig , use crate :: db :: Database , use crate :: domain :: { CandidateGroup , CardDraft , DraftEditableFields , SelectedExample , SentenceExample , TranslationField , } , use crate :: nlp :: JapaneseTokenizer , use crate :: session :: overlays :: { run_grammar_overlay , DashboardTerminal } , use crate :: ui :: card_dashboard :: { run_card_dashboard_on , DashboardAction , DashboardParams , ExampleViewMeta , } 

### `src/session/mining/dict_resolve.rs` (Role: general, Lines: 192)
- **Responsibility**: Core general logic in src/session/mining/dict_resolve.rs
- **Imports**: use anyhow :: Result , use std :: sync :: Arc , use crate :: ai , use crate :: config :: AppConfig , use crate :: db :: Database , use crate :: dict :: { self , DictionaryService , LookupLimits , LookupResult } , use crate :: miner :: CandidateSentence 

### `src/session/mining/handlers.rs` (Role: general, Lines: 298)
- **Responsibility**: Core general logic in src/session/mining/handlers.rs
- **Imports**: use anyhow :: Result , use std :: sync :: Arc , use super :: save :: prepare_media_for_mine , use super :: save :: save_draft_card , use super :: { BatchExit , SessionState } , use crate :: config :: AppConfig , use crate :: db :: Database , use crate :: domain :: { CardDraft , SentenceExample } , use crate :: media :: inspect_media_duration_ms , use crate :: nlp :: JapaneseTokenizer , use crate :: session :: overlays :: { run_audio_editor_overlay , run_online_browser_overlay , DashboardTerminal , OnlineOverlayDeps , OnlineOverlayResult , } , use crate :: session :: undo :: { revert_undo_entry , UndoEntry , UndoKind } 

### `src/session/mining/save.rs` (Role: general, Lines: 241)
- **Responsibility**: Core general logic in src/session/mining/save.rs
- **Imports**: use anyhow :: Result , use std :: path :: { Path , PathBuf } , use std :: sync :: Arc , use crate :: config :: AppConfig , use crate :: db :: { CardSourceMeta , Database , SaveMinedCardParams , WordSnapshot } , use crate :: dict , use crate :: domain :: { CardDraft , SentenceExample } , use crate :: media :: { extract_audio_exact , inspect_media_duration_ms , MediaExtractor } , use crate :: providers :: nadeshiko :: media :: { fetch_and_normalize_audio , fetch_and_normalize_image } , use crate :: ui :: TerminalUi 

### `src/session/mining.rs` (Role: general, Lines: 302)
- **Responsibility**: Core general logic in src/session/mining.rs
- **Imports**: use anyhow :: Result , use console :: style , use std :: collections :: { HashMap , HashSet } , use std :: sync :: Arc , use super :: ai_batch :: { collect_ai_results , finalize_or_abort_prefetched , prepare_ai_batch , prepare_ai_batch_background , AiBatchPreparation , AiCollectOutcome , } , use super :: media_preload :: preload_batch_media , use super :: undo :: { SessionCounters , UndoStack } , use crate :: ai , use crate :: anki , use crate :: config :: AppConfig , use crate :: db :: Database , use crate :: domain :: { CandidateGroup , CardDraft , ExampleIdentity } , use crate :: media :: clean_abandoned_temp_media , use crate :: miner :: CandidateSentence , use crate :: nlp :: JapaneseTokenizer , use crate :: ui :: card_dashboard :: enter_dashboard_terminal , use crate :: ui :: TerminalUi , use actions :: run_card_turn 
- **Types & Enums**:
  ```rust
  pub struct MiningSessionOutcome
  ```
- **Public Functions & Signatures**:
  ```rust
  async fn run_mining_loop (all_candidates : Vec < CandidateSentence > , cfg : & AppConfig , db : & mut Database , http_client : reqwest :: Client ,) -> Result < usize >
  async fn run_mining_groups_loop (all_groups : Vec < CandidateGroup > , cfg : & AppConfig , db : & mut Database , http_client : reqwest :: Client ,) -> Result < MiningSessionOutcome >
  ```

### `src/session/overlays/audio.rs` (Role: general, Lines: 136)
- **Responsibility**: Core general logic in src/session/overlays/audio.rs
- **Imports**: use anyhow :: Result , use crossterm :: event :: { self , Event , KeyEventKind } , use std :: path :: { Path , PathBuf } , use std :: time :: Duration , use super :: DashboardTerminal , use crate :: config :: AppConfig , use crate :: domain :: AudioBoundaries , use crate :: media :: { extract_audio_exact , inspect_media_duration_ms , MediaExtractor } , use crate :: ui :: card_dashboard :: audio_editor :: { handle_audio_editor_key , render_audio_editor , AudioEditorOutcome , AudioEditorState , } , use crate :: ui :: card_dashboard :: kill_and_reap 
- **Public Functions & Signatures**:
  ```rust
  fn run_audio_editor_overlay (terminal : & mut DashboardTerminal , target_word : & str , sentence : & str , source_path : & Path , mut initial_bounds : AudioBoundaries , cfg : & AppConfig ,) -> Result < Option < AudioBoundaries > >
  ```

### `src/session/overlays/grammar.rs` (Role: general, Lines: 159)
- **Responsibility**: Core general logic in src/session/overlays/grammar.rs
- **Imports**: use anyhow :: Result , use crossterm :: event :: { self , Event , KeyEventKind } , use std :: sync :: Arc , use std :: time :: Duration , use tokio :: task :: JoinHandle , use super :: DashboardTerminal , use crate :: ai :: grammar :: { explain_grammar , GrammarExplanationOutcome , GrammarRequest } , use crate :: config :: AppConfig , use crate :: db :: Database , use crate :: domain :: SentenceExample , use crate :: ui :: card_dashboard :: grammar_view :: { handle_grammar_key , render_grammar_view , GrammarViewOutcome , GrammarViewState , } 
- **Public Functions & Signatures**:
  ```rust
  async fn run_grammar_overlay (terminal : & mut DashboardTerminal , example : & SentenceExample , cfg : & AppConfig , db : & Database , http_client : & Arc < reqwest :: Client > ,) -> Result < () >
  ```

### `src/session/overlays/online.rs` (Role: general, Lines: 328)
- **Responsibility**: Core general logic in src/session/overlays/online.rs
- **Imports**: use anyhow :: Result , use crossterm :: event :: { self , Event , KeyEventKind } , use std :: collections :: HashSet , use std :: path :: PathBuf , use std :: sync :: Arc , use std :: time :: Duration , use tokio :: task :: JoinHandle , use super :: DashboardTerminal , use crate :: config :: AppConfig , use crate :: db :: Database , use crate :: domain :: { ExampleIdentity , SentenceExample } , use crate :: media :: MediaExtractor , use crate :: nlp :: JapaneseTokenizer , use crate :: providers :: nadeshiko :: media :: fetch_and_normalize_audio , use crate :: providers :: nadeshiko :: rank :: { analyze_and_rank_examples , OnlineFilter , RankContext } , use crate :: providers :: nadeshiko :: NadeshikoProvider , use crate :: providers :: { SearchPage , SearchRequest , SentenceProvider } , use crate :: ui :: card_dashboard :: kill_and_reap , use crate :: ui :: card_dashboard :: online_browser :: { handle_online_browser_key , render_online_browser , OnlineBrowserOutcome , OnlineBrowserState , } 
- **Types & Enums**:
  ```rust
  pub enum OnlineOverlayResult
  pub struct OnlineOverlayDeps
  ```
- **Public Functions & Signatures**:
  ```rust
  async fn run_online_browser_overlay (terminal : & mut DashboardTerminal , target_word : & str , target_reading : & str , deps : & OnlineOverlayDeps < '_ > ,) -> Result < OnlineOverlayResult >
  ```

### `src/session/overlays.rs` (Role: general, Lines: 12)
- **Responsibility**: Core general logic in src/session/overlays.rs
- **Imports**: use ratatui :: { backend :: CrosstermBackend , Terminal } , use std :: io , pub use audio :: run_audio_editor_overlay , pub use grammar :: run_grammar_overlay , pub use online :: { run_online_browser_overlay , OnlineOverlayDeps , OnlineOverlayResult } 

### `src/session/review.rs` (Role: general, Lines: 98)
- **Responsibility**: Core general logic in src/session/review.rs
- **Imports**: use std :: collections :: HashSet , use crate :: miner :: CandidateSentence , use crate :: nlp :: JapaneseTokenizer , use crate :: srt :: SubtitleSentence 
- **Public Functions & Signatures**:
  ```rust
  fn collect_review_known_candidates (sentences : & [SubtitleSentence] , tokenizer : & JapaneseTokenizer , known_words : & HashSet < String > , ignored_words : & HashSet < String > ,) -> Vec < CandidateSentence >
  ```

### `src/session/undo.rs` (Role: general, Lines: 135)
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
  fn mined_card_count_for_word (& self , word : & str) -> usize
  async fn revert_undo_entry (db : & Database , entry : & UndoEntry) -> Result < String >
  ```

### `src/session.rs` (Role: general, Lines: 382)
- **Responsibility**: Core general logic in src/session.rs
- **Imports**: pub use review :: collect_review_known_candidates , use anyhow :: Result , use console :: style , use std :: collections :: { HashMap , HashSet } , use crate :: config :: AppConfig , use crate :: db :: Database , use crate :: miner :: MiningEngine , use crate :: nlp :: JapaneseTokenizer , use crate :: srt :: SubtitleSentence , use crate :: ui :: { SessionMode , TerminalUi } 
- **Types & Enums**:
  ```rust
  pub struct ComprehensionStats
  ```
- **Public Functions & Signatures**:
  ```rust
  async fn bootstrap_vocabulary (tokenized : & [Vec < crate :: nlp :: TokenInfo >] , db : & mut Database , known_words : & HashSet < String > , ignored_words : & HashSet < String > ,) -> Result < () >
  async fn calculate_comprehension_stats (tokenized : & [Vec < crate :: nlp :: TokenInfo >] , db : & Database , ignored_words : & HashSet < String > ,) -> Result < ComprehensionStats >
  async fn resolve_show_user_dict (http_client : & reqwest :: Client , sentences : & [SubtitleSentence] ,) -> Option < std :: path :: PathBuf >
  async fn prepare_session_tokenizer (db : & Database , sentences : & [SubtitleSentence] , user_dict_path : Option < & std :: path :: Path > ,) -> Result < JapaneseTokenizer >
  async fn run_session (sentences : Vec < SubtitleSentence > , cfg : & AppConfig , mut db : Database , http_client : reqwest :: Client ,) -> Result < () >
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

### `src/srt.rs` (Role: general, Lines: 337)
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

### `src/ui/bootstrap.rs` (Role: tui, Lines: 107)
- **Responsibility**: Core tui logic in src/ui/bootstrap.rs
- **Imports**: use anyhow :: Result , use super :: helpers :: format_word_with_reading , use super :: kit :: { run_multi_select , MultiSelectItem , MultiSelectSpec } , use super :: theme :: Theme 
- **Public Functions & Signatures**:
  ```rust
  fn bootstrap_known_words (vocab_items : & [(String , usize , String)]) -> Result < Vec < String > >
  fn bootstrap_ignored_names (vocab_items : & [(String , usize , String)]) -> Result < Vec < String > >
  fn manage_known_words (words : & [(String , String)]) -> Result < Vec < String > >
  fn manage_ignored_words (words : & [(String , String)]) -> Result < Vec < String > >
  fn manage_mined_words (words : & [(String , String)]) -> Result < Vec < String > >
  ```

### `src/ui/bundles.rs` (Role: tui, Lines: 263)
- **Responsibility**: Core tui logic in src/ui/bundles.rs
- **Imports**: use anyhow :: Result , use console :: style , use std :: path :: { Path , PathBuf } , use super :: kit :: { run_confirm , run_multi_select , run_select , ConfirmSpec , MultiSelectItem , MultiSelectSpec , SelectItem , SelectSpec , } , use super :: theme :: Theme , use super :: TerminalUi , use crate :: bundle :: { delete_bundle_archive , delete_source_media_files , format_size , get_bundled_items_with_existing_sources , read_bundle_manifest , } , use crate :: db :: Database 
- **Public Functions & Signatures**:
  ```rust
  async fn manage_bundles_interactive (db : & Database) -> Result < () >
  async fn list_bundles_view (db : & Database) -> Result < () >
  async fn clean_bundled_sources_interactive (db : & Database) -> Result < () >
  async fn delete_bundles_interactive (db : & Database) -> Result < () >
  async fn prune_bundles_interactive (db : & Database) -> Result < () >
  ```

### `src/ui/card_dashboard/audio_editor.rs` (Role: tui, Lines: 274)
- **Responsibility**: Core tui logic in src/ui/card_dashboard/audio_editor.rs
- **Imports**: use crossterm :: event :: { KeyCode , KeyModifiers } , use ratatui :: { layout :: { Alignment , Constraint , Direction , Layout , Rect } , style :: { Modifier , Style } , text :: { Line , Span } , widgets :: { Block , BorderType , Borders , Clear , Paragraph , Wrap } , Frame , } , use super :: theme :: Theme , use crate :: config :: AudioEditorSettings , use crate :: domain :: AudioBoundaries , use crate :: ui :: kit :: centered_rect 
- **Types & Enums**:
  ```rust
  pub enum AudioBoundaryFocus
  pub struct AudioEditorState
  pub enum AudioEditorOutcome
  ```
- **Public Functions & Signatures**:
  ```rust
  fn new (current : AudioBoundaries , cfg : & AudioEditorSettings) -> Self
  fn adjust (& mut self , negative : bool , large : bool)
  fn toggle_focus (& mut self)
  fn reset (& mut self)
  fn handle_audio_editor_key (state : & mut AudioEditorState , code : KeyCode , modifiers : KeyModifiers ,) -> AudioEditorOutcome
  fn format_ms_precise (ms : u64) -> String
  fn render_audio_editor (f : & mut Frame < '_ > , area : Rect , target_word : & str , sentence : & str , state : & AudioEditorState ,)
  ```

### `src/ui/card_dashboard/editor.rs` (Role: tui, Lines: 329)
- **Responsibility**: Core tui logic in src/ui/card_dashboard/editor.rs
- **Imports**: use crossterm :: event :: { KeyCode , KeyModifiers } , use ratatui :: { layout :: { Constraint , Direction , Layout , Rect } , style :: { Modifier , Style } , text :: { Line , Span } , widgets :: { Block , BorderType , Borders , Clear , Paragraph , Wrap } , Frame , } , use unicode_segmentation :: UnicodeSegmentation , use unicode_width :: UnicodeWidthStr , use super :: theme :: Theme , use crate :: domain :: { DraftEditableFields , TranslationField } , use crate :: ui :: kit :: centered_rect 
- **Types & Enums**:
  ```rust
  pub struct CardEditorState
  pub enum EditorOutcome
  ```
- **Public Functions & Signatures**:
  ```rust
  fn new (current : DraftEditableFields , baseline : DraftEditableFields) -> Self
  fn active_field (& self) -> TranslationField
  fn is_modified (& self , idx : usize) -> bool
  fn to_editable_fields (& self) -> DraftEditableFields
  fn next_field (& mut self)
  fn prev_field (& mut self)
  fn insert_str (& mut self , inserted : & str)
  fn insert_char (& mut self , ch : char)
  fn backspace (& mut self)
  fn delete_forward (& mut self)
  fn move_left (& mut self)
  fn move_right (& mut self)
  fn move_home (& mut self)
  fn move_end (& mut self)
  fn reset_active_field (& mut self)
  fn handle_editor_key (state : & mut CardEditorState , code : KeyCode , modifiers : KeyModifiers ,) -> EditorOutcome
  fn render_card_editor (f : & mut Frame < '_ > , area : Rect , target_word : & str , sentence : & str , state : & CardEditorState ,)
  ```

### `src/ui/card_dashboard/footer.rs` (Role: tui, Lines: 71)
- **Responsibility**: Core tui logic in src/ui/card_dashboard/footer.rs
- **Imports**: use ratatui :: { layout :: Alignment , style :: { Modifier , Style } , text :: { Line , Span } , widgets :: { Block , Borders , Paragraph } , Frame , } , use super :: render :: ExampleViewMeta , use super :: theme :: Theme 
- **Public Functions & Signatures**:
  ```rust
  fn render_footer_toolbar (f : & mut Frame < '_ > , area : ratatui :: layout :: Rect , meta : & ExampleViewMeta ,)
  ```

### `src/ui/card_dashboard/grammar_view.rs` (Role: tui, Lines: 268)
- **Responsibility**: Core tui logic in src/ui/card_dashboard/grammar_view.rs
- **Imports**: use crossterm :: event :: KeyCode , use ratatui :: { layout :: { Alignment , Constraint , Direction , Layout , Rect } , style :: { Modifier , Style } , text :: { Line , Span } , widgets :: { Block , BorderType , Borders , Clear , Paragraph , Wrap } , Frame , } , use super :: theme :: Theme , use crate :: ai :: grammar :: GrammarBreakdown , use crate :: ui :: kit :: centered_rect 
- **Types & Enums**:
  ```rust
  pub struct GrammarViewState
  pub enum GrammarViewOutcome
  ```
- **Public Functions & Signatures**:
  ```rust
  fn loading (sentence : String , target_word : String , refreshing : bool) -> Self
  fn handle_grammar_key (state : & mut GrammarViewState , code : KeyCode) -> GrammarViewOutcome
  fn render_grammar_view (f : & mut Frame < '_ > , area : Rect , state : & GrammarViewState)
  ```

### `src/ui/card_dashboard/help.rs` (Role: tui, Lines: 67)
- **Responsibility**: Core tui logic in src/ui/card_dashboard/help.rs
- **Imports**: use ratatui :: { layout :: Rect , style :: { Modifier , Style } , text :: { Line , Span } , widgets :: { Block , BorderType , Borders , Clear , Paragraph , Wrap } , Frame , } , use super :: theme :: Theme , use crate :: ui :: kit :: centered_rect 
- **Public Functions & Signatures**:
  ```rust
  fn render_help_modal (f : & mut Frame < '_ > , area : Rect , context_title : & str)
  ```

### `src/ui/card_dashboard/keys.rs` (Role: tui, Lines: 248)
- **Responsibility**: Core tui logic in src/ui/card_dashboard/keys.rs
- **Imports**: use crossterm :: event :: { KeyCode , KeyModifiers } , use std :: path :: Path , use super :: editor :: { handle_editor_key , CardEditorState , EditorOutcome } , use super :: modal :: ActiveModal , use super :: { kill_and_reap , DashboardAction , DashboardParams , DashboardState , ReportStatus } , use crate :: dict :: LookupResult , use crate :: domain :: DraftEditableFields , use crate :: media :: MediaExtractor 

### `src/ui/card_dashboard/modal.rs` (Role: tui, Lines: 164)
- **Responsibility**: Core tui logic in src/ui/card_dashboard/modal.rs
- **Imports**: use ratatui :: { layout :: { Constraint , Direction , Layout , Rect } , style :: { Modifier , Style } , text :: { Line , Span } , widgets :: { Block , Borders , Clear , List , ListItem , Paragraph } , Frame , } , use super :: editor :: CardEditorState , use super :: theme :: Theme , use crate :: dict :: LookupResult 
- **Types & Enums**:
  ```rust
  pub enum ActiveModal
  ```
- **Public Functions & Signatures**:
  ```rust
  fn render_candidate_modal (f : & mut Frame < '_ > , area : Rect , candidates : & [LookupResult] , selected_idx : usize ,)
  fn render_edit_reading_modal (f : & mut Frame < '_ > , area : Rect , buffer : & str)
  ```

### `src/ui/card_dashboard/online_browser.rs` (Role: tui, Lines: 328)
- **Responsibility**: Core tui logic in src/ui/card_dashboard/online_browser.rs
- **Imports**: use crossterm :: event :: KeyCode , use ratatui :: { layout :: { Alignment , Constraint , Direction , Layout , Rect } , style :: { Modifier , Style } , text :: { Line , Span } , widgets :: { Block , BorderType , Borders , Clear , Paragraph , Wrap } , Frame , } , use super :: theme :: Theme , use crate :: domain :: SentenceExample , use crate :: providers :: nadeshiko :: rank :: OnlineFilter , use crate :: ui :: kit :: { centered_rect , truncate_width } 
- **Types & Enums**:
  ```rust
  pub struct OnlineBrowserState
  pub enum OnlineBrowserOutcome
  ```
- **Public Functions & Signatures**:
  ```rust
  fn new (target_word : String , target_reading : String , query : String) -> Self
  fn refilter (& mut self)
  fn selected_example (& self) -> Option < & SentenceExample >
  fn move_up (& mut self)
  fn move_down (& mut self)
  fn cycle_filter (& mut self)
  fn handle_online_browser_key (state : & mut OnlineBrowserState , code : KeyCode ,) -> OnlineBrowserOutcome
  fn render_online_browser (f : & mut Frame < '_ > , area : Rect , state : & OnlineBrowserState)
  ```

### `src/ui/card_dashboard/panes.rs` (Role: tui, Lines: 371)
- **Responsibility**: Core tui logic in src/ui/card_dashboard/panes.rs
- **Imports**: use ratatui :: { layout :: { Constraint , Direction , Layout , Rect } , style :: { Modifier , Style } , text :: { Line , Span } , widgets :: { Block , Borders , Paragraph , Wrap } , Frame , } , pub use super :: footer :: render_footer_toolbar , use super :: render :: DashboardRenderContext , use super :: theme :: Theme , use super :: ReportStatus , use crate :: miner :: CandidateSentence , use crate :: ui :: helpers :: format_timestamp 
- **Public Functions & Signatures**:
  ```rust
  fn render_sentence_box (f : & mut Frame < '_ > , area : Rect , ctx : & DashboardRenderContext < '_ >)
  fn build_highlighted_sentence < 'a > (text : & 'a str , target : & 'a str) -> Line < 'a >
  fn render_split_panes (f : & mut Frame < '_ > , area : Rect , ctx : & DashboardRenderContext < '_ >)
  ```

### `src/ui/card_dashboard/quality_tests.rs` (Role: tui, Lines: 254)
- **Responsibility**: Core tui logic in src/ui/card_dashboard/quality_tests.rs
- **Imports**: use crossterm :: event :: { KeyCode , KeyModifiers } , use ratatui :: { backend :: TestBackend , Terminal } , use super :: audio_editor :: { handle_audio_editor_key , render_audio_editor , AudioEditorOutcome , AudioEditorState , } , use super :: editor :: { handle_editor_key , render_card_editor , CardEditorState , EditorOutcome } , use super :: grammar_view :: { handle_grammar_key , render_grammar_view , GrammarViewOutcome , GrammarViewState , } , use super :: help :: render_help_modal , use super :: online_browser :: { handle_online_browser_key , render_online_browser , OnlineBrowserOutcome , OnlineBrowserState , } , use super :: render :: { render_dashboard , DashboardRenderContext , ExampleViewMeta } , use super :: * , use crate :: ai :: grammar :: { GrammarBreakdown , GrammarPattern , GrammarToken } , use crate :: config :: AudioEditorSettings , use crate :: dict :: LookupResult , use crate :: domain :: { AudioBoundaries , DraftEditableFields } , use crate :: miner :: CandidateSentence , use crate :: srt :: SubtitleSentence , use std :: path :: PathBuf 

### `src/ui/card_dashboard/render.rs` (Role: tui, Lines: 225)
- **Responsibility**: Core tui logic in src/ui/card_dashboard/render.rs
- **Imports**: use ratatui :: { layout :: { Constraint , Direction , Layout , Rect } , style :: { Modifier , Style } , text :: { Line , Span } , widgets :: { Block , Borders , Paragraph } , Frame , } , use super :: editor :: render_card_editor , use super :: help :: render_help_modal , use super :: modal :: { render_candidate_modal , render_edit_reading_modal , ActiveModal } , use super :: panes :: { render_footer_toolbar , render_sentence_box , render_split_panes } , use super :: theme :: Theme , use super :: ReportStatus , use crate :: dict :: LookupResult , use crate :: miner :: CandidateSentence , use crate :: ui :: kit :: render_too_small 
- **Types & Enums**:
  ```rust
  pub struct ExampleViewMeta
  pub struct DashboardRenderContext
  ```
- **Public Functions & Signatures**:
  ```rust
  fn render_dashboard (f : & mut Frame < '_ > , ctx : & DashboardRenderContext < '_ >)
  ```

### `src/ui/card_dashboard/tests.rs` (Role: tui, Lines: 314)
- **Responsibility**: Core tui logic in src/ui/card_dashboard/tests.rs
- **Imports**: use super :: * , use crate :: srt :: SubtitleSentence , use std :: path :: PathBuf 

### `src/ui/card_dashboard/theme.rs` (Role: tui, Lines: 1)
- **Responsibility**: Core tui logic in src/ui/card_dashboard/theme.rs
- **Imports**: pub use crate :: ui :: theme :: Theme 

### `src/ui/card_dashboard.rs` (Role: tui, Lines: 240)
- **Responsibility**: Core tui logic in src/ui/card_dashboard.rs
- **Imports**: use anyhow :: Result , # [cfg (test)] use crossterm :: event :: { KeyCode , KeyModifiers } , use crossterm :: { event :: { self , DisableBracketedPaste , EnableBracketedPaste , Event , KeyEventKind } , execute , terminal :: { disable_raw_mode , enable_raw_mode , EnterAlternateScreen , LeaveAlternateScreen } , } , use ratatui :: { backend :: CrosstermBackend , Terminal } , use std :: io , use std :: path :: Path , use std :: time :: Duration , use crate :: dict :: LookupResult , use crate :: domain :: DraftEditableFields , use crate :: media :: MediaExtractor , use crate :: miner :: CandidateSentence , use keys :: handle_dashboard_key , # [cfg (test)] use keys :: handle_main_dashboard_key , use modal :: ActiveModal , pub use render :: ExampleViewMeta , use render :: { render_dashboard , DashboardRenderContext } 
- **Types & Enums**:
  ```rust
  pub enum DashboardAction
  pub enum ReportStatus
  pub struct DashboardParams
  pub struct DashboardTerminalGuard
  ```
- **Public Functions & Signatures**:
  ```rust
  fn enter_dashboard_terminal () -> Result < (Terminal < CrosstermBackend < io :: Stdout > > , DashboardTerminalGuard ,) >
  fn kill_and_reap (child : & mut Option < std :: process :: Child >)
  fn run_card_dashboard_on (terminal : & mut Terminal < CrosstermBackend < io :: Stdout > > , p : & mut DashboardParams < '_ > , autoplay : bool ,) -> Result < DashboardAction >
  ```

### `src/ui/config_menu/ai.rs` (Role: tui, Lines: 96)
- **Responsibility**: Core tui logic in src/ui/config_menu/ai.rs
- **Imports**: use console :: Style , use crate :: config :: AppConfig 

### `src/ui/config_menu/display.rs` (Role: tui, Lines: 128)
- **Responsibility**: Core tui logic in src/ui/config_menu/display.rs
- **Imports**: use console :: Style , use super :: ai :: print_ai_config , use crate :: config :: { AppConfig , BundleStorageStrategy } 
- **Public Functions & Signatures**:
  ```rust
  fn show_config (cfg : & AppConfig)
  ```

### `src/ui/config_menu/items.rs` (Role: tui, Lines: 220)
- **Responsibility**: Core tui logic in src/ui/config_menu/items.rs
- **Imports**: use super :: ai :: short_key_preview , use crate :: config :: { AppConfig , BundleStorageStrategy } , use crate :: ui :: kit :: SelectItem , use crate :: ui :: theme :: Theme 

### `src/ui/config_menu.rs` (Role: tui, Lines: 366)
- **Responsibility**: Core tui logic in src/ui/config_menu.rs
- **Imports**: use anyhow :: Result , use super :: kit :: { run_select , run_text_input , SelectItem , SelectSpec , TextSpec } , use super :: theme :: Theme , use crate :: config :: { AppConfig , BundleStorageStrategy } , pub use display :: show_config , use items :: { build_config_entries , ConfigField } 
- **Public Functions & Signatures**:
  ```rust
  fn configure_interactive (cfg : & mut AppConfig) -> Result < () >
  ```

### `src/ui/doctor.rs` (Role: tui, Lines: 110)
- **Responsibility**: Core tui logic in src/ui/doctor.rs
- **Imports**: use super :: { kit , theme :: Theme } , use crate :: doctor :: { self , Report , Status } , use anyhow :: Result , use crossterm :: event :: KeyCode , use ratatui :: { backend :: CrosstermBackend , layout :: { Constraint , Layout } , style :: Style , text :: { Line , Span } , widgets :: { Paragraph , Wrap } , Frame , Terminal , } 
- **Public Functions & Signatures**:
  ```rust
  async fn run () -> Result < () >
  ```

### `src/ui/explorer/actions.rs` (Role: tui, Lines: 26)
- **Responsibility**: Core tui logic in src/ui/explorer/actions.rs
- **Imports**: use anyhow :: Result , use std :: path :: Path , use std :: process :: Child , use crate :: db :: Database , use crate :: media :: MediaExtractor 
- **Public Functions & Signatures**:
  ```rust
  fn play_sentence_audio (video_path : & Path , start_ms : u64 , end_ms : u64) -> Option < Child >
  async fn mark_word_known (word : & str , db : & Database) -> Result < () >
  async fn mark_all_known (words : & [String] , db : & Database) -> Result < () >
  async fn mark_word_ignored (word : & str , db : & Database) -> Result < () >
  ```

### `src/ui/explorer/inspector_pane.rs` (Role: tui, Lines: 165)
- **Responsibility**: Core tui logic in src/ui/explorer/inspector_pane.rs
- **Imports**: use ratatui :: { layout :: Rect , style :: { Color , Modifier , Style as TuiStyle } , text :: { Line , Span } , widgets :: { Block , Borders , Paragraph } , Frame , } , use super :: render :: RenderExplorerContext 
- **Public Functions & Signatures**:
  ```rust
  fn render_word_inspector (frame : & mut Frame < '_ > , area : Rect , ctx : & RenderExplorerContext < '_ >)
  ```

### `src/ui/explorer/model.rs` (Role: tui, Lines: 213)
- **Responsibility**: Core tui logic in src/ui/explorer/model.rs
- **Imports**: use std :: collections :: HashSet , use crate :: nlp :: JapaneseTokenizer , use crate :: srt :: SubtitleSentence 
- **Types & Enums**:
  ```rust
  pub enum Tier
  pub struct UnknownWord
  pub struct ExplorerSentence
  pub enum SortOrder
  pub enum TierFilter
  pub struct SentenceStats
  ```
- **Public Functions & Signatures**:
  ```rust
  fn toggle (self) -> Self
  fn label (self) -> & 'static str
  fn next (self) -> Self
  fn label (self) -> & 'static str
  fn calculate_stats (sentences : & [ExplorerSentence]) -> SentenceStats
  fn sort_sentences (sentences : & mut [ExplorerSentence] , order : SortOrder)
  fn filter_sentences (sentences : & [ExplorerSentence] , tier_filter : TierFilter , search : & str ,) -> Vec < usize >
  fn refresh_sentence_unknowns (sentence : & mut ExplorerSentence , known_words : & HashSet < String > , ignored_words : & HashSet < String > ,)
  fn build_explorer_sentences (sentences : & [SubtitleSentence] , tokenizer : & JapaneseTokenizer , known_words : & HashSet < String > , ignored_words : & HashSet < String > ,) -> Vec < ExplorerSentence >
  ```

### `src/ui/explorer/render.rs` (Role: tui, Lines: 388)
- **Responsibility**: Core tui logic in src/ui/explorer/render.rs
- **Imports**: use ratatui :: { layout :: { Constraint , Direction , Layout , Rect } , style :: { Color , Modifier , Style as TuiStyle } , text :: { Line , Span } , widgets :: { Block , Borders , List , ListItem , Paragraph } , Frame , } , use std :: time :: Instant , use super :: model :: { ExplorerSentence , SentenceStats , SortOrder , Tier , TierFilter } , use crate :: dict :: LookupResult , use crate :: ui :: format_timestamp 
- **Types & Enums**:
  ```rust
  pub struct RenderExplorerContext
  ```
- **Public Functions & Signatures**:
  ```rust
  fn render_explorer (frame : & mut Frame < '_ > , ctx : RenderExplorerContext < '_ >)
  ```

### `src/ui/explorer/state.rs` (Role: tui, Lines: 385)
- **Responsibility**: Core tui logic in src/ui/explorer/state.rs
- **Imports**: use anyhow :: Result , use std :: collections :: { HashMap , HashSet } , use std :: process :: Child , use std :: time :: { Duration , Instant } , use tokio :: sync :: mpsc , use crate :: dict :: { DictionaryService , LookupLimits , LookupResult } , use super :: actions , use super :: model :: { build_explorer_sentences , calculate_stats , filter_sentences , refresh_sentence_unknowns , ExplorerSentence , SentenceStats , SortOrder , TierFilter , } , use super :: ExplorerParams 
- **Types & Enums**:
  ```rust
  pub struct ExplorerController
  ```
- **Public Functions & Signatures**:
  ```rust
  fn new (p : ExplorerParams < 'a >) -> Self
  fn invalidate_filter (& mut self)
  fn invalidate_stats_and_filter (& mut self)
  fn set_status (& mut self , text : impl Into < String >)
  fn visible_indices (& self) -> & [usize]
  fn current_sentence_and_word (& self) -> Option < (& ExplorerSentence , usize , String) >
  fn trigger_audio_for_current (& mut self)
  fn poll_dict_results (& mut self)
  fn schedule_active_word_lookup (& mut self)
  fn toggle_selection (& mut self)
  fn toggle_all_in_current_sentence (& mut self)
  fn clear_selection (& mut self)
  fn build_selected_candidates (& self) -> Vec < crate :: miner :: CandidateSentence >
  async fn handle_mark_known (& mut self) -> Result < () >
  async fn handle_mark_all_known (& mut self) -> Result < () >
  async fn handle_mark_ignored (& mut self) -> Result < () >
  ```

### `src/ui/explorer/tests.rs` (Role: tui, Lines: 205)
- **Responsibility**: Core tui logic in src/ui/explorer/tests.rs
- **Imports**: use std :: collections :: HashSet , use super :: model :: * , use crate :: nlp :: JapaneseTokenizer , use crate :: srt :: SubtitleSentence 

### `src/ui/explorer.rs` (Role: tui, Lines: 286)
- **Responsibility**: Core tui logic in src/ui/explorer.rs
- **Imports**: use anyhow :: Result , use crossterm :: { event :: { self , Event , KeyCode , KeyEvent , KeyEventKind , KeyModifiers } , execute , terminal :: { disable_raw_mode , enable_raw_mode , EnterAlternateScreen , LeaveAlternateScreen } , } , use ratatui :: { backend :: CrosstermBackend , Terminal } , use std :: collections :: HashSet , use std :: io , use std :: path :: Path , use std :: time :: { Duration , Instant } , use crate :: config :: AppConfig , use crate :: db :: Database , use crate :: nlp :: JapaneseTokenizer , use crate :: srt :: SubtitleSentence , use model :: sort_sentences , use render :: { render_explorer , RenderExplorerContext } , use state :: ExplorerController 
- **Types & Enums**:
  ```rust
  pub struct ExplorerParams
  ```
- **Public Functions & Signatures**:
  ```rust
  async fn run_explorer (p : ExplorerParams < '_ >) -> Result < Vec < crate :: miner :: CandidateSentence > >
  ```

### `src/ui/helpers.rs` (Role: tui, Lines: 139)
- **Responsibility**: Core tui logic in src/ui/helpers.rs
- **Imports**: use console :: measure_text_width , use crossterm :: terminal , use std :: cmp :: Ordering , use unicode_segmentation :: UnicodeSegmentation , use unicode_width :: UnicodeWidthStr 
- **Public Functions & Signatures**:
  ```rust
  fn box_width () -> usize
  fn visual_width (s : & str) -> usize
  fn natural_cmp (left : & str , right : & str) -> Ordering
  fn format_word_with_reading (word : & str , reading : & str) -> String
  fn format_timestamp (start_ms : u64) -> String
  fn format_duration (d : std :: time :: Duration) -> String
  fn print_banner ()
  ```

### `src/ui/home/render.rs` (Role: tui, Lines: 278)
- **Responsibility**: Core tui logic in src/ui/home/render.rs
- **Imports**: use ratatui :: { layout :: { Constraint , Direction , Layout , Rect } , style :: { Modifier , Style } , text :: { Line , Span } , widgets :: { Block , BorderType , Borders , Paragraph , Wrap } , Frame , } , use super :: { HomeAction , HomeStats } , use crate :: ui :: kit :: { pad_width , render_footer , render_header , render_too_small , HeaderPill } , use crate :: ui :: theme :: Theme 
- **Public Functions & Signatures**:
  ```rust
  fn render_home (frame : & mut Frame < '_ > , stats : & HomeStats , selected : usize)
  ```

### `src/ui/home.rs` (Role: tui, Lines: 153)
- **Responsibility**: Core tui logic in src/ui/home.rs
- **Imports**: use anyhow :: Result , use crossterm :: event :: { self , Event , KeyCode , KeyEventKind , KeyModifiers } , use ratatui :: { backend :: CrosstermBackend , Terminal } , use std :: io , use std :: time :: Duration , use crate :: ui :: kit :: TerminalGuard , use render :: render_home 
- **Types & Enums**:
  ```rust
  pub enum HomeAction
  pub struct HomeStats
  ```
- **Public Functions & Signatures**:
  ```rust
  fn label (self) -> & 'static str
  fn description (self) -> & 'static str
  fn badge (self , stats : & HomeStats) -> Option < (String , bool) >
  fn run_home_hub (stats : & HomeStats , initial_idx : usize) -> Result < (HomeAction , usize) >
  ```

### `src/ui/inspector/render.rs` (Role: tui, Lines: 201)
- **Responsibility**: Core tui logic in src/ui/inspector/render.rs
- **Imports**: use ratatui :: { layout :: { Constraint , Direction , Layout , Position , Rect } , style :: { Color , Modifier , Style as TuiStyle } , text :: { Line , Span } , widgets :: { Block , Borders , List , ListItem , Paragraph } , Frame , } , use std :: time :: Instant , use super :: InspectorState , use crate :: ui :: format_timestamp , use crate :: ui :: helpers :: visual_width 

### `src/ui/inspector.rs` (Role: tui, Lines: 315)
- **Responsibility**: Core tui logic in src/ui/inspector.rs
- **Imports**: use anyhow :: Result , use crossterm :: { event :: { self , Event , KeyCode , KeyEventKind } , execute , terminal :: { disable_raw_mode , enable_raw_mode , EnterAlternateScreen , LeaveAlternateScreen } , } , use ratatui :: { backend :: CrosstermBackend , style :: { Color , Modifier , Style as TuiStyle } , text :: { Line , Span } , Terminal , } , use std :: io , use std :: path :: Path , use std :: time :: { Duration , Instant } , use crate :: ui :: format_timestamp 
- **Types & Enums**:
  ```rust
  pub struct InspectSentencesParams
  ```
- **Public Functions & Signatures**:
  ```rust
  fn inspect_sentences (p : InspectSentencesParams < '_ >) -> Result < () >
  ```

### `src/ui/kit/chrome.rs` (Role: tui, Lines: 157)
- **Responsibility**: Core tui logic in src/ui/kit/chrome.rs
- **Imports**: use ratatui :: { layout :: { Alignment , Constraint , Direction , Layout , Rect } , style :: { Color , Modifier , Style } , text :: { Line , Span } , widgets :: { Block , BorderType , Borders , Paragraph } , Frame , } , use unicode_segmentation :: UnicodeSegmentation , use unicode_width :: UnicodeWidthStr , use crate :: ui :: theme :: Theme 
- **Types & Enums**:
  ```rust
  pub struct HeaderPill
  ```
- **Public Functions & Signatures**:
  ```rust
  fn new (label : impl Into < String > , color : Color) -> Self
  fn render_too_small (frame : & mut Frame < '_ > , area : Rect) -> bool
  fn render_header (frame : & mut Frame < '_ > , area : Rect , brand : & str , subtitle : & str , pills : & [HeaderPill] ,)
  fn render_footer (frame : & mut Frame < '_ > , area : Rect , status : & str , status_color : Color , hints : & [(& str , & str)] ,)
  fn centered_rect (area : Rect , width_pct : u16 , max_width : u16 , height : u16) -> Rect
  fn truncate_width (text : & str , max_width : usize) -> String
  fn pad_width (text : & str , width : usize) -> String
  ```

### `src/ui/kit/input.rs` (Role: tui, Lines: 235)
- **Responsibility**: Core tui logic in src/ui/kit/input.rs
- **Imports**: use anyhow :: Result , use crossterm :: event :: { self , Event , KeyCode , KeyEventKind , KeyModifiers } , use ratatui :: { backend :: CrosstermBackend , layout :: { Alignment , Constraint , Direction , Layout } , style :: { Modifier , Style } , text :: { Line , Span } , widgets :: { Block , BorderType , Borders , Clear , Paragraph , Wrap } , Frame , Terminal , } , use std :: io , use std :: time :: Duration , use super :: chrome :: { centered_rect , render_too_small } , use super :: TerminalGuard , use crate :: ui :: theme :: Theme 
- **Types & Enums**:
  ```rust
  pub struct ConfirmSpec
  pub struct TextSpec
  ```
- **Public Functions & Signatures**:
  ```rust
  fn run_confirm (spec : & ConfirmSpec < '_ >) -> Result < bool >
  fn render_confirm (frame : & mut Frame < '_ > , spec : & ConfirmSpec < '_ > , yes_selected : bool)
  fn run_text_input (spec : & TextSpec < '_ >) -> Result < Option < String > >
  fn render_text_input (frame : & mut Frame < '_ > , spec : & TextSpec < '_ > , value : & str)
  ```

### `src/ui/kit/multi.rs` (Role: tui, Lines: 313)
- **Responsibility**: Core tui logic in src/ui/kit/multi.rs
- **Imports**: use anyhow :: Result , use crossterm :: event :: { self , Event , KeyCode , KeyEvent , KeyEventKind , KeyModifiers } , use ratatui :: { backend :: CrosstermBackend , layout :: { Constraint , Direction , Layout } , style :: { Color , Modifier , Style } , text :: { Line , Span } , widgets :: { Block , BorderType , Borders , Paragraph } , Frame , Terminal , } , use std :: io , use std :: time :: Duration , use super :: chrome :: { pad_width , render_footer , render_header , render_too_small , truncate_width , HeaderPill , } , use super :: TerminalGuard , use crate :: ui :: theme :: Theme 
- **Types & Enums**:
  ```rust
  pub struct MultiSelectItem
  pub struct MultiSelectSpec
  pub struct MultiSelectState
  ```
- **Public Functions & Signatures**:
  ```rust
  fn new (label : impl Into < String > , meta : impl Into < String > , meta_color : Color) -> Self
  fn new (len : usize) -> Self
  fn refilter (& mut self , items : & [MultiSelectItem])
  fn handle_key (& mut self , key : KeyEvent , items : & mut [MultiSelectItem]) -> Option < bool >
  fn run_multi_select (spec : & mut MultiSelectSpec < '_ >) -> Result < Option < Vec < usize > > >
  fn render_multi (frame : & mut Frame < '_ > , spec : & MultiSelectSpec < '_ > , state : & mut MultiSelectState ,)
  ```

### `src/ui/kit/select.rs` (Role: tui, Lines: 334)
- **Responsibility**: Core tui logic in src/ui/kit/select.rs
- **Imports**: use anyhow :: Result , use crossterm :: event :: { self , Event , KeyCode , KeyEventKind , KeyModifiers } , use ratatui :: { backend :: CrosstermBackend , layout :: { Constraint , Direction , Layout } , style :: { Color , Modifier , Style } , text :: { Line , Span } , widgets :: { Block , BorderType , Borders , Clear , Paragraph } , Frame , Terminal , } , use std :: io , use std :: time :: Duration , use super :: chrome :: { centered_rect , pad_width , render_too_small , truncate_width } , use super :: TerminalGuard , use crate :: ui :: theme :: Theme 
- **Types & Enums**:
  ```rust
  pub struct SelectItem
  pub struct SelectSpec
  ```
- **Public Functions & Signatures**:
  ```rust
  fn simple (label : impl Into < String >) -> Self
  fn with_badge (mut self , badge : impl Into < String > , color : Color) -> Self
  fn with_detail (mut self , detail : impl Into < String >) -> Self
  fn with_disabled (mut self , disabled : bool) -> Self
  fn run_select (spec : & SelectSpec < '_ >) -> Result < Option < usize > >
  fn run_select_live < F > (spec : & SelectSpec < '_ > , mut on_tick : F) -> Result < Option < usize > > where F : FnMut (& mut SelectItem) ,
  fn render_select (frame : & mut Frame < '_ > , spec : & SelectSpec < '_ > , selected : usize , scroll : & mut usize ,)
  ```

### `src/ui/kit.rs` (Role: tui, Lines: 104)
- **Responsibility**: Core tui logic in src/ui/kit.rs
- **Imports**: use anyhow :: Result , use crossterm :: { cursor :: Show , execute , terminal :: { disable_raw_mode , enable_raw_mode , EnterAlternateScreen , LeaveAlternateScreen } , } , use std :: io , pub use chrome :: { centered_rect , pad_width , render_footer , render_header , render_too_small , truncate_width , HeaderPill , } , pub use input :: { run_confirm , run_text_input , ConfirmSpec , TextSpec } , pub use multi :: { run_multi_select , MultiSelectItem , MultiSelectSpec } , pub use select :: { run_select , run_select_live , SelectItem , SelectSpec } 
- **Types & Enums**:
  ```rust
  pub struct TerminalGuard
  pub struct Scroll
  ```
- **Public Functions & Signatures**:
  ```rust
  fn new () -> Result < Self >
  fn move_by (& mut self , forward : bool , page : bool)
  fn draw (& mut self , frame : & mut ratatui :: Frame < '_ > , area : ratatui :: layout :: Rect , body : ratatui :: widgets :: Paragraph < '_ > ,)
  fn panel (title : impl Into < String > , active : bool) -> ratatui :: widgets :: Block < 'static >
  fn read_key () -> Result < Option < crossterm :: event :: KeyCode > >
  ```

### `src/ui/picker/render.rs` (Role: tui, Lines: 265)
- **Responsibility**: Core tui logic in src/ui/picker/render.rs
- **Imports**: use ratatui :: { layout :: { Constraint , Direction , Layout , Rect } , style :: { Color , Modifier , Style } , text :: { Line , Span } , widgets :: { Block , Borders , Paragraph } , Frame , } , use super :: state :: { FileSelectorState , SelectableFile } 
- **Public Functions & Signatures**:
  ```rust
  fn render_selector (frame : & mut Frame < '_ > , state : & FileSelectorState) -> usize
  ```

### `src/ui/picker/selector.rs` (Role: tui, Lines: 85)
- **Responsibility**: Core tui logic in src/ui/picker/selector.rs
- **Imports**: use anyhow :: { bail , Result } , use crossterm :: { cursor :: Show , event :: { self , Event , KeyEventKind } , execute , terminal :: { disable_raw_mode , enable_raw_mode , EnterAlternateScreen , LeaveAlternateScreen } , } , use ratatui :: { backend :: CrosstermBackend , Terminal } , use std :: io , use std :: path :: PathBuf , use std :: time :: Duration , use super :: render :: render_selector , use super :: state :: { FileSelectorState , SelectableFile , SelectorAction } 
- **Public Functions & Signatures**:
  ```rust
  fn run_file_selector (title : impl Into < String > , items : Vec < SelectableFile > , multi : bool ,) -> Result < Vec < PathBuf > >
  ```

### `src/ui/picker/state.rs` (Role: tui, Lines: 335)
- **Responsibility**: Core tui logic in src/ui/picker/state.rs
- **Imports**: use crossterm :: event :: { KeyCode , KeyEvent , KeyModifiers } , use std :: collections :: HashSet , use std :: path :: PathBuf 
- **Types & Enums**:
  ```rust
  pub enum SubtitleStatus
  pub struct SelectableFile
  pub enum SelectorAction
  pub enum CategoryFilter
  pub struct FileSelectorState
  ```
- **Public Functions & Signatures**:
  ```rust
  fn priority (self) -> u8
  fn next (self) -> Self
  fn label (self) -> & 'static str
  fn matches (self , item : & SelectableFile) -> bool
  fn new (title : impl Into < String > , items : Vec < SelectableFile > , multi : bool) -> Self
  fn recompute_filter (& mut self)
  fn toggle_and_advance (& mut self)
  fn toggle_and_retreat (& mut self)
  fn ensure_cursor_visible (& mut self , visible_height : usize)
  fn handle_key (& mut self , key : KeyEvent , visible_height : usize) -> SelectorAction
  fn build_result (self) -> Vec < PathBuf >
  ```

### `src/ui/picker.rs` (Role: tui, Lines: 342)
- **Responsibility**: Core tui logic in src/ui/picker.rs
- **Imports**: use anyhow :: Result , use indicatif :: { ProgressBar , ProgressStyle } , use std :: path :: { Path , PathBuf } , use walkdir :: WalkDir , pub use selector :: run_file_selector , pub use state :: { SelectableFile , SubtitleStatus } , use super :: helpers :: natural_cmp 
- **Public Functions & Signatures**:
  ```rust
  fn is_hidden_or_ignored_entry (entry : & walkdir :: DirEntry) -> bool
  fn discover_media_files (allowed_exts : & [& str] , spinner_msg : & str) -> Result < Vec < PathBuf > >
  fn select_media_file () -> Result < PathBuf >
  fn select_media_files () -> Result < Vec < PathBuf > >
  fn select_bundle_source_files () -> Result < Vec < PathBuf > >
  ```

### `src/ui/prompts.rs` (Role: tui, Lines: 192)
- **Responsibility**: Core tui logic in src/ui/prompts.rs
- **Imports**: use anyhow :: Result , use super :: kit :: { run_select , SelectItem , SelectSpec } , use super :: theme :: Theme , use super :: SessionMode 
- **Types & Enums**:
  ```rust
  pub struct CodexDisabledInfo
  ```
- **Public Functions & Signatures**:
  ```rust
  fn select_session_mode (i1_count : usize , single_word_count : usize , known_lines_count : usize ,) -> Result < SessionMode >
  fn ask_next_batch (next_batch : usize , total_batches : usize , remaining_lines : usize ,) -> Result < bool >
  fn select_sense (senses : & [String] , target_word : & str) -> Result < Option < String > >
  fn format_reset_countdown (resets_at : Option < i64 >) -> String
  fn choose_provider (pending : & [u32] , codex_disabled : Option < & CodexDisabledInfo > ,) -> Option < crate :: preparation :: Provider >
  ```

### `src/ui/queue/render.rs` (Role: tui, Lines: 382)
- **Responsibility**: Core tui logic in src/ui/queue/render.rs
- **Imports**: use ratatui :: { layout :: { Constraint , Direction , Layout , Rect } , style :: { Modifier , Style } , text :: { Line , Span } , widgets :: { Block , BorderType , Borders , Paragraph , Wrap } , Frame , } , use crate :: ui :: helpers :: format_timestamp , use crate :: ui :: kit :: { pad_width , render_footer , render_header , render_too_small , truncate_width , HeaderPill , } , use crate :: ui :: theme :: Theme , use super :: state :: { format_offset , QueueBrowserState , QueueFocus , QueueWord , WordStatus } 
- **Public Functions & Signatures**:
  ```rust
  fn render_queue_browser (frame : & mut Frame < '_ > , state : & mut QueueBrowserState ,) -> (usize , usize)
  ```

### `src/ui/queue/state.rs` (Role: tui, Lines: 377)
- **Responsibility**: Core tui logic in src/ui/queue/state.rs
- **Imports**: use crossterm :: event :: { KeyCode , KeyEvent , KeyModifiers } , use std :: collections :: HashSet , use crate :: nlp :: JapaneseTokenizer , use crate :: srt :: SubtitleSentence , use super :: words :: build_word_lists , pub use super :: words :: { filter_window_lines , format_offset , pick_initial_line } 
- **Types & Enums**:
  ```rust
  pub enum QueueFocus
  pub enum WordStatus
  pub struct QueueWord
  pub struct WindowLine
  pub enum QueueAction
  pub struct QueueViewMeta
  pub struct QueueCursor
  pub struct WordFilterContext
  pub struct QueueBrowserState
  ```
- **Public Functions & Signatures**:
  ```rust
  fn sort_rank (self) -> u8
  fn tag (self) -> & 'static str
  fn visible_words (& self , show_all_tokens : bool) -> & [QueueWord]
  fn build_with_cursor (meta : QueueViewMeta , subs : & [SubtitleSentence] , tokenizer : & JapaneseTokenizer , filters : & WordFilterContext < '_ > , resume : & QueueCursor ,) -> Self
  fn to_cursor (& self) -> QueueCursor
  fn refresh_lines (& mut self , subs : & [SubtitleSentence] , tokenizer : & JapaneseTokenizer , filters : & WordFilterContext < '_ > , preferred_sub : Option < usize > ,)
  fn current_line (& self) -> Option < & WindowLine >
  fn current_words (& self) -> & [QueueWord]
  fn current_word (& self) -> Option < & QueueWord >
  fn adjust_window (& mut self , expand : bool) -> bool
  fn handle_key (& mut self , key : KeyEvent) -> QueueAction
  fn sync_scroll (& mut self , line_height : usize , word_height : usize)
  ```

### `src/ui/queue/words.rs` (Role: tui, Lines: 121)
- **Responsibility**: Core tui logic in src/ui/queue/words.rs
- **Imports**: use std :: collections :: HashSet , use crate :: nlp :: TokenInfo , use crate :: srt :: SubtitleSentence , use super :: state :: { QueueWord , WindowLine , WordFilterContext , WordStatus } 
- **Public Functions & Signatures**:
  ```rust
  fn cue_offset_ms (start_ms : u64 , end_ms : u64 , ts_ms : u64) -> i64
  fn format_offset (offset_ms : i64) -> String
  fn filter_window_lines (subs : & [SubtitleSentence] , ts_ms : u64 , window_ms : u64 ,) -> Vec < WindowLine >
  fn pick_initial_line (lines : & [WindowLine]) -> usize
  ```

### `src/ui/queue.rs` (Role: tui, Lines: 105)
- **Responsibility**: Core tui logic in src/ui/queue.rs
- **Imports**: use anyhow :: Result , use crossterm :: event :: { self , Event , KeyCode , KeyEventKind } , use ratatui :: { backend :: CrosstermBackend , Terminal } , use std :: io , use std :: path :: Path , use std :: process :: Child , use std :: time :: Duration , use crate :: media :: MediaExtractor , use crate :: nlp :: JapaneseTokenizer , use crate :: srt :: SubtitleSentence , use crate :: ui :: kit :: TerminalGuard , use render :: render_queue_browser , pub use state :: { QueueAction , QueueBrowserState , QueueCursor , QueueViewMeta , WordFilterContext } 
- **Types & Enums**:
  ```rust
  pub struct QueueBrowserContext
  ```
- **Public Functions & Signatures**:
  ```rust
  fn run_queue_browser (state : & mut QueueBrowserState , ctx : & QueueBrowserContext < '_ > ,) -> Result < QueueAction >
  ```

### `src/ui/reports.rs` (Role: tui, Lines: 371)
- **Responsibility**: Core tui logic in src/ui/reports.rs
- **Imports**: use super :: { helpers :: format_timestamp , kit , theme :: Theme } , use crate :: reports :: { self , ReportEntry } , use anyhow :: Result , use crossterm :: event :: KeyCode , use ratatui :: { backend :: CrosstermBackend , layout :: { Constraint , Layout , Rect } , style :: Style , text :: Line , widgets :: { Paragraph , Wrap } , Frame , Terminal , } 
- **Public Functions & Signatures**:
  ```rust
  fn run () -> Result < () >
  ```

### `src/ui/tests.rs` (Role: tui, Lines: 161)
- **Responsibility**: Core tui logic in src/ui/tests.rs
- **Imports**: use super :: helpers :: natural_cmp , use super :: picker :: is_hidden_or_ignored_entry , use super :: picker :: state :: SubtitleStatus , use walkdir :: WalkDir 

### `src/ui/theme.rs` (Role: tui, Lines: 50)
- **Responsibility**: Core tui logic in src/ui/theme.rs
- **Imports**: use ratatui :: style :: { Color , Modifier , Style } 
- **Types & Enums**:
  ```rust
  pub struct Theme
  ```
- **Public Functions & Signatures**:
  ```rust
  fn pill (bg : Color) -> Style
  fn title (focused : bool) -> Style
  fn border (focused : bool) -> Style
  fn key_style () -> Style
  fn desc_style () -> Style
  ```

### `src/ui/tui_tests.rs` (Role: tui, Lines: 122)
- **Responsibility**: Core tui logic in src/ui/tui_tests.rs
- **Imports**: use crossterm :: event :: { KeyCode , KeyEvent , KeyModifiers } , use ratatui :: { backend :: TestBackend , Terminal } , use super :: home :: { render :: render_home , HomeStats } , use super :: kit :: input :: { render_confirm , render_text_input , ConfirmSpec , TextSpec } , use super :: kit :: multi :: { render_multi , MultiSelectItem , MultiSelectSpec , MultiSelectState } , use super :: kit :: select :: { render_select , SelectItem , SelectSpec } , use super :: theme :: Theme 

### `src/ui.rs` (Role: tui, Lines: 113)
- **Responsibility**: Core tui logic in src/ui.rs
- **Imports**: pub use helpers :: * , pub use inspector :: InspectSentencesParams , use anyhow :: Result , use std :: path :: PathBuf 
- **Types & Enums**:
  ```rust
  pub enum SessionMode
  pub struct TerminalUi
  ```
- **Public Functions & Signatures**:
  ```rust
  fn print_banner ()
  fn select_media_file () -> Result < PathBuf >
  fn select_media_files () -> Result < Vec < PathBuf > >
  fn select_bundle_source_files () -> Result < Vec < PathBuf > >
  fn bootstrap_known_words (vocab_items : & [(String , usize , String)]) -> Result < Vec < String > >
  fn bootstrap_ignored_names (vocab_items : & [(String , usize , String)]) -> Result < Vec < String > >
  fn select_session_mode (i1_count : usize , single_word_count : usize , known_lines_count : usize ,) -> Result < SessionMode >
  fn ask_next_batch (next_batch : usize , total_batches : usize , remaining_lines : usize ,) -> Result < bool >
  fn select_sense (senses : & [String] , target_word : & str) -> Result < Option < String > >
  fn inspect_sentences (p : inspector :: InspectSentencesParams < '_ >) -> Result < () >
  fn manage_known_words (words : & [(String , String)]) -> Result < Vec < String > >
  fn manage_ignored_words (words : & [(String , String)]) -> Result < Vec < String > >
  fn manage_mined_words (words : & [(String , String)]) -> Result < Vec < String > >
  fn show_config (cfg : & crate :: config :: AppConfig)
  async fn run_explorer (p : explorer :: ExplorerParams < '_ > ,) -> Result < Vec < crate :: miner :: CandidateSentence > >
  fn configure_interactive (cfg : & mut crate :: config :: AppConfig) -> Result < () >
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

//! Tauri command 层。
//!
//! 刻意保持极薄：每个 command 就是「取状态 → 调一次 jp-corpus → 返回」。
//! 业务逻辑一律留在 `jp-corpus` / `jp-tokenizer` 里，那两层可以离线测试，
//! 而 command 层测不了（需要 Tauri 运行时）。**能测的东西不要放进测不了的层。**

use jp_corpus::{
    Album, Collaborator, Credit, KwicHit, KwicQuery, LyricHit, LyricLine, Overview,
    CollabEdge, DirectoryEntry, PersonSummary, PersonWork, TimelineRelease, PlayEvent, PlayedTrack, QuickSearchResults, Track, WordFrequency, WordInCorpus,
    YearStats,
};
use jp_api::Command as _;
use serde::Serialize;
use tauri::{Emitter, Manager, State};

use crate::state::AppState;

/// 前端能看懂的错误。
///
/// `anyhow::Error` 不能 `Serialize`，而且直接把内部错误抛给前端也不合适。
/// 这里统一转成一条消息——真正的诊断信息打到 stderr。
#[derive(Debug, Serialize)]
pub struct CommandError {
    message: String,
}

impl From<anyhow::Error> for CommandError {
    fn from(err: anyhow::Error) -> Self {
        crate::log::error(format!("command: {err:?}"));
        Self {
            // `{:#}` 把整条 anyhow 链拼出来。只用 `to_string()` 的话界面上只剩最外层
            // 那句——「下载失败：<地址>」，而真正有用的「Peer disconnected」被盖掉了，
            // 用户和我都只能靠猜。
            message: format!("{err:#}"),
        }
    }
}

impl From<rusqlite::Error> for CommandError {
    fn from(err: rusqlite::Error) -> Self {
        crate::log::error(format!("command: {err:?}"));
        Self {
            message: err.to_string(),
        }
    }
}

type CmdResult<T> = Result<T, CommandError>;

#[tauri::command]
pub async fn export_library_package(
    state: State<'_, AppState>,
    path: String,
) -> CmdResult<jp_library::portable::ExportReport> {
    let database = state.db_path.clone();
    let report = tauri::async_runtime::spawn_blocking(move || {
        jp_library::portable::export(&database, &[], std::path::Path::new(&path))
    })
    .await
    .map_err(anyhow::Error::from)??;
    Ok(report)
}

#[tauri::command]
pub async fn import_library_package(path: String) -> CmdResult<String> {
    let installed = tauri::async_runtime::spawn_blocking(move || -> anyhow::Result<_> {
        let parent = crate::library_root::default_data_dir().with_file_name("JPOP Corpus Libraries");
        std::fs::create_dir_all(&parent)?;
        let folder = jp_library::portable::import(std::path::Path::new(&path), &parent)?;
        crate::library_root::remember(Some(&folder))?;
        Ok(folder.to_string_lossy().into_owned())
    })
    .await
    .map_err(anyhow::Error::from)??;
    Ok(installed)
}

// ────────────────────────────── 曲库 ──────────────────────────────

#[tauri::command(async)]
pub fn list_tracks(state: State<'_, AppState>, limit: Option<i64>) -> CmdResult<Vec<Track>> {
    Ok(state.corpus().tracks(limit.unwrap_or(1000))?)
}

#[tauri::command(async)]
pub fn get_track(state: State<'_, AppState>, song_id: String) -> CmdResult<Option<Track>> {
    Ok(jp_api::library::GetTrack::run(&state.corpus(), jp_api::library::TrackArgs { song_id })?)
}

#[tauri::command(async)]
pub fn list_albums(
    state: State<'_, AppState>,
    artist_key: Option<String>,
    limit: Option<i64>,
) -> CmdResult<Vec<Album>> {
    Ok(state
        .corpus()
        .albums(artist_key.as_deref(), limit.unwrap_or(500))?)
}

#[tauri::command(async)]
pub fn album_tracks(state: State<'_, AppState>, album_id: i64) -> CmdResult<Vec<Track>> {
    Ok(state.corpus().album_tracks(album_id)?)
}

#[tauri::command(async)]
pub fn track_credits(state: State<'_, AppState>, song_id: String) -> CmdResult<Vec<Credit>> {
    Ok(state.corpus().credits_for_track(&song_id)?)
}

#[tauri::command(async)]
pub fn people_by_role(
    state: State<'_, AppState>,
    role: String,
    limit: Option<i64>,
) -> CmdResult<Vec<PersonSummary>> {
    Ok(state.corpus().people_by_role(&role, limit.unwrap_or(200))?)
}

#[tauri::command(async)]
pub fn people_directory(state: State<'_, AppState>) -> CmdResult<Vec<DirectoryEntry>> {
    Ok(state.corpus().people_directory()?)
}

#[tauri::command(async)]
pub fn person_works(state: State<'_, AppState>, person_id: i64) -> CmdResult<Vec<PersonWork>> {
    Ok(state.corpus().person_works(person_id)?)
}

#[tauri::command(async)]
pub fn timeline_releases(state: State<'_, AppState>) -> CmdResult<Vec<TimelineRelease>> {
    Ok(state.corpus().timeline_releases()?)
}

#[tauri::command(async)]
pub fn collaboration_edges(state: State<'_, AppState>) -> CmdResult<Vec<CollabEdge>> {
    Ok(state.corpus().collaboration_edges()?)
}

#[tauri::command(async)]
pub fn works_by_person(state: State<'_, AppState>, person_id: i64) -> CmdResult<Vec<Track>> {
    Ok(state.corpus().works_by_person(person_id)?)
}

#[tauri::command(async)]
pub fn collaborators(
    state: State<'_, AppState>,
    person_id: i64,
    limit: Option<i64>,
) -> CmdResult<Vec<Collaborator>> {
    Ok(state
        .corpus()
        .collaborators(person_id, limit.unwrap_or(50))?)
}

// ────────────────────────────── 乐队成员 ──────────────────────────────
//
// 规则见 `jp_corpus::members`：一首歌属于谁只看演唱署名，成员关系不改变归属；
// 你手动加的、确认的、否掉的，刮削永远不覆盖。

/// 全库的成员关系（资料库左栏分组、关系网一次拿全）
#[tauri::command(async)]
pub fn memberships(state: State<'_, AppState>) -> CmdResult<Vec<jp_corpus::members::Membership>> {
    Ok(jp_corpus::members::all(state.corpus().connection())?)
}

/// 一个乐队的成员
#[tauri::command(async)]
pub fn band_members(state: State<'_, AppState>, person_id: i64) -> CmdResult<Vec<jp_corpus::members::Membership>> {
    Ok(jp_corpus::members::members_of(state.corpus().connection(), person_id)?)
}

/// 一个人待过的乐队
#[tauri::command(async)]
pub fn bands_of(state: State<'_, AppState>, person_id: i64) -> CmdResult<Vec<jp_corpus::members::Membership>> {
    Ok(jp_corpus::members::bands_of(state.corpus().connection(), person_id)?)
}

/// 手动加 / 改一条成员关系。成员可以给 id（库里已有的人），也可以给名字（没署过名的，比如鼓手）
#[tauri::command(async)]
pub fn membership_put(
    state: State<'_, AppState>,
    band_id: i64,
    member_id: Option<i64>,
    member_name: Option<String>,
    part: String,
    joined: String,
    left_at: String,
) -> CmdResult<jp_corpus::members::PutOutcome> {
    Ok(jp_library::people::membership_put(state.corpus().connection(), band_id, member_id, member_name, &part, &joined, &left_at)?)
}

/// 确认一条推测
#[tauri::command(async)]
pub fn membership_confirm(
    state: State<'_, AppState>,
    band_id: i64,
    member_id: i64,
) -> CmdResult<jp_corpus::members::PutOutcome> {
    Ok(jp_corpus::members::put(state.corpus().connection(), band_id, member_id, "", "", "", "confirmed")?)
}

/// 否掉一条关系或推测。之后刮削、推测都不会再把它加回来
#[tauri::command(async)]
pub fn membership_reject(state: State<'_, AppState>, band_id: i64, member_id: i64) -> CmdResult<()> {
    Ok(jp_corpus::members::reject(state.corpus().connection(), band_id, member_id)?)
}

/// 推测出来、还没确认的成员。写的歌至少 3 首、八成以上给同一个乐队
#[tauri::command(async)]
pub fn membership_suggestions(
    state: State<'_, AppState>,
) -> CmdResult<Vec<jp_corpus::members::MembershipSuggestion>> {
    Ok(jp_corpus::members::suggestions(state.corpus().connection(), 3, 0.8)?)
}

/// 一首歌的全部歌词行，带分词。整首歌只发 2 次查询。
#[tauri::command(async)]
pub fn lyrics(state: State<'_, AppState>, song_id: String) -> CmdResult<Vec<LyricLine>> {
    Ok(state.corpus().lyrics(&song_id)?)
}

/// 歌词可选的字体：本机装的（DirectWrite），项目自带的（`assets/fonts`），用户导入过的文件。
///
/// 字体文件要让界面按文件加载，这里逐个放行进 asset 协议（只放行这几个文件，不放行目录）。
/// 本机字体列不出来（非常少见）不算失败：照样给出字体文件，原因放进 `problems`。
#[tauri::command(async)]
pub fn fonts_catalog<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: State<'_, AppState>,
    imported: Vec<String>,
) -> CmdResult<crate::fonts::FontCatalog> {
    use tauri::Manager;
    let mut problems = Vec::new();
    let installed = crate::fonts::installed_fonts().unwrap_or_else(|err| {
        problems.push(format!("列不出本机字体：{err:#}"));
        Vec::new()
    });
    let root = state
        .db_path
        .parent()
        .map(std::path::Path::to_path_buf)
        .unwrap_or_default();
    let (files, file_problems) =
        crate::fonts::font_files(&root.join("assets").join("fonts"), &imported);
    problems.extend(file_problems);
    let scope = app.asset_protocol_scope();
    for file in &files {
        if let Err(err) = scope.allow_file(&file.path) {
            problems.push(format!("{}：放行失败（{err}）", file.path));
        }
    }
    Ok(crate::fonts::FontCatalog {
        installed,
        files,
        problems,
    })
}

/// 导入字体压缩包：把里面的字体解到语料库目录的 `fonts/<包名>/`，返回解出来的文件，界面再当普通导入字体记住
#[tauri::command]
pub async fn fonts_import_archive<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    path: String,
) -> CmdResult<Vec<String>> {
    blocking(app, move |state| {
        let root = state
            .db_path
            .parent()
            .map(std::path::Path::to_path_buf)
            .unwrap_or_default();
        let files = crate::fonts::extract_font_archive(std::path::Path::new(&path), &root.join("fonts"))?;
        Ok(files.into_iter().map(|p| p.display().to_string()).collect())
    })
    .await
}

/// 一行歌词的振假名：要注音的那几段在 `text` 里的位置（按字符数）
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LineFurigana {
    pub utterance_id: i64,
    pub rubies: Vec<jp_tokenizer::furigana::Ruby>,
}

/// 整首歌的振假名。和 Python 版 `_furigana_tokens` 一样现场用 Sudachi（SplitMode C）分词取读音，
/// 全部 8443 行两种模式逐段对过账。一行约 0.02 ms，不入库。
///
/// 上面再盖两层（#63，见 `jp_corpus::ruby`）：用户改过的读音（按写法，分出来的词正好是这个写法时）
/// 最优先，其次是源文件自带的注音。两层都没有的行和以前逐段相同。
#[tauri::command(async)]
pub fn lyrics_furigana(
    state: State<'_, AppState>,
    song_id: String,
    mode: jp_tokenizer::furigana::FuriganaMode,
) -> CmdResult<Vec<LineFurigana>> {
    let analyzer = state
        .analyzer()
        .ok_or_else(|| anyhow::anyhow!(crate::tokenizer::no_dictionary("振假名")))?;
    let corpus = state.corpus();
    let lines = corpus.lyrics(&song_id)?;
    let rules = jp_corpus::ruby::rules_for_song(corpus.connection(), &song_id)?;
    let sources = source_rubies(corpus.connection(), &song_id)?;
    drop(corpus);
    let mut out = Vec::with_capacity(lines.len());
    for line in lines {
        let tokens = analyzer.analyze(&line.text)?;
        let extra = sources.get(&line.utterance_id).map(Vec::as_slice).unwrap_or_default();
        out.push(LineFurigana {
            utterance_id: line.utterance_id,
            rubies: jp_tokenizer::furigana::line_rubies(&line.text, &tokens, mode, &rules, extra),
        });
    }
    Ok(out)
}

/// 源文件自带的注音（`line_ruby`），按行分好。FFI 的 `lyricsFurigana` 也用同样的做法。
fn source_rubies(
    conn: &rusqlite::Connection,
    song_id: &str,
) -> anyhow::Result<std::collections::HashMap<i64, Vec<jp_tokenizer::furigana::Ruby>>> {
    let mut sources: std::collections::HashMap<i64, Vec<jp_tokenizer::furigana::Ruby>> = std::collections::HashMap::new();
    for r in jp_corpus::ruby::for_song(conn, song_id)? {
        sources.entry(r.utterance_id).or_default().push(jp_tokenizer::furigana::Ruby {
            start: r.char_start.max(0) as usize,
            end: r.char_end.max(0) as usize,
            reading: r.reading,
        });
    }
    Ok(sources)
}

/// 这几行歌词的词级时间（逐字歌词、手动校准）。词云点歌「从关键词开始放」用。
#[tauri::command(async)]
pub fn word_timings(
    state: State<'_, AppState>,
    utterance_ids: Vec<i64>,
) -> CmdResult<Vec<jp_corpus::word_timing::WordTiming>> {
    Ok(state.corpus().word_timings(&utterance_ids)?)
}

/// 手动校准：这一行第 `char_start..char_end` 个字从 `start_sec` 开始唱。存进库，以后每次都从这里放。
#[tauri::command(async)]
pub fn word_time_set(
    state: State<'_, AppState>,
    utterance_id: i64,
    char_start: i64,
    char_end: i64,
    start_sec: f64,
) -> CmdResult<()> {
    Ok(state.corpus().set_word_time(utterance_id, char_start, char_end, start_sec)?)
}

/// 撤掉一处手动校准。
#[tauri::command(async)]
pub fn word_time_clear(state: State<'_, AppState>, utterance_id: i64, char_start: i64) -> CmdResult<()> {
    Ok(state.corpus().clear_word_time(utterance_id, char_start)?)
}

/// 词云合并异体写法用：每个词元的正规化写法和读音。没装分词词典就返回空表（词云照常显示，只是不合并）。
#[tauri::command]
pub async fn lemma_forms<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    lemmas: Vec<String>,
) -> CmdResult<Vec<jp_tokenizer::LemmaForm>> {
    // 几百个词各分一次，几十毫秒；放阻塞线程池，别占主线程
    blocking(app, move |state| Ok(state.analyzer().map(|a| a.lemma_forms(&lemmas)).unwrap_or_default())).await
}

// ────────────────────────────── 检索 ──────────────────────────────

#[tauri::command]
pub async fn kwic<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    query: KwicQuery,
) -> CmdResult<Vec<KwicHit>> {
    // 常见词一查几千条，「只看日文」时还得全部建好再筛，放进阻塞线程池，不占主线程
    blocking(app, move |state| state.corpus().kwic(&query)).await
}

// ────────────────────────────── 分析与定位 ──────────────────────────────
//
// 规则全在 jp-corpus 的 analysis / segments / subcorpus 里；macOS 客户端经 jp-ffi 调的是同一组函数。

/// 一首歌每行在音频里的区间（行级）
#[tauri::command(async)]
pub fn line_spans(state: State<'_, AppState>, song_id: String) -> CmdResult<Vec<jp_corpus::segments::LineSpan>> {
    Ok(state.corpus().line_spans(&song_id)?)
}

/// 这首歌里这个写法现在用的读音规则，见 jp-api 的 `GetReadingRule`
#[tauri::command(async)]
pub fn reading_rule(
    state: State<'_, AppState>,
    song_id: String,
    surface: String,
) -> CmdResult<Option<jp_corpus::ruby::ReadingRule>> {
    Ok(jp_api::ruby::GetReadingRule::run(&state.corpus(), jp_api::ruby::ReadingRuleArgs { song_id, surface })?)
}

/// 改读音
#[tauri::command(async)]
pub fn reading_rule_set(
    state: State<'_, AppState>,
    song_id: String,
    surface: String,
    reading: String,
    whole_library: Option<bool>,
) -> CmdResult<jp_corpus::ruby::ReadingRule> {
    Ok(jp_api::ruby::SetReadingRule::run(
        &state.corpus(),
        jp_api::ruby::SetReadingRuleArgs { song_id, surface, reading, whole_library: whole_library.unwrap_or(false) },
    )?)
}

/// 恢复自动注音
#[tauri::command(async)]
pub fn reading_rule_clear(
    state: State<'_, AppState>,
    song_id: String,
    surface: String,
) -> CmdResult<Option<jp_corpus::ruby::ReadingRule>> {
    Ok(jp_api::ruby::ClearReadingRule::run(&state.corpus(), jp_api::ruby::ReadingRuleArgs { song_id, surface })?)
}

/// 循环区间（含记住的微调），见 jp-api 的 `GetLoopRegion`
#[tauri::command(async)]
pub fn loop_region(
    state: State<'_, AppState>,
    first_utterance_id: i64,
    last_utterance_id: i64,
) -> CmdResult<Option<jp_corpus::segments::LoopRegion>> {
    Ok(jp_api::library::GetLoopRegion::run(
        &state.corpus(),
        jp_api::library::LoopRegionArgs { first_utterance_id, last_utterance_id },
    )?)
}

/// 记住循环区间的微调
#[tauri::command(async)]
pub fn loop_adjust_set(
    state: State<'_, AppState>,
    first_utterance_id: i64,
    last_utterance_id: i64,
    start_delta_ms: i64,
    end_delta_ms: i64,
) -> CmdResult<Option<jp_corpus::segments::LoopRegion>> {
    Ok(jp_api::library::SetLoopAdjust::run(
        &state.corpus(),
        jp_api::library::LoopAdjustArgs { first_utterance_id, last_utterance_id, start_delta_ms, end_delta_ms },
    )?)
}

/// 以某一行为中心、前后各扩几行的试听区间。没有时间戳时是 null
#[tauri::command(async)]
pub fn listen_window(
    state: State<'_, AppState>,
    utterance_id: i64,
    before: Option<usize>,
    after: Option<usize>,
) -> CmdResult<Option<jp_corpus::segments::ListenWindow>> {
    Ok(state
        .corpus()
        .listen_window(utterance_id, before.unwrap_or(0), after.unwrap_or(0))?)
}

#[tauri::command(async)]
pub fn corpus_snapshot(state: State<'_, AppState>) -> CmdResult<jp_corpus::analysis::CorpusSnapshot> {
    Ok(state.corpus().snapshot()?)
}

/// 重复感知的词频（两种计数单位都给）
#[tauri::command]
pub async fn corpus_frequency<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    query: jp_corpus::analysis::FrequencyQuery,
) -> CmdResult<jp_corpus::analysis::FrequencyResult> {
    blocking(app, move |state| state.corpus().frequency(&query)).await
}

#[tauri::command]
pub async fn collocations<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    query: jp_corpus::analysis::CollocationQuery,
) -> CmdResult<jp_corpus::analysis::CollocationResult> {
    blocking(app, move |state| state.corpus().collocations(&query)).await
}

/// 子语料对比（特征词）
#[tauri::command]
pub async fn keyness<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    query: jp_corpus::analysis::KeynessQuery,
) -> CmdResult<jp_corpus::analysis::KeynessResult> {
    blocking(app, move |state| state.corpus().keyness(&query)).await
}

/// N-gram（词簇）
#[tauri::command]
pub async fn ngrams<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    query: jp_corpus::analysis::NgramQuery,
) -> CmdResult<jp_corpus::analysis::NgramResult> {
    blocking(app, move |state| state.corpus().ngrams(&query)).await
}

/// 词汇丰富度与文字种（整体 / 每位演唱者 / 每首歌）
#[tauri::command]
pub async fn lexical_profile<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    query: jp_corpus::lexical::LexicalQuery,
) -> CmdResult<jp_corpus::lexical::LexicalResult> {
    blocking(app, move |state| state.corpus().lexical_profile(&query)).await
}

/// CQL 检索（按属性组合条件找词串），结果和 KWIC 同一个形状
#[tauri::command]
pub async fn cql_search<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    query: jp_corpus::cql::CqlQuery,
) -> CmdResult<Vec<jp_corpus::KwicHit>> {
    blocking(app, move |state| state.corpus().cql(&query)).await
}

/// 只检查 CQL 写得对不对（边输边提示），不碰库
#[tauri::command]
pub fn cql_check(query: String) -> CmdResult<()> {
    Ok(jp_corpus::cql::check(&query)?)
}

/// 一个检索按年份 / 演唱者分解，折成每万词
#[tauri::command]
pub async fn kwic_breakdown<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    query: jp_corpus::explore::BreakdownQuery,
) -> CmdResult<jp_corpus::explore::BreakdownResult> {
    blocking(app, move |state| state.corpus().breakdown(&query)).await
}

/// 节点词周围的搭配网络
#[tauri::command]
pub async fn collocation_network<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    query: jp_corpus::explore::NetworkQuery,
) -> CmdResult<jp_corpus::explore::NetworkResult> {
    blocking(app, move |state| state.corpus().collocation_network(&query)).await
}

/// 活用形分布（命令形、意志推量形……）
#[tauri::command]
pub async fn inflection<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    query: jp_corpus::morphology::InflectionQuery,
) -> CmdResult<jp_corpus::morphology::InflectionResult> {
    blocking(app, move |state| state.corpus().inflection(&query)).await
}

/// 元音分布和单元音词（音系层）
#[tauri::command]
pub async fn vowels<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    query: jp_corpus::phonology::VowelQuery,
) -> CmdResult<jp_corpus::phonology::VowelResult> {
    blocking(app, move |state| state.corpus().vowels(&query)).await
}

/// 按元音模式找行：脚韵、头韵（音系层）
#[tauri::command]
pub async fn rhyme<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    query: jp_corpus::phonology::RhymeQuery,
) -> CmdResult<jp_corpus::phonology::RhymeResult> {
    blocking(app, move |state| state.corpus().rhyme(&query)).await
}

/// 相邻行押韵比碰巧多多少、常见韵脚、押韵最密的歌（音系层）
#[tauri::command]
pub async fn rhyme_stats<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    query: jp_corpus::phonology::RhymeStatsQuery,
) -> CmdResult<jp_corpus::phonology::RhymeStatsResult> {
    blocking(app, move |state| state.corpus().rhyme_stats(&query)).await
}

/// 表记变体（君 / きみ / キミ）
#[tauri::command]
pub async fn orthography<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    query: jp_corpus::morphology::OrthographyQuery,
) -> CmdResult<jp_corpus::morphology::OrthographyResult> {
    blocking(app, move |state| state.corpus().orthography(&query)).await
}

/// 从一首歌进入语料分析：重复行、特征词
#[tauri::command]
pub async fn song_profile<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    song_id: String,
    limit: Option<usize>,
) -> CmdResult<jp_corpus::analysis::SongProfile> {
    blocking(app, move |state| state.corpus().song_profile(&song_id, limit.unwrap_or(12))).await
}

#[tauri::command(async)]
pub fn search_lyrics(
    state: State<'_, AppState>,
    text: String,
    limit: Option<i64>,
) -> CmdResult<Vec<LyricHit>> {
    Ok(state.corpus().search_lyrics(&text, limit.unwrap_or(50))?)
}

// ────────────────────────────── 语料 ──────────────────────────────

#[tauri::command(async)]
pub fn overview(state: State<'_, AppState>) -> CmdResult<Overview> {
    Ok(jp_api::corpus::GetOverview::run(&state.corpus(), jp_api::NoArgs {})?)
}

#[tauri::command(async)]
pub fn corpus_status(state: State<'_, AppState>) -> CmdResult<jp_api::corpus::CorpusStatus> {
    Ok(jp_api::corpus::GetCorpusStatus::run(&state.corpus(), jp_api::NoArgs {})?)
}

#[tauri::command(async)]
pub fn timeline(state: State<'_, AppState>) -> CmdResult<Vec<YearStats>> {
    Ok(jp_api::corpus::GetTimeline::run(&state.corpus(), jp_api::NoArgs {})?)
}

#[tauri::command(async)]
pub fn word_frequency(
    state: State<'_, AppState>,
    pos: Option<String>,
    limit: Option<i64>,
) -> CmdResult<Vec<WordFrequency>> {
    Ok(state
        .corpus()
        .word_frequency(pos.as_deref(), limit.unwrap_or(300))?)
}

/// Research Mode 的核心：点歌词里一个词，看它在整个语料里的样子。
#[tauri::command(async)]
pub fn word_in_corpus(
    state: State<'_, AppState>,
    lemma: String,
    current_song_id: Option<String>,
    limit: Option<i64>,
    scope: Option<jp_corpus::subcorpus::Subcorpus>,
) -> CmdResult<WordInCorpus> {
    let corpus = state.corpus();
    let limit = limit.unwrap_or(20);
    Ok(match scope.filter(|s| !s.is_all()) {
        Some(scope) => corpus.word_in_subcorpus(&lemma, current_song_id.as_deref(), limit, &scope)?,
        None => corpus.word_in_corpus(&lemma, current_song_id.as_deref(), limit)?,
    })
}

// ────────────────────────────── 播放历史 ──────────────────────────────

#[tauri::command(async)]
pub fn record_play(state: State<'_, AppState>, event: PlayEvent) -> CmdResult<()> {
    Ok(state.corpus().record_play(&event)?)
}

#[tauri::command(async)]
pub fn recently_played(
    state: State<'_, AppState>,
    limit: Option<i64>,
) -> CmdResult<Vec<PlayedTrack>> {
    Ok(state.corpus().recently_played(limit.unwrap_or(20))?)
}

#[tauri::command(async)]
pub fn most_played(
    state: State<'_, AppState>,
    min_listened_sec: Option<f64>,
    limit: Option<i64>,
) -> CmdResult<Vec<PlayedTrack>> {
    Ok(state
        .corpus()
        .most_played(min_listened_sec.unwrap_or(30.0), limit.unwrap_or(20))?)
}

// ────────────────────────────── 分词 ──────────────────────────────

/// 实时分词。用于给还没入库的文本（比如用户粘贴的歌词）做可点击处理。
///
/// 已入库的歌词不要走这里——`lyrics` 直接带回库里的分词，
/// 那份和语料统计是一致的。
#[tauri::command(async)]
pub fn tokenize(state: State<'_, AppState>, text: String) -> CmdResult<Vec<jp_tokenizer::Token>> {
    match state.analyzer() {
        Some(analyzer) => Ok(analyzer.analyze(&text)?),
        None => Err(anyhow::anyhow!(crate::tokenizer::no_dictionary("分词器")).into()),
    }
}

/// 应用自检。前端启动时调一次，缺什么直接告诉用户。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthReport {
    pub db_path: String,
    pub tracks: i64,
    pub lyric_lines: i64,
    /// 分词器是否可用。false 时「实时分词」降级，其余功能正常。
    pub tokenizer_ready: bool,
    /// 没有可用输出设备时为 false，UI 据此禁用播放。
    /// 变调不再单独报：渲染用的 Rubber Band 是编进来的，能播就能变调
    pub audio_ready: bool,
}

#[tauri::command(async)]
pub fn health(state: State<'_, AppState>) -> CmdResult<HealthReport> {
    let overview = state.corpus().overview()?;
    Ok(HealthReport {
        db_path: state.db_path.display().to_string(),
        tracks: overview.tracks,
        lyric_lines: overview.lyric_lines,
        tokenizer_ready: state.analyzer().is_some(),
        audio_ready: state.audio().is_some(),
    })
}

// ────────────────────────────── 播放 ──────────────────────────────
//
// 音频引擎不认识曲库，曲库也不认识音频引擎。两者由这一层接起来：
// command 拿 song_id 去 corpus 查 audio_path，再把路径交给引擎。
// 这正是要求书第十四条要的解耦。

fn audio<'a>(state: &'a State<'_, AppState>) -> Result<&'a jp_audio::AudioEngine, CommandError> {
    audio_engine(state).map_err(Into::into)
}

/// 同上，但拿的是 `&AppState`——放进阻塞线程池的命令只有这个
fn audio_engine(state: &AppState) -> anyhow::Result<&jp_audio::AudioEngine> {
    state
        .audio()
        .ok_or_else(|| anyhow::anyhow!("音频引擎不可用（没有可用的输出设备）"))
}

/// 按 song_id 加载，从 `position_sec`（默认开头）开始，`autoplay`（默认真）决定播不播。路径从曲库查，引擎只认路径。
///
/// 位置和播不播要一次传进来：设了变调而还没有缓存时要先渲染，渲染好才真正加载，
/// 分开再发的 seek / pause 那时还落不到播放器上。
#[tauri::command(async)]
pub fn audio_load(
    state: State<'_, AppState>,
    song_id: String,
    position_sec: Option<f64>,
    autoplay: Option<bool>,
) -> CmdResult<()> {
    let track = state
        .corpus()
        .track(&song_id)?
        .ok_or_else(|| anyhow::anyhow!("找不到曲目 {song_id}"))?;
    if track.audio_path.trim().is_empty() {
        return Err(anyhow::anyhow!("《{}》没有音频文件", track.title).into());
    }
    let path = std::path::PathBuf::from(&track.audio_path);
    if !path.exists() {
        // 库里记的路径失效是常见情况（文件被移动/删除），
        // 要说清楚是哪个文件，而不是笼统报「加载失败」
        return Err(anyhow::anyhow!("音频文件不存在：{}", track.audio_path).into());
    }
    let deck = state
        .deck()
        .ok_or_else(|| anyhow::anyhow!("音频引擎不可用（没有可用的输出设备）"))?;
    state.pitch().load(
        deck,
        &song_id,
        &path,
        position_sec.unwrap_or(0.0),
        autoplay.unwrap_or(true),
    )?;
    Ok(())
}

/// 整首歌的波形轮廓（每秒 `per_sec` 格，0–255），打轴页画波形用。整首解码一遍，放在工作线程里。
#[tauri::command]
pub async fn audio_peaks<R: tauri::Runtime>(app: tauri::AppHandle<R>, song_id: String, per_sec: u32) -> CmdResult<Vec<u8>> {
    blocking(app, move |state| {
        let track = state.corpus().track(&song_id)?.ok_or_else(|| anyhow::anyhow!("找不到曲目 {song_id}"))?;
        anyhow::ensure!(!track.audio_path.trim().is_empty(), "《{}》没有音频文件", track.title);
        let pcm = jp_audio::decode_all(std::path::Path::new(&track.audio_path))?;
        Ok(jp_audio::decode::peaks(&pcm, per_sec.clamp(1, 1000)))
    })
    .await
}

// 播放 / 暂停 / 跳转：正在等变调渲染时先记下来，渲染好才生效

#[tauri::command]
pub fn audio_play(state: State<'_, AppState>) -> CmdResult<()> {
    let engine = audio(&state)?;
    if !state.pitch().intercept_play(Some(true)) {
        engine.play();
    }
    Ok(())
}

#[tauri::command]
pub fn audio_pause(state: State<'_, AppState>) -> CmdResult<()> {
    let engine = audio(&state)?;
    if !state.pitch().intercept_play(Some(false)) {
        engine.pause();
    }
    Ok(())
}

#[tauri::command]
pub fn audio_toggle(state: State<'_, AppState>) -> CmdResult<()> {
    let engine = audio(&state)?;
    if !state.pitch().intercept_play(None) {
        engine.toggle();
    }
    Ok(())
}

#[tauri::command]
pub fn audio_stop(state: State<'_, AppState>) -> CmdResult<()> {
    let engine = audio(&state)?;
    state.pitch().stop();
    engine.stop();
    Ok(())
}

/// 跳转。**异步**：`try_seek` 要等音频线程真的跳完才返回（解码器慢的时候是几十毫秒），
/// 同步命令跑在主线程上，拖进度条时整个界面会跟着顿。
#[tauri::command]
pub async fn audio_seek<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    position_sec: f64,
) -> CmdResult<()> {
    blocking(app, move |state| {
        let engine = audio_engine(state)?;
        if !state.pitch().intercept_seek(position_sec) {
            engine.seek(position_sec)?;
        }
        Ok(())
    })
    .await
}

/// 变调，−6…+6 半音，0 是原调。全局生效：正在放的这首跟着换，之后打开的歌也按这个调。
/// 没有缓存时在后台渲染（一首歌十几到三十几秒），状态里 `pitchRendering` 为真；失败会退回原调，原因在 `pitchError`。
#[tauri::command(async)]
pub fn audio_set_pitch(state: State<'_, AppState>, semitones: i32) -> CmdResult<()> {
    let deck = state
        .deck()
        .ok_or_else(|| anyhow::anyhow!("音频引擎不可用（没有可用的输出设备）"))?;
    state.pitch().set_semitones(deck, semitones)?;
    Ok(())
}

/// 变调缓存现在占了多少、上限是多少。设置页显示用。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PitchCacheStatus {
    pub dir: String,
    pub files: usize,
    pub bytes: u64,
    pub limit_bytes: u64,
}

/// 上限能设的范围（MB）。下限够放五六首；上限只是防手滑多打几个零
pub const PITCH_CACHE_LIMIT_MB: std::ops::RangeInclusive<u64> = 256..=102_400;

fn pitch_cache_view(state: &AppState) -> PitchCacheStatus {
    let cache = state.pitch_cache();
    let usage = cache.usage();
    PitchCacheStatus {
        dir: cache.dir.display().to_string(),
        files: usage.files,
        bytes: usage.bytes,
        limit_bytes: cache.limit_bytes(),
    }
}

#[tauri::command(async)]
pub fn pitch_cache_status(state: State<'_, AppState>) -> CmdResult<PitchCacheStatus> {
    Ok(pitch_cache_view(&state))
}

/// 改变调缓存的上限，并立刻按新上限清一遍（从最久没用的删起）。
///
/// 上限记在前端的设置里（和别的偏好一样存 localStorage），每次启动报过来一次；
/// 这边只管这次运行里用哪个数。
#[tauri::command(async)]
pub fn pitch_cache_set_limit(state: State<'_, AppState>, limit_mb: u64) -> CmdResult<PitchCacheStatus> {
    let limit_mb = limit_mb.clamp(*PITCH_CACHE_LIMIT_MB.start(), *PITCH_CACHE_LIMIT_MB.end());
    state.pitch_cache().set_limit_bytes(limit_mb * 1024 * 1024);
    state.pitch_cache().enforce(None);
    Ok(pitch_cache_view(&state))
}

/// 设置倍速。**不改变音高**（WSOLA 时间伸缩）。
#[tauri::command]
pub fn audio_set_rate(state: State<'_, AppState>, rate: f32) -> CmdResult<()> {
    audio(&state)?.set_rate(rate);
    Ok(())
}

#[tauri::command]
pub fn audio_set_volume(state: State<'_, AppState>, volume: f32) -> CmdResult<()> {
    audio(&state)?.set_volume(volume);
    Ok(())
}

/// 单句循环：把区间设成那一句的起止。两个参数都省略则取消循环。
///
/// 返回 false 表示区间太短被拒——UI 应当提示，而不是当作成功。
#[tauri::command]
pub fn audio_set_loop(
    state: State<'_, AppState>,
    start_sec: Option<f64>,
    end_sec: Option<f64>,
) -> CmdResult<bool> {
    let region = match (start_sec, end_sec) {
        (Some(a), Some(b)) => Some((a, b)),
        _ => None,
    };
    Ok(audio(&state)?.set_loop(region))
}

/// 播到 `position_sec` 自动暂停一次。检索结果「只听这一句」：加载到行首、到行尾停。传 null 取消
#[tauri::command]
pub fn audio_set_stop_at(state: State<'_, AppState>, position_sec: Option<f64>) -> CmdResult<()> {
    audio(&state)?.set_stop_at(position_sec);
    Ok(())
}

/// 播放状态快照。前端轮询它来驱动进度条和歌词跟随。
///
/// 引擎不可用时返回默认状态而不是报错——UI 不该为了显示一个空进度条
/// 去处理异常。
#[tauri::command]
pub fn audio_state(state: State<'_, AppState>) -> CmdResult<jp_audio::PlaybackState> {
    Ok(state.playback_state())
}

/// 频谱帧。没有音频时返回全零，同样不报错。
#[tauri::command]
pub fn audio_spectrum(state: State<'_, AppState>) -> CmdResult<Vec<f32>> {
    let Some(engine) = state.audio() else {
        return Ok(vec![0.0; jp_audio::DEFAULT_BANDS]);
    };
    let mut analyzer = state.spectrum();
    let window = analyzer.window_len();
    Ok(analyzer.analyze(&engine.samples(window)))
}

// ────────────────────────────── 维护 ──────────────────────────────

/// 扫描 `duration_sec` 为空的曲目，读出时长写回库。
///
/// 实现在 `maintenance` 里（不依赖 Tauri，可离线测试，
/// 也能用 `cargo run -p jp-app --example backfill_durations` 跑）。
// 逐个音频文件解码探时长，整库是分钟级——同步 command 跑在主线程上会让整个窗口冻住
#[tauri::command(async)]
pub fn backfill_durations(
    state: State<'_, AppState>,
) -> CmdResult<crate::maintenance::DurationBackfillReport> {
    Ok(crate::maintenance::backfill_durations(&mut state.corpus())?)
}

/// 有歌词但一个 token 都没有的歌。
///
/// 这些歌是在没有分词词典的时候入库的，表现是**点词查不了、也没有振假名**——
/// 界面上这两件事都按 token 渲染。
#[tauri::command(async)]
pub fn tokenize_missing_list(
    state: State<'_, AppState>,
) -> CmdResult<Vec<jp_import::maintain::Untokenized>> {
    Ok(jp_import::maintain::untokenized_songs(state.corpus().connection())?)
}

/// 给那些歌补上分词。一个事务，中途出错整个回滚。
///
/// 几十首歌几千行要分词，走 `spawn_blocking`。
#[tauri::command]
pub async fn tokenize_missing_run<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
) -> CmdResult<jp_import::maintain::Tokenized> {
    let handle = app.clone();
    blocking(app, move |state| {
        anyhow::ensure!(
            state.analyzer().is_some(),
            "没有分词词典，先在「分词词典」那一行下一份"
        );
        tokenize_backlog(state, &handle)
    })
    .await
}

/// 有词典的话，把「有歌词、没分词」的歌补上分词；没词典或者没有缺的就什么都不做。
///
/// **为什么不只靠设置页那张卡**：没词典时入库的歌，词典装好以后不会自己好，
/// 而那张卡藏在「曲库维护」里——实际发生过：迁移时旧库里有分词的同名歌被判成
/// 「已在库中」跳过，留下的正好是没分词的那一份，16 首歌查不了词、没有振假名，
/// 用户只看得到症状。所以词典一装上（下载、复制、迁移带过来）就顺手补。
///
/// 一个事务：中途出错整个回滚，库里还是原来那样，设置页那张卡还能再点。
/// 只写 `tokens`（外加按原文套回分词校正），歌词和 metadata 一个字不动。
fn tokenize_backlog<R: tauri::Runtime>(
    state: &AppState,
    handle: &tauri::AppHandle<R>,
) -> anyhow::Result<jp_import::maintain::Tokenized> {
    let Some(analyzer) = state.analyzer() else {
        return Ok(Default::default());
    };
    let mut corpus = state.corpus();
    if jp_import::maintain::untokenized_songs(corpus.connection())?.is_empty() {
        return Ok(Default::default());
    }
    let tx = corpus.connection_mut().transaction()?;
    let report = jp_import::maintain::tokenize_missing(&tx, &analyzer, |song| {
        let _ = handle.emit(
            "tokenize://progress",
            format!("{} · {}", song.artist, song.title),
        );
    })?;
    tx.commit()?;
    if report.songs > 0 {
        crate::log::info(format!(
            "补齐分词：{} 首、{} 行、{} 个词",
            report.songs, report.lines, report.tokens
        ));
    }
    Ok(report)
}

/// 给还没有形态信息（细分词性、活用、读音、正规化表记）的 token 补上。
///
/// 一首歌一个事务、每首之间放开语料库的锁：全库第一次补要分析一万多行，
/// 一个大事务会让界面上所有要读库的操作一直等着。中途关掉程序也不要紧，
/// 已补的歌提交了，没补的下次启动接着补（`pos_ja IS NULL` 的就是没补的）。
/// 只写 tokens 的五个新列，surface / lemma / pos 不动（见 jp-import 的 `annotate`）。
pub(crate) fn annotate_backlog(state: &AppState) -> anyhow::Result<jp_import::annotate::Annotated> {
    let mut total = jp_import::annotate::Annotated::default();
    let Some(analyzer) = state.analyzer() else {
        return Ok(total);
    };
    let songs = jp_import::annotate::songs_needing_annotation(state.corpus().connection())?;
    if songs.is_empty() {
        return Ok(total);
    }
    let started = std::time::Instant::now();
    for song in &songs {
        let mut corpus = state.corpus();
        let tx = corpus.connection_mut().transaction()?;
        let one = jp_import::annotate::annotate_song(&tx, song, &analyzer)?;
        tx.commit()?;
        total.add(&one);
    }
    crate::log::info(format!(
        "补形态信息：{} 首、{} 行、{} 个词（按位置对齐 {}、单独分析 {}、标不上 {}），用时 {:.1} 秒",
        total.songs,
        total.lines,
        total.tokens,
        total.aligned,
        total.fallback,
        total.unknown,
        started.elapsed().as_secs_f64()
    ));
    Ok(total)
}

/// 在后台线程里补形态信息，失败只记日志（不影响别的功能，下次启动还会再补）
pub(crate) fn spawn_annotate_backlog<R: tauri::Runtime>(handle: tauri::AppHandle<R>) {
    std::thread::spawn(move || {
        use tauri::Manager;
        let state = handle.state::<AppState>();
        if let Err(err) = annotate_backlog(&state) {
            crate::log::warn(format!("补形态信息失败（已补的保留，下次启动接着补）：{err:#}"));
        }
    });
}

/// 词典刚装上之后顺手补的分词。补失败不算装失败：词典确实装好了，
/// 失败原因放进 `tokenize_error`，设置页「补齐缺失分词」那张卡还能再点。
fn backlog_after_install<R: tauri::Runtime>(
    state: &AppState,
    handle: &tauri::AppHandle<R>,
) -> (jp_import::maintain::Tokenized, String) {
    // 词典刚装上：存量 token 的形态信息也补上（后台跑，不占这次安装的时间）
    spawn_annotate_backlog(handle.clone());
    match tokenize_backlog(state, handle) {
        Ok(report) => (report, String::new()),
        Err(err) => {
            crate::log::warn(format!("词典装好了，但顺手补分词失败（已回滚）：{err:#}"));
            (Default::default(), format!("{err:#}"))
        }
    }
}

/// 装词典的结果：装了什么 + 顺手补了多少首歌的分词。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DictionaryReady {
    #[serde(flatten)]
    pub installed: crate::tokenizer::Installed,
    pub tokenized: jp_import::maintain::Tokenized,
    /// 补分词失败的原因；空串表示没失败（包括「没有要补的」）
    pub tokenize_error: String,
}

// ──────────────────────────── 补齐歌词 ────────────────────────────

/// 库里还没有歌词的歌。音频旁边就有 .lrc 的会在 `siblingLrc` 里标出来。
#[tauri::command(async)]
pub fn lyrics_missing(state: State<'_, AppState>) -> CmdResult<Vec<crate::lyrics::MissingLyrics>> {
    Ok(crate::lyrics::missing(state.corpus().connection())?)
}

/// 批量补齐，后台跑。进度走 `lyrics://progress` 事件。
///
/// `songIds` 省略就是「全库缺歌词的都补」。
#[tauri::command(async)]
pub fn lyrics_fill_start<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: State<'_, AppState>,
    song_ids: Option<Vec<String>>,
) -> CmdResult<()> {
    let ids = crate::lyrics::missing(state.corpus().connection())?.into_iter()
        .filter(|t| song_ids.as_ref().is_none_or(|ids| ids.contains(&t.song_id))).map(|t| t.song_id).collect();
    let options = state.timed_lyrics.lock().unwrap_or_else(|e| e.into_inner()).options();
    crate::lyric_upgrade::enqueue(app, state.lyric_upgrades.clone(), state.db_path.clone(), state.lyrics_dir.clone(), ids, options)?;
    Ok(())
}

#[tauri::command]
pub fn lyrics_fill_cancel(state: State<'_, AppState>) -> CmdResult<()> {
    state.lyrics_job().request_cancel();
    state.lyric_upgrades.cancel();
    Ok(())
}

#[tauri::command]
pub fn lyrics_fill_running(state: State<'_, AppState>) -> CmdResult<bool> {
    Ok(state.lyrics_job().is_running() || state.lyric_upgrades.status().running)
}

/// 单首：先看音频旁边有没有 .lrc，没有再上网搜。挑不出来返回 null。
///
/// 异步 + `spawn_blocking`：联网那一步可能要几秒，占着主线程的话整个界面会卡住。
#[tauri::command]
pub async fn lyrics_fill_one<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    song_id: String,
) -> CmdResult<Option<crate::lyrics::Attached>> {
    blocking(app, move |state| {
        let targets = crate::lyrics::missing(state.corpus().connection())?;
        let Some(_target) = targets.into_iter().find(|t| t.song_id == song_id) else {
            anyhow::bail!("{song_id} 已经有歌词了，先清掉再补，或者直接导入一份文件覆盖");
        };
        let options = state.timed_lyrics.lock().unwrap_or_else(|e| e.into_inner()).options();
        let mut conn = rusqlite::Connection::open(&state.db_path)?;
        conn.busy_timeout(std::time::Duration::from_secs(10))?;
        let result = crate::lyric_upgrade::fetch_one(&mut conn, &state.lyrics_dir, &song_id, &options, state.analyzer().as_deref())?;
        if let Some((attached,_)) = result { return Ok(Some(attached)); }
        Ok(None)
    })
    .await
}

/// 用户自己选的一份歌词文件（.lrc / .txt）挂到这首歌上。
///
/// **替换**：这首歌已有的歌词行、分词、全文索引先清掉再挂新的，
/// 不会出现两份歌词。用户校正过的分词会按原文套回去，不会丢。
#[tauri::command]
pub async fn lyrics_import_file<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    song_id: String,
    path: String,
) -> CmdResult<crate::lyrics::Attached> {
    blocking(app, move |state| {
        let lyrics_dir = state.lyrics_dir.clone();
        let mut corpus = state.corpus();
        crate::lyrics::attach_from_file(
            corpus.connection_mut(),
            &lyrics_dir,
            &song_id,
            std::path::Path::new(&path),
            state.analyzer().as_deref(),
        )
    })
    .await
}

// ──────────────────────────── 检查更新 ────────────────────────────

#[tauri::command(async)]
pub fn lyrics_sources_get(state: State<'_, AppState>) -> CmdResult<crate::timed_lyrics::SettingsView> {
    Ok(state.timed_lyrics.lock().unwrap_or_else(|e| e.into_inner()).view())
}

#[tauri::command(async)]
pub fn lyrics_sources_set(state: State<'_, AppState>, config: crate::timed_lyrics::SettingsInput) -> CmdResult<crate::timed_lyrics::SettingsView> {
    Ok(state.timed_lyrics.lock().unwrap_or_else(|e| e.into_inner()).configure(config)?)
}

#[tauri::command(async)]
pub fn lyrics_upgrade_status(state: State<'_, AppState>) -> crate::lyric_upgrade::Progress { state.lyric_upgrades.status() }

#[tauri::command(async)]
pub fn lyrics_upgrade_cancel(state: State<'_, AppState>) { state.lyric_upgrades.cancel(); }

#[tauri::command(async)]
pub fn lyrics_upgrade_start<R: tauri::Runtime>(app: tauri::AppHandle<R>, state: State<'_, AppState>) -> CmdResult<()> {
    let ids = crate::timed_lyrics::targets(state.corpus().connection())?.into_iter().map(|t| t.song_id).collect();
    let options = state.timed_lyrics.lock().unwrap_or_else(|e| e.into_inner()).options();
    crate::lyric_upgrade::enqueue(app, state.lyric_upgrades.clone(), state.db_path.clone(), state.lyrics_dir.clone(), ids, options)?;
    Ok(())
}

#[tauri::command(async)]
pub fn lyrics_timed_targets(state: State<'_, AppState>) -> CmdResult<Vec<crate::timed_lyrics::Target>> {
    Ok(crate::timed_lyrics::targets(state.corpus().connection())?)
}

#[tauri::command]
pub async fn lyrics_timed_search<R: tauri::Runtime>(app: tauri::AppHandle<R>, song_id: String) -> CmdResult<crate::timed_lyrics::SearchView> {
    blocking(app, move |state| {
        let before = crate::timed_lyrics::snapshot(state.corpus().connection(), &song_id)?;
        let (options, ticket) = state.timed_lyrics.lock().unwrap_or_else(|e| e.into_inner()).begin_search(&song_id);
        jp_lyrics::management::search(&state.timed_lyrics, before, options, ticket)
    }).await
}

#[tauri::command]
pub async fn lyrics_timed_apply<R: tauri::Runtime>(app: tauri::AppHandle<R>, song_id: String, candidate_id: String) -> CmdResult<crate::lyrics::Attached> {
    blocking(app, move |state| {
        let pending = state.timed_lyrics.lock().unwrap_or_else(|e| e.into_inner()).candidate(&song_id, &candidate_id)?;
        let attached = crate::timed_lyrics::apply(state.corpus().connection_mut(), &state.lyrics_dir, &pending, state.analyzer().as_deref())?;
        state.timed_lyrics.lock().unwrap_or_else(|e| e.into_inner()).forget(&song_id);
        Ok(attached)
    }).await
}

#[tauri::command(async)]
pub fn update_preferences() -> crate::update::PreferenceView { crate::update::preferences() }

#[tauri::command(async)]
pub fn update_set_channel(state: State<'_, AppState>, channel: crate::update::Channel) -> CmdResult<crate::update::PreferenceView> {
    jp_corpus::update_settings::set_channel(channel)?;
    state.updates().clear();
    Ok(crate::update::preferences())
}

#[tauri::command(async)]
pub fn update_skip(channel: crate::update::Channel, id: String) -> CmdResult<crate::update::PreferenceView> {
    jp_corpus::update_settings::skip(channel, &id)?;
    Ok(crate::update::preferences())
}

/// 问一次 GitHub Releases：有没有比正在跑的这一版更新的。
///
/// 异步 + `spawn_blocking`：网络那一步几百毫秒到几秒，占着主线程界面会卡。
#[tauri::command]
pub async fn update_check<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
) -> CmdResult<crate::update::UpdateStatus> {
    let current = app.package_info().version.to_string();
    let value = tauri::async_runtime::spawn_blocking(move || crate::update::check(&current))
        .await
        .map_err(|err| anyhow::anyhow!("检查更新线程出错：{err}"))??;
    // 下载只从这里取资产，见 `update_download`
    app.state::<AppState>().updates().remember_check(&value);
    Ok(value)
}

/// 最近几次发布，给「查看更新日志」用。
#[tauri::command]
pub async fn update_changelog(limit: Option<usize>) -> CmdResult<Vec<crate::update::ReleaseView>> {
    let value =
        tauri::async_runtime::spawn_blocking(move || crate::update::changelog(limit.unwrap_or(10)))
            .await
            .map_err(|err| anyhow::anyhow!("读更新日志线程出错：{err}"))??;
    Ok(value)
}

/// 下载安装包。进度走 `update://progress` 事件，返回落盘路径（给人看的）。
///
/// **前端只给版本号**。地址、文件名、期望的哈希都取自后端自己那次 `update_check`
/// （[`crate::update::UpdateMemory::installer_for`]），并且要比正在跑的版本新。
/// 以前前端把整条资产传回来：哈希由调用方自己说了算，地址可以指向旧版本，
/// 文件名可以带 `..\` 写出缓存目录。
#[tauri::command]
pub async fn update_download<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    version: String,
) -> CmdResult<String> {
    let current = app.package_info().version.to_string();
    let asset = app
        .state::<AppState>()
        .updates()
        .installer_for(&current, &version)?;
    let dir = app
        .path()
        .app_cache_dir()
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("updates");
    let handle = app.clone();
    let expected = asset.sha256.clone().unwrap_or_default();
    let path = tauri::async_runtime::spawn_blocking(move || {
        crate::update::download_installer(&asset, &dir, |received, total| {
            let _ = handle.emit(
                "update://progress",
                crate::update::DownloadProgress {
                    received,
                    total,
                    stage: "downloading".into(),
                    message: String::new(),
                },
            );
        })
    })
    .await
    .map_err(|err| anyhow::anyhow!("下载线程出错：{err}"))??;
    // 记下来：`update_install` 只认这一个文件
    app.state::<AppState>()
        .updates()
        .remember_download(path.clone(), expected);
    let _ = app.emit(
        "update://progress",
        crate::update::DownloadProgress {
            received: 1,
            total: 1,
            stage: "done".into(),
            message: path.display().to_string(),
        },
    );
    Ok(path.display().to_string())
}

/// 拉起安装程序并退出。**NSIS 要替换正在运行的 exe，所以必须先退。**
///
/// **不收路径**：只启动 `update_download` 这一轮下好、校验过的那个文件
/// （见 [`crate::update::UpdateMemory`]）。路径由前端给的话，前端就能让程序执行任意 exe。
///
/// 退出前把未结束的收听会话冲刷掉，不然这一段听歌记录会丢。
#[tauri::command(async)]
pub fn update_install<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: State<'_, AppState>,
) -> CmdResult<()> {
    let path = state.updates().installer_to_launch()?;
    crate::update::launch_installer(&path)?;
    state.flush_session();
    app.exit(0);
    Ok(())
}

// ──────────────────────────── 数据迁移 ────────────────────────────

/// 预览：把 `path` 那个语料库目录的数据搬过来会发生什么。**只读**。
#[tauri::command]
pub async fn migrate_plan<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    path: String,
) -> CmdResult<jp_import::migrate::MigratePlan> {
    blocking(app, move |state| {
        let root = std::path::PathBuf::from(&path);
        anyhow::ensure!(
            crate::migrate::source_db(&root).is_file(),
            "{} 里没有 corpus.db",
            root.display()
        );
        anyhow::ensure!(
            root != state.db_path.parent().unwrap_or(&root),
            "源目录就是当前库，不用迁移"
        );
        crate::migrate::plan(state.corpus().connection(), &root)
    })
    .await
}

/// 真的搬。进度走 `migrate://progress` 事件。
///
/// 两百多万行词条 + 两百首歌的歌词分词，整件事几十秒，所以走 `spawn_blocking`，
/// 并且每一步报一句——否则界面只能干等。
#[tauri::command]
pub async fn migrate_run<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    path: String,
    options: jp_import::migrate::MigrateOptions,
) -> CmdResult<crate::migrate::MigrateOutcome> {
    let handle = app.clone();
    blocking(app, move |state| {
        let source = std::path::PathBuf::from(&path);
        let target_root = state
            .db_path
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_default();
        anyhow::ensure!(source != target_root, "源目录就是当前库，不用迁移");
        let mut corpus = state.corpus();
        let outcome = crate::migrate::run(
            corpus.connection_mut(),
            &source,
            &target_root,
            options,
            |step| {
                let _ = handle.emit("migrate://progress", step.to_string());
            },
        );
        drop(corpus);
        // 搬过来的 sudachi/ 立刻生效，不用重启——振假名是用户马上会去看的东西
        state.reload_analyzer();
        let mut outcome = outcome?;
        // 当前库里没分词的那几首，旧库里的同名歌会被判成「已在库中」跳过，
        // 分词不会跟着过来（两边的歌词往往也不是同一份，逐行对不上，不能硬搬）。
        // 词典现在有了，就拿它们自己的歌词补上。
        let _ = handle.emit("migrate://progress", "正在给没分词的歌补分词…".to_string());
        let (tokenized, tokenize_error) = backlog_after_install(state, &handle);
        outcome.tokenized = tokenized;
        if !tokenize_error.is_empty() {
            outcome
                .warnings
                .push(format!("补分词失败（已回滚，可在「补齐缺失分词」重试）：{tokenize_error}"));
        }
        Ok(outcome)
    })
    .await
}

// ──────────────────────────── 诊断 ────────────────────────────

/// 一段纯文本：版本、库在哪、库里有多少、能力、最近的日志。
///
/// **不联网、不自动上报**——攒出来给用户，发不发、发给谁他自己定。
#[tauri::command(async)]
pub fn diagnostics_report<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: State<'_, AppState>,
) -> CmdResult<String> {
    let version = app.package_info().version.to_string();
    Ok(crate::diagnostics::report(&state, &version, 200))
}

/// 把那段文本存成文件。路径由前端的保存对话框给。
#[tauri::command(async)]
pub fn diagnostics_save<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: State<'_, AppState>,
    path: String,
) -> CmdResult<String> {
    let version = app.package_info().version.to_string();
    let text = crate::diagnostics::report(&state, &version, 200);
    std::fs::write(&path, text.as_bytes())
        .map_err(|err| anyhow::anyhow!("写不进 {path}：{err}"))?;
    Ok(path)
}

// ──────────────────────────── 分词词典 ────────────────────────────

/// 当前语料库目录里有没有 Sudachi 词典。
#[tauri::command(async)]
pub fn tokenizer_status(state: State<'_, AppState>) -> CmdResult<crate::tokenizer::TokenizerStatus> {
    Ok(crate::tokenizer::status(&state.project_root()))
}

/// 去网上下一份词典，解压进当前语料库目录，并立刻装上。
///
/// 43MB 的下载 + 207MB 的解压，几分钟起步，所以进度走 `tokenizer://progress` 事件。
#[tauri::command]
pub async fn tokenizer_download<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
) -> CmdResult<DictionaryReady> {
    let handle = app.clone();
    blocking(app, move |state| {
        let installed = crate::tokenizer::download(&state.project_root(), |progress| {
            let _ = handle.emit("tokenizer://progress", progress);
        })?;
        anyhow::ensure!(state.reload_analyzer(), "下好了，但词典还是装不上");
        let (tokenized, tokenize_error) = backlog_after_install(state, &handle);
        Ok(DictionaryReady { installed, tokenized, tokenize_error })
    })
    .await
}

/// 把别处的那一份 Sudachi 词典复制进当前语料库目录，并立刻装上。
///
/// 207MB 的复制，所以走 `spawn_blocking`。
#[tauri::command]
pub async fn tokenizer_install<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    path: String,
) -> CmdResult<DictionaryReady> {
    let handle = app.clone();
    blocking(app, move |state| {
        let installed =
            crate::tokenizer::install(&state.project_root(), std::path::Path::new(&path))?;
        anyhow::ensure!(state.reload_analyzer(), "复制完了，但词典还是装不上");
        let (tokenized, tokenize_error) = backlog_after_install(state, &handle);
        Ok(DictionaryReady { installed, tokenized, tokenize_error })
    })
    .await
}

/// 播放状态 + 走一拍收听统计。**前端的轮询应当调这个，不是 `audio_state`。**
///
/// 名字里带 tick 是因为它**有副作用**：会把收听时长累加进会话，
/// 并在换歌/停止时把上一段写进 `play_history`。
/// `audio_state` 保持无副作用，给不想触发统计的场合用。
#[tauri::command(async)]
pub fn audio_tick(state: State<'_, AppState>) -> CmdResult<jp_audio::PlaybackState> {
    Ok(state.tick())
}

// ────────────────────────────── 收藏 ──────────────────────────────

#[tauri::command(async)]
pub fn toggle_favorite(
    state: State<'_, AppState>,
    entity_type: String,
    entity_id: String,
) -> CmdResult<bool> {
    Ok(state.corpus().toggle_favorite(&entity_type, &entity_id)?)
}

#[tauri::command(async)]
pub fn is_favorite(
    state: State<'_, AppState>,
    entity_type: String,
    entity_id: String,
) -> CmdResult<bool> {
    Ok(state.corpus().is_favorite(&entity_type, &entity_id)?)
}

// ────────────────────────────── 首页 ──────────────────────────────

/// 首页要的一切（见 [`jp_api::home::HomeSummary`]）。
///
/// `utc_offset_minutes`：本地相对 UTC 的分钟数（东八区 +480），「今天」按它算。不传就按 UTC。
/// `added_limit`：「最近添加」要几首。Windows 首页只摆 5 首，前端不传时按 5；
/// macOS 不传时是 8（[`jp_api::home::ADDED_LIMIT_DEFAULT`]）
#[tauri::command(async)]
pub fn home_summary(
    state: State<'_, AppState>,
    utc_offset_minutes: Option<i32>,
    added_limit: Option<i64>,
) -> CmdResult<jp_api::home::HomeSummary> {
    let args = jp_api::home::HomeSummaryArgs { utc_offset_minutes, added_limit: added_limit.or(Some(5)) };
    Ok(jp_api::home::GetHomeSummary::run(&state.corpus(), args)?)
}

/// 现在用的是哪个语料库目录，以及是怎么找到的。设置页要如实显示
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryRootInfo {
    pub path: String,
    pub source: crate::library_root::RootSource,
    /// 设置里记着的那个目录（没设过就是空串）
    pub remembered: String,
    /// 这个目录里现在是不是一个建好表的库
    pub ready: bool,
}

/// 语料库目录的现状。
#[tauri::command(async)]
pub fn library_root(state: State<'_, AppState>) -> CmdResult<LibraryRootInfo> {
    let (path, source) = crate::library_root::locate();
    Ok(LibraryRootInfo {
        path: state
            .db_path
            .parent()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| path.display().to_string()),
        source,
        remembered: crate::library_root::remembered()
            .map(|p| p.display().to_string())
            .unwrap_or_default(),
        ready: true,
    })
}

/// 换一个语料库目录。传空串表示清掉、回到自动查找。
///
/// **只写设置，不动这次运行**：数据库连接和 asset 放行范围都是启动时定下的，
/// 半路换等于整个 AppState 重建。所以这里返回一句提示，由界面告诉用户重启。
#[tauri::command(async)]
pub fn set_library_root(path: Option<String>) -> CmdResult<String> {
    let Some(path) = path.filter(|p| !p.trim().is_empty()) else {
        crate::library_root::remember(None)?;
        return Ok("已清除，下次启动按默认顺序查找".into());
    };
    let dir = std::path::PathBuf::from(path.trim());
    if !dir.is_dir() {
        return Err(anyhow::anyhow!("{} 不是一个目录", dir.display()).into());
    }
    let has_db = dir.join("corpus.db").is_file();
    if has_db && !crate::library_root::looks_like_library(&dir) {
        // 这里多半是上一版留下的空壳文件；直接用会在启动时缺表退出
        return Err(anyhow::anyhow!(
            "{} 里的 corpus.db 不是一个建好表的语料库。换一个目录，或者把那个文件删掉再选这里（会新建一个空库）。",
            dir.display()
        )
        .into());
    }
    crate::library_root::remember(Some(&dir))?;
    Ok(if has_db {
        format!("下次启动用 {}", dir.display())
    } else {
        format!("下次启动会在 {} 新建一个空库", dir.display())
    })
}

// ────────────────────────────── 全局搜索 ──────────────────────────────

/// Cmd+K 的全局搜索。跨曲目 / 专辑 / 人物 / 词汇 / 歌词，分组返回。
///
/// 分组而不是混排：跨类型的相关性分数没有可比性，硬凑的全局排序是假的。
#[tauri::command(async)]
pub fn quick_search(
    state: State<'_, AppState>,
    query: String,
    per_kind: Option<i64>,
) -> CmdResult<QuickSearchResults> {
    Ok(jp_api::search::QuickSearch::run(&state.corpus(), jp_api::search::QuickSearchArgs { query, per_kind })?)
}

/// 按 id 取人。命令面板点一条人物结果时用它定位。
#[tauri::command(async)]
pub fn person_by_id(
    state: State<'_, AppState>,
    person_id: i64,
) -> CmdResult<Option<PersonSummary>> {
    Ok(state.corpus().person_by_id(person_id)?)
}

// ────────────────────────────── 导入 ──────────────────────────────

/// 复核用的一条。不把整个 `ScannedTrack` 端上去——那里面一半字段
/// 是推断过程的中间产物，UI 用不上，白白撑大 payload。
/// 计划的形状在 `jp-import`，macOS 客户端用的是同一份
pub use jp_import::{PlanItemView, ScanResult};

/// 扫描一个目录（或单个音频文件），和现有曲库比对，返回一份计划供复核。
///
/// **只读，什么都不写。** 真正写库要再调一次 `run_import`。
// 遍历整个音乐目录、逐个文件读 tag，几百首要好几秒到几十秒——同步 command 跑在主线程上会让整个窗口冻住
#[tauri::command(async)]
pub fn scan_folder(
    state: State<'_, AppState>,
    path: String,
    max_depth: Option<usize>,
) -> CmdResult<ScanResult> {
    let root = std::path::Path::new(&path);
    if !root.exists() {
        return Err(anyhow::anyhow!("路径不存在：{path}").into());
    }
    Ok(plan_targets(&state, &[path], max_depth)?)
}

/// 扫描一批**具体的文件**（也允许夹着目录），同上只读。
///
/// 为什么需要它：以前只能选整个文件夹，而「音乐 App 下载目录里新增的那一首」
/// 没法单独导——用户得么把文件挪进一个临时目录，要么扫整个目录再在几百条
/// 计划里找那一条。`scan_dir` 本来就认单个文件，缺的只是一个入口。
// 同 `scan_folder`——同步 command 跑在主线程上会让整个窗口冻住
#[tauri::command(async)]
pub fn scan_files(
    state: State<'_, AppState>,
    paths: Vec<String>,
    max_depth: Option<usize>,
) -> CmdResult<ScanResult> {
    if paths.is_empty() {
        return Err(anyhow::anyhow!("一个文件都没选").into());
    }
    for path in &paths {
        if !std::path::Path::new(path).exists() {
            return Err(anyhow::anyhow!("路径不存在：{path}").into());
        }
    }
    Ok(plan_targets(&state, &paths, max_depth)?)
}

/// 扫 + 比对 + 记下待确认的结果。`scan_folder` 和 `scan_files` 的共同实现。
///
/// 扫哪些、怎么去重、怎么报「选中的不是音频」都在 [`jp_import::scan_targets`]。
fn plan_targets(
    state: &AppState,
    paths: &[String],
    max_depth: Option<usize>,
) -> anyhow::Result<ScanResult> {
    // 先读现有曲库：库里有、大小和修改时间都没变的文件不再读标签
    let index = jp_import::LibraryIndex::from_corpus(&state.corpus())?;
    let (tracks, ignored) = jp_import::scan_targets_known(paths, max_depth.unwrap_or(8), Some(&index));
    let result = review(state, &tracks, &index, ignored);

    // 记下扫描结果，等确认。存扫描结果而不是计划：导入时会重新算，
    // 免得扫描之后库变了导致 id 分配失效。
    *state.pending_scan() = tracks;

    Ok(result)
}

/// 扫描结果 → 给界面复核的那份计划（[`jp_import::review`]）。**只算，不记**。
fn review(
    state: &AppState,
    tracks: &[jp_import::ScannedTrack],
    index: &jp_import::LibraryIndex,
    ignored: Vec<String>,
) -> ScanResult {
    jp_import::review(tracks, index, state.analyzer().is_some(), ignored)
}

/// 去看的一个文件夹，和在里面找到了多少。
pub use jp_library::discovery::{WatchedFolderView, NewAudio};

/// 看看语料库的文件夹里有没有还没导入的音频：库里的歌所在的那些文件夹，加上语料库目录自己
/// （范围怎么定见 `jp_import::watch`）。启动时界面调一次，导入页上也能手动再查。
///
/// **只读，而且不记成待导入的一批**——和 `scan_folder` 不同。它是启动时自己跑的，
/// 不能顶掉用户在导入页扫出来、正等着确认的那一批。要导的话，界面拿这里的路径再调 `scan_files`。
///
/// `ignoredFolders` / `ignoredFiles` 是用户说过「别再看 / 别再提」的，清单由界面记着。
// 要翻好几个目录、给没见过的文件读 tag，不能占着主线程
#[tauri::command]
pub async fn library_new_audio<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    ignored_folders: Option<Vec<String>>,
    ignored_files: Option<Vec<String>>,
) -> CmdResult<NewAudio> {
    blocking(app, move |state| {
        // 扫目录、读标签期间不占会话锁。
        let corpus = jp_corpus::Corpus::open(&state.db_path)?;
        jp_library::discovery::new_audio(&corpus, &state.project_root(),
            &ignored_folders.unwrap_or_default(), &ignored_files.unwrap_or_default(), state.analyzer().is_some())
    })
    .await
}

/// 一次导入的进度。`import://progress` 事件。
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportProgress {
    pub done: usize,
    pub total: usize,
    /// 刚导完的那首，给界面显示「正在导：…」
    pub title: String,
    pub finished: bool,
    pub cancelled: bool,
}

/// 把复核过的那批真正写进库。
///
/// **跑在阻塞线程池里**：几百首歌连带分词要好几分钟，原来这是个同步 command，
/// 直接占着主线程——整个窗口在导完之前一动不动，连进度都显示不了。
///
/// 一首歌一个事务，所以中途 [`cancel_import`] 停下来是安全的：
/// 停在哪儿，哪儿之前的就是真导进去了，之后一行都没写。
#[tauri::command]
pub async fn run_import<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    tokenize: Option<bool>,
    fetch_lyrics: Option<bool>,
) -> CmdResult<crate::library_admin::Maintained<jp_import::ImportReport>> {
    let handle = app.clone();
    blocking(app, move |state| {
        let tracks = state.pending_scan().clone();
        anyhow::ensure!(!tracks.is_empty(), "没有待导入的条目，先调 scan_folder");
        let analyzer = if tokenize.unwrap_or(true) {
            state.analyzer()
        } else {
            None
        };

        let job = state.import_job();
        let guard = job
            .start()
            .ok_or_else(|| anyhow::anyhow!("已经有一个导入在跑"))?;

        let report = {
            let mut corpus = state.corpus();
            // 拿当前曲库重新算计划：扫描到确认之间库可能已经变了
            let index = jp_import::LibraryIndex::from_corpus(&corpus)?;
            let plan = jp_import::plan(&tracks, &index);
            let total = plan.to_import().count();
            jp_import::execute_cancellable(
                corpus.connection_mut(),
                &plan,
                analyzer.as_deref(),
                |track, done, _| {
                    let _ = handle.emit(
                        "import://progress",
                        ImportProgress {
                            done,
                            total,
                            title: track.title.clone(),
                            ..Default::default()
                        },
                    );
                },
                &|| job.cancelled(),
            )?
        };
        drop(guard);
        let _ = handle.emit(
            "import://progress",
            ImportProgress {
                done: report.tracks.len(),
                total: report.tracks.len(),
                finished: true,
                cancelled: report.cancelled,
                ..Default::default()
            },
        );

        // 文件里内嵌了封面的，导完就落一张到 raw/covers，不用等刮削
        let covers = crate::scrape::save_imported_covers(state, &report);
        if covers > 0 {
            crate::log::info(format!("导入时从文件里取出 {covers} 张内嵌封面"));
        }

        // 导完就清掉，避免同一批被点两次
        state.pending_scan().clear();
        // 新歌追加进 metadata/songs.csv（Python 版加歌时也追加）
        let csv = crate::library_admin::sync_imported(state, &report);
        if fetch_lyrics.unwrap_or(false) {
            let ids = report.tracks.iter().filter(|t| matches!(t.outcome,jp_import::Outcome::Imported { .. })).map(|t|t.song_id.clone()).collect();
            let options = state.timed_lyrics.lock().unwrap_or_else(|e| e.into_inner()).options();
            if let Err(error) = crate::lyric_upgrade::enqueue(handle.clone(), state.lyric_upgrades.clone(), state.db_path.clone(), state.lyrics_dir.clone(), ids, options) {
                crate::log::warn(format!("导入后歌词队列启动失败：{error:#}"));
            }
        }
        Ok(crate::library_admin::Maintained { report, csv })
    })
    .await
}

// ────────────────────────────── 统计 ──────────────────────────────

/// 统计要扫整张 tokens 表（报告一次一两百毫秒），同步命令会卡住主线程，放进阻塞线程池
async fn blocking<R: tauri::Runtime, T: Send + 'static>(
    app: tauri::AppHandle<R>,
    job: impl FnOnce(&AppState) -> anyhow::Result<T> + Send + 'static,
) -> CmdResult<T> {
    let value = tauri::async_runtime::spawn_blocking(move || {
        use tauri::Manager;
        job(&app.state::<AppState>())
    })
    .await
    .map_err(|err| anyhow::anyhow!("统计线程出错：{err}"))??;
    Ok(value)
}

/// 统计表：词元 × 词性的频次，带 JLPT。可按演唱者、只看日文筛选。对应 Python 版统计页。
#[tauri::command]
pub async fn stats_frequency<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    pos: Option<String>,
    filter: Option<jp_corpus::stats::StatsFilter>,
    limit: Option<usize>,
) -> CmdResult<Vec<jp_corpus::stats::FrequencyRow>> {
    blocking(app, move |state| {
        let pos = pos.filter(|p| !p.is_empty());
        jp_corpus::stats::frequency_table(
            state.corpus().connection(),
            pos.as_deref(),
            &filter.unwrap_or_default(),
            limit.unwrap_or(300).clamp(1, 5000),
        )
    })
    .await
}

pub use jp_corpus::stats::StatsReport;

/// 语料统计报告（TTR / STTR / Hapax / 词性分布 / 覆盖率）。对应 Python 版报告页。
#[tauri::command]
pub async fn stats_report<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    filter: Option<jp_corpus::stats::StatsFilter>,
) -> CmdResult<StatsReport> {
    blocking(app, move |state| {
        jp_corpus::stats::stats_report(state.corpus().connection(), &filter.unwrap_or_default())
    })
    .await
}

// ──────────────────────── 语料质量与来源追踪 ────────────────────────

/// 整个库的语料质量：歌词来源、完整度、问题分布、分词状态、用过的分词器、最需要看一眼的歌
#[tauri::command]
pub async fn quality_overview<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    limit: Option<usize>,
) -> CmdResult<jp_corpus::lineage::QualityOverview> {
    blocking(app, move |state| jp_corpus::lineage::quality_overview(state.corpus().connection(), limit.unwrap_or(50).clamp(1, 500))).await
}

/// 一首歌的来源与质量：歌词各版本和校验结果、逐行时间戳置信度和分词状态、分词器、字段来源、修订历史
#[tauri::command(async)]
pub fn song_lineage(state: State<'_, AppState>, song_id: String) -> CmdResult<jp_corpus::lineage::SongLineage> {
    Ok(jp_corpus::lineage::song_lineage(state.corpus().connection(), &song_id)?)
}

/// 一个歌手的资料各字段从哪来（MusicBrainz / Deezer / 你换的），带置信度
#[tauri::command(async)]
pub fn artist_provenance(state: State<'_, AppState>, name: String) -> CmdResult<Vec<jp_corpus::lineage::FieldProvenance>> {
    Ok(jp_corpus::lineage::provenance(state.corpus().connection(), "artist", &name)?)
}

/// 一版歌词挂上时的原文。老库补登记的版本没有原文，是 null
#[tauri::command(async)]
pub fn lyric_version_raw(state: State<'_, AppState>, version_id: i64) -> CmdResult<Option<String>> {
    Ok(jp_corpus::lineage::version_raw(state.corpus().connection(), version_id)?.and_then(|(_, raw)| raw))
}

/// 把以前的某一版歌词恢复成当前版（记成新的一版，历史不抹）
#[tauri::command]
pub async fn lyrics_restore_version<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    song_id: String,
    version_id: i64,
) -> CmdResult<crate::lyrics::Attached> {
    blocking(app, move |state| {
        let lyrics_dir = state.lyrics_dir.clone();
        let mut corpus = state.corpus();
        crate::lyrics::restore_version(corpus.connection_mut(), &lyrics_dir, &song_id, version_id, state.analyzer().as_deref())
    })
    .await
}

/// 逐行编辑歌词：改错字、补行、删行、挪时间戳。存成新的一版（旧版能恢复），并记一条修订
#[tauri::command]
pub async fn lyrics_save_lines<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    song_id: String,
    lines: Vec<crate::lyrics::EditedLine>,
    note: Option<String>,
) -> CmdResult<crate::lyrics::Attached> {
    blocking(app, move |state| {
        let lyrics_dir = state.lyrics_dir.clone();
        let mut corpus = state.corpus();
        crate::lyrics::save_edited_lines(
            corpus.connection_mut(),
            &lyrics_dir,
            &song_id,
            &lines,
            note.as_deref().unwrap_or(""),
            state.analyzer().as_deref(),
        )
    })
    .await
}

/// 存打轴结果：只改时间不改字，存成新的一版歌词（见 [`crate::lyrics::save_timed_lines`]）
#[tauri::command]
pub async fn lyrics_save_timing<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    song_id: String,
    lines: Vec<crate::lyrics::TimedEditLine>,
    note: Option<String>,
) -> CmdResult<crate::lyrics::Attached> {
    blocking(app, move |state| {
        let lyrics_dir = state.lyrics_dir.clone();
        let mut corpus = state.corpus();
        crate::lyrics::save_timed_lines(
            corpus.connection_mut(),
            &lyrics_dir,
            &song_id,
            &lines,
            note.as_deref().unwrap_or(""),
            state.analyzer().as_deref(),
        )
    })
    .await
}

/// 拿库里现有的歌词行重新校验（补了时长之后、或者想刷新一下结论）。不给 song_id 就是整个库。返回校验了几首
#[tauri::command]
pub async fn lyrics_revalidate<R: tauri::Runtime>(app: tauri::AppHandle<R>, song_id: Option<String>) -> CmdResult<usize> {
    blocking(app, move |state| {
        let mut corpus = state.corpus();
        jp_lyrics::management::revalidate(corpus.connection_mut(), song_id)
    })
    .await
}

/// 手动定一首歌的歌词语言（ja / en / ko / zh / mixed；空串是清掉）。手定的值按歌词推断不再覆盖
#[tauri::command(async)]
pub fn song_set_language(state: State<'_, AppState>, song_id: String, language: String) -> CmdResult<()> {
    let corpus = state.corpus();
    let conn = corpus.connection();
    let language = language.trim();
    let tx = conn.unchecked_transaction()?;
    tx.execute("UPDATE songs SET language=NULLIF(?1,'') WHERE id=?2", rusqlite::params![language, song_id])?;
    jp_corpus::lineage::set_provenance(&tx, "song", &song_id, "language", "manual", "", None)?;
    jp_corpus::lineage::log(
        &tx,
        &jp_corpus::lineage::Revision {
            song_id: song_id.clone(),
            kind: "metadata_edited".into(),
            after: Some(serde_json::json!({ "language": language })),
            actor: "user".into(),
            ..Default::default()
        },
    )?;
    tx.commit()?;
    Ok(())
}

// ───────────────────────── 子语料与可复现分析 ─────────────────────────

/// 建子语料时可选的值：年份范围、流派、语言
#[tauri::command]
pub async fn subcorpus_facets<R: tauri::Runtime>(app: tauri::AppHandle<R>) -> CmdResult<jp_corpus::runs::FilterFacets> {
    blocking(app, move |state| jp_corpus::runs::facets(state.corpus().connection())).await
}

/// 按条件预览范围：多少首歌、多少行（不存）
#[tauri::command]
pub async fn subcorpus_preview<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    filter: jp_corpus::stats::StatsFilter,
) -> CmdResult<jp_corpus::runs::Scope> {
    blocking(app, move |state| {
        let mut scope = jp_corpus::runs::scope(state.corpus().connection(), &filter)?;
        // 预览只要数目，不把几百首歌的清单传给界面
        scope.songs.clear();
        Ok(scope)
    })
    .await
}

#[tauri::command]
pub async fn subcorpus_list<R: tauri::Runtime>(app: tauri::AppHandle<R>) -> CmdResult<Vec<jp_corpus::runs::SavedSubcorpus>> {
    blocking(app, move |state| jp_corpus::runs::subcorpora(state.corpus().connection())).await
}

#[tauri::command]
pub async fn subcorpus_save<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    name: String,
    filter: jp_corpus::stats::StatsFilter,
    note: Option<String>,
) -> CmdResult<jp_corpus::runs::SavedSubcorpus> {
    blocking(app, move |state| {
        jp_corpus::runs::save_subcorpus(state.corpus().connection(), &name, &filter, note.as_deref().unwrap_or(""))
    })
    .await
}

#[tauri::command(async)]
pub fn subcorpus_delete(state: State<'_, AppState>, id: i64) -> CmdResult<bool> {
    Ok(jp_corpus::runs::delete_subcorpus(state.corpus().connection(), id)?)
}

/// 跑一次分析并存下来：条件、范围（每首歌和它的歌词版本）、分词器、口径、结果
#[tauri::command]
pub async fn analysis_run<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    spec: jp_corpus::runs::AnalysisSpec,
    filter: Option<jp_corpus::stats::StatsFilter>,
    label: Option<String>,
) -> CmdResult<jp_corpus::runs::AnalysisRun> {
    let version = app.package_info().version.to_string();
    blocking(app, move |state| {
        jp_corpus::runs::run(
            state.corpus().connection(),
            &spec,
            &filter.unwrap_or_default(),
            label.as_deref().unwrap_or(""),
            &version,
            None,
        )
    })
    .await
}

#[tauri::command]
pub async fn analysis_list<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    limit: Option<i64>,
) -> CmdResult<Vec<jp_corpus::runs::AnalysisSummary>> {
    blocking(app, move |state| jp_corpus::runs::list(state.corpus().connection(), limit.unwrap_or(100).clamp(1, 1000))).await
}

#[tauri::command]
pub async fn analysis_get<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    id: i64,
) -> CmdResult<Option<jp_corpus::runs::AnalysisRun>> {
    blocking(app, move |state| jp_corpus::runs::get(state.corpus().connection(), id)).await
}

/// 拿一条记录的条件和参数在现在的库上重跑，另存一条，并说明和原来差在哪
#[tauri::command]
pub async fn analysis_rerun<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    id: i64,
) -> CmdResult<jp_corpus::runs::Comparison> {
    let version = app.package_info().version.to_string();
    blocking(app, move |state| jp_corpus::runs::rerun(state.corpus().connection(), id, &version)).await
}

/// 任意两条记录逐项对比
#[tauri::command]
pub async fn analysis_compare<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    before: i64,
    after: i64,
) -> CmdResult<jp_corpus::runs::Comparison> {
    blocking(app, move |state| {
        let corpus = state.corpus();
        let get = |id| jp_corpus::runs::get(corpus.connection(), id)?.ok_or_else(|| anyhow::anyhow!("找不到分析记录 {id}"));
        Ok(jp_corpus::runs::compare(&get(before)?, &get(after)?))
    })
    .await
}

#[tauri::command(async)]
pub fn analysis_delete(state: State<'_, AppState>, id: i64) -> CmdResult<bool> {
    Ok(jp_corpus::runs::delete(state.corpus().connection(), id)?)
}

/// 挖词报告：读 Anki 的 collection（复制一份再读），写 `output/corpus_report.html` 并用浏览器打开。
/// 对应 PyQt 版菜单「生成挖词报告…」。`now` 是界面给的本地时间（`YYYY-MM-DD HH:MM`）。
#[tauri::command]
pub async fn anki_mining_report<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    now: String,
    deck_contains: Option<String>,
) -> CmdResult<crate::anki_report::MiningReportResult> {
    blocking(app, move |state| {
        let collection = jp_anki::learning::find_collection().ok_or_else(|| {
            anyhow::anyhow!("找不到 Anki 的 collection.anki2：装了 Anki 并且至少打开过一次吗？")
        })?;
        let levels = crate::anki_report::jlpt_levels(state.corpus().connection())?;
        let root = state
            .db_path
            .parent()
            .map(std::path::Path::to_path_buf)
            .unwrap_or_default();
        let mut result = crate::anki_report::generate(
            &root,
            &collection,
            &levels,
            &now,
            deck_contains.as_deref().unwrap_or(""),
        )?;
        if let Err(err) = crate::anki_report::open_in_browser(std::path::Path::new(&result.path)) {
            result.open_error = format!("{err:#}");
        }
        Ok(result)
    })
    .await
}

/// 把界面生成的文本（统计报告 TXT、检索结果 CSV、挖词报告 HTML）写到用户在保存对话框里选的位置。
/// 只写这几种扩展名，免得被拿去覆盖别的文件。
#[tauri::command(async)]
pub fn export_text(path: String, content: String) -> CmdResult<()> {
    Ok(jp_corpus::export::text(path, content)?)
}

/// 把界面画好的图（统计页的词云）写到保存对话框选的位置。只写 .png，理由同上。
#[tauri::command(async)]
pub fn export_png(path: String, bytes: Vec<u8>) -> CmdResult<()> {
    Ok(jp_corpus::export::png(path, bytes)?)
}

// ────────────────────────────── 曲库维护 ──────────────────────────────

/// 改曲目信息（歌名、歌手、年份、专辑、流派）。署名、专辑、分词校正跟着改，`metadata/songs.csv` 同步。
#[tauri::command(async)]
pub fn library_edit_song(
    state: State<'_, AppState>,
    song_id: String,
    edit: jp_import::maintain::SongEdit,
) -> CmdResult<crate::library_admin::Maintained<jp_import::maintain::EditReport>> {
    Ok(crate::library_admin::edit_song(&state, &song_id, &edit)?)
}

/// 删一首歌：库里挂在它身上的都删（分词校正留着，重导时恢复），不删音频文件。
#[tauri::command(async)]
pub fn library_delete_song(
    state: State<'_, AppState>,
    song_id: String,
) -> CmdResult<crate::library_admin::Maintained<crate::library_admin::DeleteResult>> {
    Ok(crate::library_admin::delete_song(&state, &song_id)?)
}

// ── 曲库 › 来源：音乐文件夹（命令定义在 jp_api::sources） ──

#[tauri::command(async)]
pub fn library_sources(state: State<'_, AppState>) -> CmdResult<Vec<jp_corpus::library_sources::SourceView>> {
    Ok(jp_api::sources::LibrarySources::run(&state.corpus(), jp_api::NoArgs {})?)
}

#[tauri::command(async)]
pub fn library_sources_add(
    state: State<'_, AppState>,
    folders: Vec<jp_api::sources::FolderArg>,
) -> CmdResult<Vec<jp_corpus::library_sources::SourceView>> {
    Ok(jp_api::sources::LibrarySourcesAdd::run(&state.corpus(), jp_api::sources::AddArgs { folders })?)
}

#[tauri::command(async)]
pub fn library_source_set_enabled(
    state: State<'_, AppState>,
    id: i64,
    enabled: bool,
) -> CmdResult<Vec<jp_corpus::library_sources::SourceView>> {
    Ok(jp_api::sources::LibrarySourceSetEnabled::run(&state.corpus(), jp_api::sources::SetEnabledArgs { id, enabled })?)
}

/// 扫一个文件夹对账。要翻整个目录，放进阻塞线程池；用自己的连接，不占会话锁
#[tauri::command]
pub async fn library_source_plan<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    id: i64,
) -> CmdResult<jp_api::sources::SourcePlanView> {
    blocking(app, move |state| {
        let corpus = jp_corpus::Corpus::open_writable(&state.db_path)?;
        jp_api::sources::LibrarySourcePlan::run(&corpus, jp_api::sources::SourceIdArgs { id })
    })
    .await
}

/// 确认对账。刷新变了的文件要重读标签，放进阻塞线程池
#[tauri::command]
pub async fn library_source_apply<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    id: i64,
    refresh: Option<Vec<String>>,
    restore: Option<Vec<String>>,
    relink: Option<Vec<jp_api::sources::RelinkArg>>,
    move_out: Option<Vec<String>>,
) -> CmdResult<jp_api::sources::AppliedView> {
    blocking(app, move |state| {
        state.flush_session();
        let args = jp_api::sources::ApplyArgs { id, refresh, restore, relink, move_out };
        jp_api::sources::LibrarySourceApply::run(&state.corpus(), args)
    })
    .await
}

#[tauri::command(async)]
pub fn library_removed_songs(state: State<'_, AppState>) -> CmdResult<Vec<jp_corpus::library_sources::RemovedSong>> {
    Ok(jp_api::sources::LibraryRemovedSongs::run(&state.corpus(), jp_api::NoArgs {})?)
}

#[tauri::command(async)]
pub fn library_restore_songs(state: State<'_, AppState>, ids: Vec<String>) -> CmdResult<usize> {
    Ok(jp_api::sources::LibraryRestoreSongs::run(&state.corpus(), jp_api::sources::SongIdsArgs { ids })?)
}

/// 一首歌的歌词同步失败
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricSyncFailure {
    pub song_id: String,
    pub error: String,
}

/// 歌词同步的结果
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricSyncReport {
    /// 挂上了新的一版
    pub updated: Vec<String>,
    /// 看过了，不用换（你选了别的来源、或者内容没变）
    pub unchanged: usize,
    pub failed: Vec<LyricSyncFailure>,
}

/// 音频或旁边的歌词文件变了之后，逐首同步歌词（见 `jp_lyrics::sources::sync_local`）。
/// 对账确认后界面对「文件变了」「歌词文件变了」的歌调它。要分词，放进阻塞线程池；一首一个事务，
/// 一首出错不影响其余
#[tauri::command]
pub async fn library_sync_lyrics<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    song_ids: Vec<String>,
) -> CmdResult<LyricSyncReport> {
    blocking(app, move |state| {
        state.flush_session();
        let lyrics_dir = state.lyrics_dir.clone();
        let analyzer = state.analyzer();
        let mut report = LyricSyncReport::default();
        for id in song_ids {
            let mut corpus = state.corpus();
            match jp_lyrics::sources::sync_local(corpus.connection_mut(), &lyrics_dir, &id, None, analyzer.as_deref()) {
                Ok(Some(_)) => report.updated.push(id),
                Ok(None) => report.unchanged += 1,
                Err(err) => report.failed.push(LyricSyncFailure { song_id: id, error: format!("{err:#}") }),
            }
        }
        Ok(report)
    })
    .await
}

/// 还没有音乐文件夹时，按库里歌的位置建议几个（要知道项目目录，所以不在 jp-api）
#[tauri::command(async)]
pub fn library_source_suggestions(state: State<'_, AppState>) -> CmdResult<jp_library::sources::Suggestions> {
    Ok(jp_library::sources::suggestions(&state.corpus(), &state.project_root())?)
}

/// 移除一个音乐文件夹。歌移出（可恢复）或彻底删除；彻底删除要删封面和变调缓存，所以不在 jp-api
#[tauri::command(async)]
pub fn library_source_remove(
    state: State<'_, AppState>,
    id: i64,
    mode: jp_library::sources::RemoveMode,
) -> CmdResult<jp_library::sources::Removed> {
    Ok(crate::library_admin::remove_source(&state, id, mode)?)
}

/// 音频文件找不到的曲目。
#[tauri::command(async)]
pub fn library_missing_audio(
    state: State<'_, AppState>,
) -> CmdResult<Vec<jp_import::maintain::MissingAudio>> {
    Ok(crate::library_admin::missing_audio(&state)?)
}

/// 扫一个目录给丢了音频的歌找新文件（只读）。目录大时要几秒，放进阻塞线程池。
#[tauri::command]
pub async fn library_suggest_relinks<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    folder: String,
) -> CmdResult<Vec<jp_import::maintain::RelinkSuggestion>> {
    let suggestions = tauri::async_runtime::spawn_blocking(move || {
        use tauri::Manager;
        crate::library_admin::suggest_relinks(
            &app.state::<AppState>(),
            std::path::Path::new(&folder),
        )
    })
    .await
    .map_err(|err| anyhow::anyhow!("扫描线程出错：{err}"))??;
    Ok(suggestions)
}

/// 把这些歌的音频换成新文件。一首一个事务，逐首报结果。
#[tauri::command(async)]
pub fn library_relink_audio(
    state: State<'_, AppState>,
    links: Vec<crate::library_admin::RelinkRequest>,
) -> CmdResult<crate::library_admin::RelinkBatch> {
    Ok(crate::library_admin::relink_audio(&state, &links)?)
}

/// 取消导入。复核界面点「取消」、以及导入过程中点「停止」都调它。
///
/// 两件事一起做：
///
/// * 丢弃上一次扫描的结果（还没开始导的情况）；
/// * 给正在跑的导入置取消标志——它每导完一首问一次，所以最多再多导一首。
///   **这是安全的**：一首歌一个事务，停在哪儿哪儿之前就是真导进去了。
///
/// 原来它只做第一件事，导入中点「取消」什么都不会发生（而且那时候
/// 整个窗口还是卡住的，连按钮都点不了）。
#[tauri::command]
pub fn cancel_import(state: State<'_, AppState>) -> CmdResult<()> {
    state.import_job().request_cancel();
    state.pending_scan().clear();
    Ok(())
}

// ────────────────────────────── 刮削 ──────────────────────────────

pub use crate::scrape::ReviewItem;

#[tauri::command(async)]
pub fn scrape_summary(state: State<'_, AppState>) -> CmdResult<jp_scraper::ScrapeSummary> {
    Ok(crate::scrape::summary(state.corpus().connection())?)
}

/// 复核队列。默认取需要人工确认的，也可以点名要别的状态。
#[tauri::command(async)]
pub fn scrape_review_queue(
    state: State<'_, AppState>,
    statuses: Option<Vec<String>>,
    limit: Option<i64>,
) -> CmdResult<Vec<ReviewItem>> {
    Ok(crate::scrape::review_queue(state.corpus().connection(), statuses, limit)?)
}

/// 某个文件的尝试历史。「这首为什么反复失败」用它回答。
#[tauri::command(async)]
pub fn scrape_attempts(
    state: State<'_, AppState>,
    file_path: String,
    limit: Option<i64>,
) -> CmdResult<Vec<jp_scraper::ScrapeAttempt>> {
    let corpus = state.corpus();
    let store = jp_scraper::ScrapeStore::new(corpus.connection());
    store.ensure_schema()?;
    Ok(store.attempts(&file_path, limit.unwrap_or(20))?)
}

/// 刮一首。同步跑，一两秒。
#[tauri::command(async)]
pub fn scrape_track(
    state: State<'_, AppState>,
    song_id: String,
) -> CmdResult<jp_scraper::ScrapeSummary> {
    // 要联网（识别 + 下封面），用自己的连接，见 `own_connection`
    let conn = &own_connection(&state)?;
    let options = state.timed_lyrics.lock().unwrap_or_else(|e| e.into_inner()).options();
    Ok(crate::scrape::scrape_track(conn, &state.covers_dir, &song_id, crate::scrape::apple_source(&options))?)
}

/// 批量刮削，后台跑。进度走 `scrape://progress` 事件。
///
/// `only_missing` 为真（默认）时只刮还没成功过的，重跑幂等。
#[tauri::command(async)]
pub fn scrape_start<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: State<'_, AppState>,
    only_missing: Option<bool>,
    limit: Option<i64>,
) -> CmdResult<usize> {
    let song_ids = crate::scrape::songs_to_scrape(
        state.corpus().connection(),
        only_missing.unwrap_or(true),
        limit.unwrap_or(1000),
    )?;
    let total = song_ids.len();
    crate::scrape::spawn_batch(
        app,
        state.scrape_job(),
        state.db_path.clone(),
        state.covers_dir.clone(),
        song_ids,
        state.timed_lyrics.lock().unwrap_or_else(|e| e.into_inner()).options(),
    )?;
    Ok(total)
}

/// 一键刮削：识别曲目 → 歌手照片 → 补封面 → 补专辑信息，后台按顺序跑完，进度走 `scrape://progress`
#[tauri::command(async)]
pub fn scrape_all_start<R: tauri::Runtime>(app: tauri::AppHandle<R>, state: State<'_, AppState>) -> CmdResult<()> {
    crate::scrape::spawn_all(
        app,
        state.scrape_job(),
        state.db_path.clone(),
        state.covers_dir.clone(),
        state.artists_dir.clone(),
        state.timed_lyrics.lock().unwrap_or_else(|e| e.into_inner()).options(),
    )?;
    Ok(())
}

/// 给已经识别过的歌补专辑信息（发行类型、曲目数）。返回要查的歌数，0 表示都齐了。
#[tauri::command(async)]
pub fn scrape_album_fill_start<R: tauri::Runtime>(app: tauri::AppHandle<R>, state: State<'_, AppState>) -> CmdResult<usize> {
    let targets = crate::scrape::album_fill_targets(state.corpus().connection())?;
    let total = targets.len();
    if total > 0 {
        crate::scrape::spawn_album_fill(app, state.scrape_job(), state.db_path.clone(), targets)?;
    }
    Ok(total)
}

#[tauri::command]
pub fn scrape_cancel(state: State<'_, AppState>) -> CmdResult<()> {
    state.scrape_job().request_cancel();
    Ok(())
}

#[tauri::command]
pub fn scrape_is_running(state: State<'_, AppState>) -> CmdResult<bool> {
    Ok(state.scrape_job().is_running())
}

/// 用户在复核界面选了一条候选。
///
/// 这是**人工决策**，所以状态直接置为 success 并留痕，
/// 重跑刮削不会把它冲掉。
#[tauri::command(async)]
pub fn scrape_accept(
    state: State<'_, AppState>,
    file_path: String,
    candidate_index: usize,
) -> CmdResult<crate::scrape::ManualApply> {
    // 最后一步要下封面，用自己的连接，见 `own_connection`
    let conn = &own_connection(&state)?;
    Ok(crate::scrape::accept_candidate(conn, &state.covers_dir, &file_path, candidate_index)?)
}

/// 会联网的命令用的连接：自己开一条，**不占共享的 `corpus()` 锁**。
///
/// 识别要走 MusicBrainz、封面一张十几秒。拿着共享锁联网的话，这段时间里翻曲库、
/// 查词、播放统计全都排在它后面。后台刮削作业一直是这么做的（见 `scrape::spawn`）；
/// 单首的这几个命令以前直接用了共享连接。WAL 下两条连接并发读写由 SQLite 协调，
/// rusqlite 默认 5 秒 busy timeout。
fn own_connection(state: &AppState) -> anyhow::Result<rusqlite::Connection> {
    let conn = rusqlite::Connection::open(&state.db_path)
        .map_err(|err| anyhow::anyhow!("打不开 {}：{err}", state.db_path.display()))?;
    conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL;")?;
    Ok(conn)
}

/// 用户跳过。重跑时不再自动处理它。
#[tauri::command(async)]
pub fn scrape_skip(
    state: State<'_, AppState>,
    file_path: String,
    reason: Option<String>,
) -> CmdResult<()> {
    Ok(crate::scrape::skip(state.corpus().connection(), &file_path, reason.as_deref())?)
}

/// 把失败的打回待刮，供「重试全部失败」用。
#[tauri::command(async)]
pub fn scrape_retry_failed(state: State<'_, AppState>) -> CmdResult<usize> {
    Ok(crate::scrape::retry_failed(state.corpus().connection())?)
}

// ────────────────────────── 歌手 / 专辑封面 ──────────────────────────

/// `artists` 表的一行 + 照片在不在。
pub use jp_library::people::ArtistRow;

/// 库里的歌手，连同已经刮到的资料。
/// 库的完整度：识别、曲目封面、专辑封面、歌词、时长各齐了多少。刮削页一行一行列出来。
/// 歌手照片不在这里——那一行要的是名单，走 [`artist_roster`]。
#[tauri::command(async)]
pub fn library_completeness(state: State<'_, AppState>) -> CmdResult<jp_corpus::completeness::Completeness> {
    Ok(state.corpus().completeness()?)
}

#[tauri::command(async)]
pub fn artist_roster(state: State<'_, AppState>) -> CmdResult<Vec<ArtistRow>> {
    Ok(jp_library::people::artist_roster(state.corpus().connection())?)
}

/// 刮一个歌手。同步，两三秒（MusicBrainz 限每秒一次）。
#[tauri::command(async)]
pub fn scrape_artist(
    state: State<'_, AppState>,
    name: String,
) -> CmdResult<crate::scrape::ArtistOutcome> {
    // 要联网（查歌手、下照片），用自己的连接，见 `own_connection`
    let conn = own_connection(&state)?;
    Ok(crate::scrape::scrape_artist_one(
        &conn,
        &state.artists_dir,
        &name,
    )?)
}

/// 用自己选的图片当歌手照片（刮削之后不再覆盖）。返回存下来的路径
#[tauri::command(async)]
pub fn artist_image_set(state: State<'_, AppState>, name: String, path: String) -> CmdResult<String> {
    let corpus = state.corpus();
    Ok(crate::scrape::set_artist_image(
        corpus.connection(),
        &state.artists_dir,
        &name,
        std::path::Path::new(&path),
    )?)
}

/// 不要手动换的照片了，用回刮削下的那张（没有就空着）
#[tauri::command(async)]
pub fn artist_image_reset(state: State<'_, AppState>, name: String) -> CmdResult<String> {
    let corpus = state.corpus();
    Ok(crate::scrape::reset_artist_image(corpus.connection(), &state.artists_dir, &name)?)
}

/// 批量刮歌手，后台跑。和曲目刮削共用一个作业标志——
/// 两边都要排 MusicBrainz 的队，同时跑只会互相拖慢。
#[tauri::command(async)]
pub fn scrape_artists_start<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: State<'_, AppState>,
    only_missing: Option<bool>,
) -> CmdResult<usize> {
    let names = {
        let corpus = state.corpus();
        crate::scrape::library_artists(corpus.connection(), only_missing.unwrap_or(true))?
    };
    let total = names.len();
    crate::scrape::spawn_artist_batch(
        app,
        state.scrape_job(),
        state.db_path.clone(),
        state.artists_dir.clone(),
        names,
    )?;
    Ok(total)
}

/// 用曲目封面填 `albums.artwork_path`。不额外发网络请求。
#[tauri::command(async)]
pub fn fill_album_artwork(state: State<'_, AppState>) -> CmdResult<usize> {
    let corpus = state.corpus();
    Ok(crate::scrape::fill_album_artwork(corpus.connection())?)
}

/// 给识别成功但没有封面的歌补封面。**不重新搜索**，用刮削时存下的候选，
/// 所以快（一首一两个请求），也不会动已经写好的 metadata。
#[tauri::command]
pub async fn scrape_backfill_covers<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
) -> CmdResult<crate::scrape::CoverBackfill> {
    blocking(app, move |state| {
        let covers = state.covers_dir.clone();
        // 曲目封面补上了，专辑封面也跟着能填
        crate::scrape::backfill_and_fill_albums(state.corpus().connection(), &covers)
    })
    .await
}

// ────────────────────────────── Anki ──────────────────────────────

/// Anki 那边现在什么情况。连不上不是错误——界面该显示指引。
#[tauri::command(async)]
pub fn anki_status(_state: State<'_, AppState>) -> CmdResult<crate::anki::AnkiStatus> {
    Ok(crate::anki::status())
}

/// 从 `since_ms`（本地今天零点的毫秒时间戳，前端算）起新建了几条制卡笔记。首页「今天制卡 N 张」用。
///
/// 找不到 collection（没装 Anki）返回 null，界面就不显示这一句——不是错误。
#[tauri::command(async)]
pub fn anki_notes_since(since_ms: i64) -> CmdResult<Option<usize>> {
    Ok(jp_anki::service::notes_since(since_ms)?)
}

/// 候选词表，按语料里的频次排，并标出 Anki 里已有 / 已学过的。
#[tauri::command(async)]
pub fn anki_words(
    state: State<'_, AppState>,
    pos: Option<Vec<String>>,
    min_count: Option<i64>,
    song_ids: Option<Vec<String>>,
    limit: Option<i64>,
    skip_studied: Option<bool>,
) -> CmdResult<Vec<jp_anki::WordCandidate>> {
    let defaults = jp_anki::PickOptions::default();
    let options = jp_anki::PickOptions {
        pos: pos.unwrap_or(defaults.pos),
        min_count: min_count.unwrap_or(defaults.min_count),
        song_ids: song_ids.unwrap_or_default(),
        limit: limit.unwrap_or(defaults.limit),
    };
    Ok(jp_anki::service::words(state.corpus().connection(), &options, skip_studied.unwrap_or(false))?)
}

/// 组一张卡看看。**不碰 Anki**，纯预览。
#[tauri::command(async)]
pub fn anki_preview(
    state: State<'_, AppState>,
    lemma: String,
    pos: Option<String>,
    max_examples: Option<usize>,
    max_dicts: Option<usize>,
) -> CmdResult<jp_anki::Card> {
    Ok(jp_anki::service::preview(state.corpus().connection(), &lemma, &pos.unwrap_or_default(), max_examples.unwrap_or(2), max_dicts)?)
}

/// 把「JPOP Corpus」笔记类型建好或更新到最新。返回是不是新建的。
#[tauri::command(async)]
pub fn anki_ensure_note_type(_state: State<'_, AppState>) -> CmdResult<bool> {
    let anki = crate::anki::client();
    jp_anki::export::prepare(&anki).map_err(|e| anyhow::anyhow!("{}", e.advice()).into())
}

/// 批量导出，后台跑。进度走 `anki://progress` 事件。
#[tauri::command(async)]
#[allow(clippy::too_many_arguments)]
pub fn anki_export_start<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: State<'_, AppState>,
    words: Vec<crate::anki::ExportItem>,
    deck: String,
    max_examples: Option<usize>,
    max_dicts: Option<usize>,
    dup_mode: Option<jp_anki::DupMode>,
    dup_scope: Option<jp_anki::DupScope>,
    clip_audio: Option<bool>,
) -> CmdResult<usize> {
    jp_anki::service::validate_selection(&words, &deck)?;
    let total = words.len();
    let mut options = crate::anki::options(deck, max_examples.unwrap_or(2), max_dicts);
    options.dup_mode = dup_mode.unwrap_or_default();
    options.dup_scope = dup_scope.unwrap_or_default();
    // 默认切音频，和 Python 的默认一致
    options.clip_audio = clip_audio.unwrap_or(true);
    crate::anki::spawn_export(app, state.anki_job(), state.db_path.clone(), words, options)?;
    Ok(total)
}

#[tauri::command]
pub fn anki_cancel(state: State<'_, AppState>) -> CmdResult<()> {
    state.anki_job().request_cancel();
    Ok(())
}

#[tauri::command]
pub fn anki_is_running(state: State<'_, AppState>) -> CmdResult<bool> {
    Ok(state.anki_job().is_running())
}

/// 更新选中的词：只重查读音、释义、JLPT、音高、词频、词性，不动例句和音频。后台跑。
#[tauri::command(async)]
pub fn anki_update_start<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: State<'_, AppState>,
    words: Vec<crate::anki::ExportItem>,
    deck: String,
    dup_scope: Option<jp_anki::DupScope>,
) -> CmdResult<usize> {
    jp_anki::service::validate_selection(&words, &deck)?;
    let total = words.len();
    crate::anki::spawn_update(
        app,
        state.anki_job(),
        state.db_path.clone(),
        words,
        deck,
        dup_scope.unwrap_or_default(),
    )?;
    Ok(total)
}

/// 刷新之前报个数：范围内有几张 JPOP Corpus 旧卡。只读，不改任何东西。
///
/// 一千多张卡要分十几批问 Anki，放到后台线程里，免得界面卡住。
#[tauri::command]
pub async fn anki_refresh_preview(
    deck: String,
    scope: Option<jp_anki::RefreshScope>,
) -> CmdResult<usize> {
    let scope = scope.unwrap_or_default();
    let count =
        tauri::async_runtime::spawn_blocking(move || crate::anki::refresh_preview(&deck, scope))
            .await
            .map_err(|err| anyhow::anyhow!("统计旧卡时出错：{err}"))??;
    Ok(count)
}

/// 刷新旧牌组：范围内每张 JPOP Corpus 卡重查词典字段，不动例句和音频。后台跑。
#[tauri::command(async)]
pub fn anki_refresh_start<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: State<'_, AppState>,
    deck: String,
    scope: Option<jp_anki::RefreshScope>,
) -> CmdResult<()> {
    jp_anki::service::validate_deck(&deck)?;
    crate::anki::spawn_refresh(
        app,
        state.anki_job(),
        state.db_path.clone(),
        deck,
        scope.unwrap_or_default(),
    )?;
    Ok(())
}

// ────────────────────────────── 分词校正 ──────────────────────────────

/// 打开编辑器时取一行的分词。行不存在返回 null。
#[tauri::command(async)]
pub fn token_correction(
    state: State<'_, AppState>,
    utterance_id: i64,
) -> CmdResult<Option<jp_corpus::CorrectionView>> {
    Ok(state.corpus().token_correction(utterance_id)?)
}

/// 保存校正：改写 tokens 并记下校正，下次检索立即生效。
#[tauri::command(async)]
pub fn save_token_correction(
    state: State<'_, AppState>,
    utterance_id: i64,
    tokens: Vec<jp_corpus::TokenEdit>,
) -> CmdResult<()> {
    state.corpus().save_token_correction(utterance_id, &tokens)?;
    annotate_line(&state, utterance_id);
    Ok(())
}

/// 校正改写了一行的 token：给这一行补上形态信息。没词典或失败时留空，后台作业下次会补
fn annotate_line(state: &AppState, utterance_id: i64) {
    let Some(analyzer) = state.analyzer() else { return };
    if let Err(err) = jp_import::annotate::annotate_utterance(state.corpus().connection(), utterance_id, &analyzer) {
        crate::log::warn(format!("校正后补形态信息失败（第 {utterance_id} 行）：{err:#}"));
    }
}

/// 撤销校正，回到第一次校正前的分词。返回是否真的撤销了。
#[tauri::command(async)]
pub fn revert_token_correction(state: State<'_, AppState>, utterance_id: i64) -> CmdResult<bool> {
    let reverted = state.corpus().revert_token_correction(utterance_id)?;
    if reverted {
        annotate_line(&state, utterance_id);
    }
    Ok(reverted)
}

// ---------------------------------------------------------------- 词典（Yomitan 格式）

/// 已导入的词典，按界面顺序。还没导入过时返回空表（不新建库文件）。
#[tauri::command(async)]
pub fn dict_list(state: State<'_, AppState>) -> CmdResult<Vec<jp_dict::store::DictionaryInfo>> {
    Ok(state
        .with_dictionaries(false, |store| store.dictionaries())?
        .unwrap_or_default())
}

/// 旧版（PyQt）登记过的词典包，给「从旧版迁移」用。只读 corpus.db。
#[tauri::command(async)]
pub fn dict_legacy_sources(
    state: State<'_, AppState>,
) -> CmdResult<Vec<crate::dict::LegacySource>> {
    let titles: Vec<String> = state
        .with_dictionaries(false, |store| {
            Ok(store.dictionaries()?.into_iter().map(|d| d.title).collect())
        })?
        .unwrap_or_default();
    Ok(crate::dict::legacy_sources(&state.db_path, &titles)?)
}

/// 后台导入一批词典包（.zip 或解压开的目录）。进度走 `dict://progress`，结束发 `dict://done`。
#[tauri::command(async)]
pub fn dict_import_start<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: State<'_, AppState>,
    paths: Vec<String>,
) -> CmdResult<usize> {
    if paths.is_empty() {
        return Err(anyhow::anyhow!("没有选择词典文件").into());
    }
    let total = paths.len();
    crate::dict::spawn_import(
        app,
        state.dict_job(),
        state.dictionaries_path().to_path_buf(),
        paths,
    )?;
    Ok(total)
}

#[tauri::command]
pub fn dict_import_cancel(state: State<'_, AppState>) -> CmdResult<()> {
    state.dict_job().request_cancel();
    Ok(())
}

#[tauri::command]
pub fn dict_is_importing(state: State<'_, AppState>) -> CmdResult<bool> {
    Ok(state.dict_job().is_running())
}

/// 导入是一个几十秒的大事务，这期间的写操作会等锁等到超时。与其让用户等十秒再看报错，不如直接说。
fn ensure_not_importing(state: &AppState, what: &str) -> CmdResult<()> {
    if state.dict_job().is_running() {
        return Err(anyhow::anyhow!("正在导入词典，等导入完成再{what}").into());
    }
    Ok(())
}

#[tauri::command(async)]
pub fn dict_set_enabled(state: State<'_, AppState>, id: i64, enabled: bool) -> CmdResult<()> {
    ensure_not_importing(&state, "启用或停用")?;
    state.with_dictionaries(false, |store| store.set_enabled(id, enabled))?;
    Ok(())
}

/// `ids` 是界面上从上到下的新顺序。
#[tauri::command(async)]
pub fn dict_set_order(state: State<'_, AppState>, ids: Vec<i64>) -> CmdResult<()> {
    ensure_not_importing(&state, "调整顺序")?;
    state.with_dictionaries(false, |store| store.set_order(&ids))?;
    Ok(())
}

#[tauri::command(async)]
pub fn dict_delete(state: State<'_, AppState>, id: i64) -> CmdResult<()> {
    ensure_not_importing(&state, "删除")?;
    state.with_dictionaries(false, |store| store.delete(id))?;
    Ok(())
}

/// 从 `text` 开头查词（最多看 16 个字、返回 32 条）。放进阻塞线程池，不占 UI 线程。
#[tauri::command]
pub async fn dict_lookup<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    text: String,
    mode: Option<String>,
) -> CmdResult<jp_dict::translator::FindTermsResult> {
    let result = tauri::async_runtime::spawn_blocking(move || {
        use tauri::Manager;
        crate::dict::lookup(&app.state::<AppState>(), &text, mode.as_deref())
    })
    .await
    .map_err(|err| anyhow::anyhow!("查词线程出错：{err}"))??;
    Ok(result)
}

/// 一键制卡（Lapis）。切音频、传文件要一两秒，放进阻塞线程池。
#[tauri::command]
pub async fn anki_mine<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    request: crate::mine::MineRequest,
) -> CmdResult<jp_anki::mine::MineOutcome> {
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        use tauri::Manager;
        crate::mine::mine(&app.state::<AppState>(), &request)
    })
    .await
    .map_err(|err| anyhow::anyhow!("制卡线程出错：{err}"))??;
    Ok(outcome)
}

/// 这几个词在 Anki 里有没有卡了（查词结果上的制卡按钮用）。
#[tauri::command]
pub async fn anki_mine_check(
    model: String,
    expressions: Vec<String>,
) -> CmdResult<crate::mine::MineCheck> {
    let check = tauri::async_runtime::spawn_blocking(move || {
        crate::mine::check(&crate::anki::client(), &model, &expressions)
    })
    .await
    .map_err(|err| anyhow::anyhow!("查询线程出错：{err}"))?;
    Ok(check)
}

/// 在 Anki 的浏览器里打开这些笔记。
#[tauri::command]
pub async fn anki_browse_notes(note_ids: Vec<i64>) -> CmdResult<()> {
    tauri::async_runtime::spawn_blocking(move || {
        jp_anki::service::browse_notes(&crate::anki::client(), &note_ids)
    })
    .await
    .map_err(|err| anyhow::anyhow!("线程出错：{err}"))??;
    Ok(())
}

/// Anki 里的笔记类型（制卡设置里选笔记类型用）。连不上时返回空表。
#[tauri::command]
pub async fn anki_model_names() -> CmdResult<Vec<String>> {
    let names = tauri::async_runtime::spawn_blocking(|| {
        crate::anki::client().model_names().unwrap_or_default()
    })
    .await
    .map_err(|err| anyhow::anyhow!("线程出错：{err}"))?;
    Ok(names)
}

/// 词典里的图片，原样返回字节（前端按扩展名建 Blob，不走 JSON 数组）。
#[tauri::command(async)]
pub fn dict_media(
    state: State<'_, AppState>,
    dictionary: String,
    path: String,
) -> CmdResult<tauri::ipc::Response> {
    let bytes = state
        .with_dictionaries(false, |store| {
            let Some(id) = store
                .dictionaries()?
                .into_iter()
                .find(|d| d.title == dictionary)
                .map(|d| d.id)
            else {
                return Ok(None);
            };
            Ok(store.media(id, &path)?.map(|m| m.data))
        })?
        .flatten()
        .ok_or_else(|| anyhow::anyhow!("词典「{dictionary}」里没有图片 {path}"))?;
    Ok(tauri::ipc::Response::new(bytes))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DictionaryStyles {
    pub title: String,
    pub styles: String,
}

/// 启用的词典自带的 styles.css。界面按词典名限定作用域后再注入，免得互相污染。
#[tauri::command(async)]
pub fn dict_styles(state: State<'_, AppState>) -> CmdResult<Vec<DictionaryStyles>> {
    Ok(state
        .with_dictionaries(false, |store| {
            let mut out = Vec::new();
            for d in store
                .dictionaries()?
                .into_iter()
                .filter(|d| d.enabled && d.has_styles)
            {
                out.push(DictionaryStyles {
                    styles: store.styles(d.id)?,
                    title: d.title,
                });
            }
            Ok(out)
        })?
        .unwrap_or_default())
}

// ── 歌词来源与偏移 ───────────────────────────────────────────────

/// 一首歌的全部歌词来源、当前选择、在线查询记录。先找一遍音频旁边的文件和内嵌歌词
#[tauri::command(async)]
pub fn lyric_source_view(state: State<'_, AppState>, song_id: String) -> CmdResult<jp_lyrics::sources::SourcesView> {
    Ok(jp_lyrics::sources::refresh_and_view(state.corpus().connection(), &song_id, None)?)
}

/// 一个来源的原文（预览用）
#[tauri::command(async)]
pub fn lyric_source_raw(state: State<'_, AppState>, source_id: i64) -> CmdResult<Option<String>> {
    Ok(jp_corpus::lyric_sources::raw_text(state.corpus().connection(), source_id)?)
}

/// 一个来源解析出的时间轴（预览、看译文能不能对上）
#[tauri::command(async)]
pub fn lyric_source_timeline(state: State<'_, AppState>, source_id: i64) -> CmdResult<jp_corpus::lyric_timeline::LyricTimeline> {
    Ok(jp_lyrics::sources::source_timeline(state.corpus().connection(), source_id)?)
}

/// 这首歌当前的统一时间轴（行的起止、精度、偏移、译文）
#[tauri::command(async)]
pub fn lyric_song_timeline(state: State<'_, AppState>, song_id: String) -> CmdResult<jp_corpus::lyric_timeline::LyricTimeline> {
    Ok(jp_lyrics::sources::song_timeline(state.corpus().connection(), &song_id)?)
}

/// 用某个来源当这首歌的歌词。记成你的选择，自动流程之后不再换它
#[tauri::command]
pub async fn lyric_source_apply<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    song_id: String,
    source_id: i64,
) -> CmdResult<crate::lyrics::Attached> {
    blocking(app, move |state| {
        let lyrics_dir = state.lyrics_dir.clone();
        let mut corpus = state.corpus();
        jp_lyrics::sources::apply_source(corpus.connection_mut(), &lyrics_dir, &song_id, source_id, true, state.analyzer().as_deref())
    })
    .await
}

/// 交还给自动选择：按优先级挑最好的那份（选择不再算你定的）
#[tauri::command]
pub async fn lyric_source_auto<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    song_id: String,
) -> CmdResult<Option<crate::lyrics::Attached>> {
    blocking(app, move |state| {
        let lyrics_dir = state.lyrics_dir.clone();
        let mut corpus = state.corpus();
        let conn = corpus.connection_mut();
        if jp_corpus::lyric_sources::selection(conn, &song_id)?.is_some() {
            jp_corpus::lyric_sources::set_chosen_by(conn, &song_id, "auto")?;
        }
        jp_lyrics::sources::reconcile(conn, &lyrics_dir, &song_id, None, state.analyzer().as_deref())
    })
    .await
}

/// 选译文；null = 不要译文
#[tauri::command(async)]
pub fn lyric_translation_select(state: State<'_, AppState>, song_id: String, source_id: Option<i64>) -> CmdResult<()> {
    Ok(jp_corpus::lyric_sources::select_translation(state.corpus().connection(), &song_id, source_id)?)
}

/// 整体偏移（毫秒，正值 = 歌词晚一点出现）。返回改了几行
#[tauri::command(async)]
pub fn lyric_offset_set(state: State<'_, AppState>, song_id: String, offset_ms: i64) -> CmdResult<usize> {
    let mut corpus = state.corpus();
    Ok(jp_lyrics::sources::set_offset(corpus.connection_mut(), &song_id, offset_ms)?)
}

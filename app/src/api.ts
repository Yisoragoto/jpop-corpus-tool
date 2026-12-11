/**
 * Tauri command 的类型化封装。
 *
 * 这些类型和 `rust/crates/jp-corpus/src/models.rs` 一一对应——那边用了
 * `#[serde(rename_all = "camelCase")]`，所以这里直接是 camelCase。
 *
 * 正在从手写换成生成：已经搬进 `rust/crates/jp-api` 的命令，参数和返回类型由
 * Rust 类型生成在 `./generated/jp-api.ts`（不要手改），这里用 `command()` 调，
 * 命令名、参数、返回值都由编译器检查。还没搬的命令仍是下面手写的类型 + `call()`。
 * 加新命令的步骤见 `rust/crates/jp-api/src/lib.rs` 的文档。
 */

import { invoke } from "@tauri-apps/api/core";

import type {
  AddedTrack,
  Commands,
  ContinueTrack,
  DayListening,
  HomeSummary,
  Overview,
  PlayedTrack,
  QuickHit,
  QuickSearchResults,
  Reach,
  Track,
  YearStats,
} from "./generated/jp-api";

import type { LemmaForm } from "./wordCloud";
import type { WordTiming } from "./wordTiming";
import { tr, trBackend, trPayload } from "./i18n";

// 这些类型由 Rust 生成（见文件头）。照旧从 "./api" 导出，别处的 import 不用改
export type {
  AddedTrack,
  ContinueTrack,
  DayListening,
  HomeSummary,
  Overview,
  PlayedTrack,
  QuickHit,
  QuickSearchResults,
  Reach,
  Track,
  YearStats,
};

// ────────────────────────────── 曲库 ──────────────────────────────

export interface Album {
  id: number;
  title: string;
  albumArtist: string;
  year: string;
  artworkPath: string;
  trackCount: number;
  totalDurationSec: number;
  /** 发行类型，刮削来源原样（Single / EP / Album，Deezer 是小写）。还没补到是空串 */
  releaseType: string;
  /** 整张碟的曲目数；trackCount 是库里收了几首 */
  releaseTrackCount: number | null;
}

export interface PersonSummary {
  id: number;
  name: string;
  role: string;
  trackCount: number;
  /** 歌手照片（`artists.image_path`）。只有刮削过的演唱者有，其他人是空串。 */
  imagePath: string;
}

/** 时间轴上的一次发行：某位演唱者的一张专辑或一首单曲（`timeline_releases`） */
export interface TimelineRelease {
  personId: number;
  albumId: number | null;
  title: string;
  /** YYYY-MM-DD / YYYY-MM / YYYY */
  date: string;
  tracks: number;
  coverPath: string;
  songId: string;
}

/** 关系网的一条边：两个人一起署名的歌数。source < target */
export interface CollabEdge {
  source: number;
  target: number;
  shared: number;
}

/** 档案页上的一首作品：这个人在里面的角色 + 谁演唱的（`person_works`） */
export interface PersonWork extends Track {
  /** 乐队的歌、他本人没署名的是空的 */
  roles: string[];
  performerIds: number[];
}

/** 资料库左栏的一个人：各角色署名了几首、乐队还是个人（`people_directory`） */
export interface DirectoryEntry {
  id: number;
  name: string;
  imagePath: string;
  /** 刮削认出来的类型：Group / Person / 其他；没刮削过是空串 */
  artistType: string;
  /** 乐队结束的日期；没结束或不知道是空串 */
  ended: string;
  /** 照片是手动换的（刮削不覆盖，可以恢复） */
  imageManual: boolean;
  performer: number;
  composer: number;
  lyricist: number;
  arranger: number;
  /** 署过名的歌，不分角色去重 */
  songs: number;
  firstYear: string;
  lastYear: string;
}

export interface Credit {
  personId: number;
  name: string;
  role: string;
  position: number;
  source: string;
}

export interface Collaborator {
  personId: number;
  name: string;
  sharedTracks: number;
  roles: string[];
  /** 同 `PersonSummary.imagePath`。点合作者会切到他，头像得跟过去。 */
  imagePath: string;
}

/**
 * 一条乐队成员关系（`band_members`）。一首歌属于谁只看演唱署名，这层关系不改变归属。
 * `leftAt` 为空 = 现在还在；`?` = 知道离开了但不知道哪天。
 */
export interface Membership {
  bandId: number;
  bandName: string;
  memberId: number;
  memberName: string;
  part: string;
  joined: string;
  leftAt: string;
  /** musicbrainz / confirmed / manual */
  source: string;
  bandImage: string;
  memberImage: string;
}

/** 推测出来的成员：写的歌几乎全给这个乐队。不会自动生效 */
export interface MembershipSuggestion {
  bandId: number;
  bandName: string;
  memberId: number;
  memberName: string;
  shared: number;
  written: number;
}

/** 写成员关系的结果：被挡下来时说明为什么 */
export type MembershipPutOutcome = "inserted" | "updated" | "keptExisting" | "rejected";

export interface LineToken {
  surface: string;
  lemma: string;
  /** UPOS。空串表示分词时没定出词性。 */
  pos: string;
}

export interface LyricLine {
  utteranceId: number;
  lineIdx: number;
  /** null 表示这份 LRC 没有时间轴——不能假设所有歌词都能跟随播放。 */
  timeSec: number | null;
  text: string;
  /** 空数组表示这行还没分词，要降级成纯文本。 */
  tokens: LineToken[];
}

// ────────────────────────────── 检索 ──────────────────────────────

/** surface 表层形；lemma 辞书形；reading 读音（片假名，输入平假名也行）；normalized 正规化表记（キミ→君） */
export type MatchField = "surface" | "lemma" | "reading" | "normalized";

export interface KwicQuery {
  keywords: string[];
  field: MatchField;
  pos?: string | null;
  /** 活用形，按前缀匹配（「連用形」包括「連用形-促音便」） */
  cform?: string | null;
  personIds?: number[];
  crossLine?: boolean;
  dedup?: boolean;
  /** 只留关键词里有假名或汉字的命中（Python「日本語のみ」），先筛再截断 */
  jpOnly?: boolean;
  limit?: number | null;
  /** 子语料：年份、专辑、流派、指定歌曲、演唱者 */
  subcorpus?: Subcorpus;
  /** 只留关键词附近（同一行左右 window 个词内）出现了 word 的命中 */
  near?: NearFilter | null;
}

export interface NearFilter {
  word: string;
  field: MatchField;
  window: number;
}

/** 子语料。条件之间 AND，同一条件内的多个值 OR。全空 = 整个语料库。规则在 jp-corpus 的 subcorpus.rs */
export interface Subcorpus {
  performerIds?: number[];
  yearFrom?: number | null;
  yearTo?: number | null;
  albumIds?: number[];
  genres?: string[];
  songIds?: string[];
  /** 歌词语言（ja / en / ko / zh / mixed） */
  languages?: string[];
  /** 当前歌词版本的完整度下限，0~1 */
  minCompleteness?: number | null;
}

/** 行的结束时间是怎么来的：下一行开始 / 间奏太长按字数估 / 曲目结束 */
export type SpanEnd = "nextLine" | "estimated" | "trackEnd";

export interface LineSpan {
  utteranceId: number;
  lineIdx: number;
  startSec: number;
  endSec: number;
  endKind: SpanEnd;
}

/** 试听区间：起播（含提前量）、到哪儿停、命中的是哪一行 */
export interface ListenWindow {
  songId: string;
  startSec: number;
  endSec: number;
  focusUtteranceId: number;
  focusStartSec: number;
  focusEndSec: number;
  utteranceIds: number[];
}

// ── 分析（jp-corpus 的 analysis.rs）──

/** tokens：唱几遍算几遍；distinctLines：同一首歌里重复的行只算第一次 */
export type CountUnit = "tokens" | "distinctLines";

export interface AnalysisScope {
  subcorpus?: Subcorpus;
  unit?: CountUnit;
  jpOnly?: boolean;
}

export interface CorpusSnapshot {
  schemaVersion: number;
  songs: number;
  lines: number;
  tokens: number;
  corrections: number;
  fingerprint: string;
}

/** 结果是怎么算出来的：库指纹 + 规则版本 + 范围 + 参数。指纹和参数相同，结果就相同 */
export interface Provenance {
  snapshot: CorpusSnapshot;
  rules: string;
  scope: string;
  unit: CountUnit;
  songs: number;
  tokens: number;
  params: unknown;
}

/**
 * 离散度：一个词在各首歌之间分布得多均匀（以歌为部分，按歌长加权）。定义见 analysis.rs 模块文档
 * - dp：Gries 的 DP，0 = 均匀、越接近 1 越集中；dpNorm 除以理论最大值，不同子语料之间可比
 * - juillandD：1 = 均匀、0 = 集中，只有一首歌时是 null
 * - arf：平均缩减频次，扎堆出现的次数折算掉之后「相当于均匀出现了几次」
 */
export interface Dispersion {
  dp: number;
  dpNorm: number;
  juillandD: number | null;
  arf: number;
}

export interface FrequencyItem {
  lemma: string;
  pos: string;
  freq: number;
  per10k: number;
  rawFreq: number;
  distinctFreq: number;
  /** 来自重复行的比例。越高越是副歌堆出来的 */
  repeatShare: number;
  songs: number;
  range: number;
  surfaces: string[];
  dispersion: Dispersion;
}

export interface FrequencyResult {
  items: FrequencyItem[];
  provenance: Provenance;
}

/** 重复感知的词频查询（analysis.rs 的 FrequencyQuery） */
export interface FrequencyQuery {
  scope?: AnalysisScope;
  pos?: string | null;
  limit?: number;
}

export type CollocationMeasure = "logDice" | "mi" | "mi3" | "logLikelihood" | "deltaP" | "frequency";

export interface CollocationQuery {
  scope?: AnalysisScope;
  node: string;
  field?: MatchField;
  left?: number;
  right?: number;
  minFreq?: number;
  collocatePos?: string | null;
  contentOnly?: boolean;
  measure?: CollocationMeasure;
  limit?: number;
}

export interface Collocate {
  lemma: string;
  pos: string;
  freq: number;
  freqLeft: number;
  freqRight: number;
  collocateFreq: number;
  songs: number;
  logDice: number;
  mi: number;
  logLikelihood: number;
  tScore: number;
  mi3: number;
  zScore: number;
  /** ΔP（节点 → 搭配词）：看到节点词时搭配词出现的概率高了多少 */
  deltaP: number;
  /** ΔP（搭配词 → 节点） */
  deltaPReverse: number;
  exampleUtteranceId: number;
  exampleSongId: string;
}

export interface CollocationResult {
  nodeFreq: number;
  collocates: Collocate[];
  provenance: Provenance;
}

export interface KeynessQuery {
  target: Subcorpus;
  /** 省略 = 语料库里其余的歌 */
  reference?: Subcorpus | null;
  unit?: CountUnit;
  jpOnly?: boolean;
  pos?: string | null;
  minFreq?: number;
  limit?: number;
  /** 只列 p 值不超过它的词；null 是不筛 */
  maxP?: number | null;
  /** 阈值按参与检验的词数做 Bonferroni 校正 */
  bonferroni?: boolean;
}

export interface KeyItem {
  lemma: string;
  pos: string;
  targetFreq: number;
  referenceFreq: number;
  targetPer10k: number;
  referencePer10k: number;
  /** 带符号：正 = 目标里偏多 */
  logLikelihood: number;
  logRatio: number;
  targetSongs: number;
  /** 未校正的 p 值（自由度 1 的卡方） */
  pValue: number;
  /** G² − ln(N)：> 2 有证据，> 6 强，> 10 很强 */
  bic: number;
  /** 参照里没出现时是 null */
  percentDiff: number | null;
}

export interface KeynessResult {
  over: KeyItem[];
  under: KeyItem[];
  target: Provenance;
  reference: Provenance;
  /** 参与检验的词数 */
  tested: number;
  /** 实际用的 p 阈值（校正之后）；没筛时是 null */
  pThreshold: number | null;
}

/** N-gram（analysis.rs 的 NgramQuery）。不跨行、不跨标点 */
export interface NgramQuery {
  scope?: AnalysisScope;
  n?: number;
  field?: MatchField;
  minFreq?: number;
  minSongs?: number;
  contains?: string | null;
  limit?: number;
}

export interface Ngram {
  words: string[];
  /** 最常见的实际写法 */
  surface: string;
  pos: string[];
  freq: number;
  per10k: number;
  songs: number;
  range: number;
  dispersion: Dispersion;
  exampleUtteranceId: number;
  exampleSongId: string;
}

export interface NgramResult {
  n: number;
  types: number;
  items: Ngram[];
  provenance: Provenance;
}

export type LexicalGroup = "whole" | "performer" | "song";

/** 词汇丰富度与文字种（jp-corpus 的 lexical.rs） */
export interface LexicalQuery {
  scope?: AnalysisScope;
  group?: LexicalGroup;
  /** MATTR 窗口 */
  window?: number;
  minTokens?: number;
  limit?: number;
}

export interface ScriptShares {
  kanji: number;
  hiragana: number;
  katakana: number;
  latin: number;
  other: number;
}

export interface LexicalRow {
  key: string;
  label: string;
  songs: number;
  tokens: number;
  types: number;
  ttr: number;
  mattr: number | null;
  mtld: number | null;
  yuleK: number;
  hapaxRatio: number;
  chars: number;
  scripts: ScriptShares;
}

/** CQL 检索（jp-corpus 的 cql.rs）。结果和 KWIC 同形 */
export interface CqlQuery {
  query: string;
  subcorpus?: Subcorpus;
  dedup?: boolean;
  crossLine?: boolean;
  limit?: number | null;
}

/** 检索结果按年份 / 演唱者分解（jp-corpus 的 explore.rs）。kwic 和 cql 给一个 */
export interface BreakdownQuery {
  by: "year" | "performer";
  kwic?: KwicQuery;
  cql?: CqlQuery;
}

export interface BreakdownRow {
  key: string;
  /** 年份或演唱者名；没有年份的那组是空串 */
  label: string;
  hits: number;
  hitSongs: number;
  tokens: number;
  songs: number;
  per10k: number;
  ratio: number;
}

export interface BreakdownResult {
  by: "year" | "performer";
  rows: BreakdownRow[];
  hits: number;
  tokens: number;
  songs: number;
  per10k: number;
}

export interface NetworkQuery {
  collocation: CollocationQuery;
  size?: number;
  minPair?: number;
  perNode?: number;
}

export interface NetworkNode {
  lemma: string;
  pos: string;
  freq: number;
  cofreq: number;
  logDice: number;
  score: number;
}

export interface NetworkEdge {
  a: number;
  b: number;
  freq: number;
  logDice: number;
}

export interface NetworkResult {
  node: string;
  nodeFreq: number;
  nodes: NetworkNode[];
  edges: NetworkEdge[];
  provenance: Provenance;
}

/** 活用形分布（jp-corpus 的 morphology.rs） */
export interface InflectionQuery {
  scope?: AnalysisScope;
  /** VERB / ADJ / AUX，空是全部有活用的词 */
  pos?: string | null;
  examples?: number;
}

export interface InflectionForm {
  cform: string;
  coarse: string;
  freq: number;
  share: number;
  songs: number;
  lemmas: [string, number][];
  surfaces: [string, number][];
}

export interface InflectionResult {
  total: number;
  /** 还没补形态信息的词数（后台在补） */
  unannotated: number;
  forms: InflectionForm[];
  provenance: Provenance;
}

/** 元音分布和单元音词（jp-corpus 的 phonology.rs） */
export type Vowel = "a" | "i" | "u" | "e" | "o";

export interface VowelQuery {
  scope?: AnalysisScope;
  /** 单元音词至少几拍（默认 2） */
  minWordMorae?: number;
  /** 单元音行至少几拍（默认 6） */
  minLineMorae?: number;
  /** 每个元音最多列几个词、几行（默认 300） */
  limit?: number;
}

export interface VowelShare {
  vowel: Vowel;
  morae: number;
  share: number;
}

export interface UnivocalicWord {
  /** 按发音的片假名 */
  kana: string;
  lemma: string;
  surfaces: [string, number][];
  morae: number;
  freq: number;
  songs: number;
}

export interface UnivocalicLine {
  songId: string;
  utteranceId: number;
  text: string;
  kana: string;
  morae: number;
}

export interface UnivocalicGroup {
  vowel: Vowel;
  distinctWords: number;
  tokens: number;
  words: UnivocalicWord[];
  lineCount: number;
  lines: UnivocalicLine[];
}

export interface VowelResult {
  vowelMorae: number;
  vowels: VowelShare[];
  sokuon: number;
  hatsuon: number;
  long: number;
  words: number;
  skipped: number;
  skippedExamples: [string, number][];
  univocalic: UnivocalicGroup[];
  provenance: Provenance;
}

export type RhymePosition = "end" | "start" | "any";

export interface RhymeQuery {
  scope?: AnalysisScope;
  /** 元音（a i u e o，n = ン，q = ッ，. = 任意一个）或假名，假名按发音转 */
  pattern: string;
  position?: RhymePosition;
  /** ン、ッ 也要对上 */
  strict?: boolean;
  limit?: number;
}

export interface RhymeHit {
  songId: string;
  title: string;
  artist: string;
  utteranceId: number;
  timeSec: number | null;
  text: string;
  kana: string;
  matched: string;
  /** 押韵的词在 text 里的字符范围（Unicode 码点下标） */
  charStart: number | null;
  charEnd: number | null;
}

export interface RhymeCarrier {
  text: string;
  kana: string;
  lines: number;
  songs: number;
}

export interface RhymeResult {
  /** 解析后的模式；空串表示没有能比的音 */
  pattern: string;
  lines: number;
  songs: number;
  hits: RhymeHit[];
  carriers: RhymeCarrier[];
  provenance: Provenance;
}

export interface RhymeStatsQuery {
  scope?: AnalysisScope;
  position?: RhymePosition;
  strict?: boolean;
  tail?: number;
  minPairs?: number;
  limit?: number;
}

export interface RhymeLength {
  length: number;
  adjacent: number;
  adjacentRhymed: number;
  adjacentRate: number;
  baseline: number;
  baselineRhymed: number;
  baselineRate: number;
  lift: number | null;
}

export interface RhymeTail {
  tail: string;
  pairs: number;
  songs: number;
  sameWord: number;
  example: { songId: string; first: string; second: string };
}

export interface SongRhyme {
  songId: string;
  title: string;
  artist: string;
  pairs: number;
  rhymed: number;
  rate: number;
}

export interface RhymeStatsResult {
  tail: number;
  lengths: RhymeLength[];
  sameWord: number;
  tails: RhymeTail[];
  songs: SongRhyme[];
  provenance: Provenance;
}

export interface OrthographyQuery {
  scope?: AnalysisScope;
  minFreq?: number;
  minFormFreq?: number;
  contentOnly?: boolean;
  limit?: number;
}

export type Writing = "kanji" | "hiragana" | "katakana" | "kana" | "other";

export interface WritingForm {
  lemma: string;
  writing: Writing;
  freq: number;
  songs: number;
  exampleUtteranceId: number;
  exampleSongId: string;
}

export interface VariantGroup {
  normalized: string;
  reading: string;
  pos: string;
  freq: number;
  forms: WritingForm[];
  mergedByReading: boolean;
}

export interface OrthographyResult {
  groups: VariantGroup[];
  totalGroups: number;
  unannotated: number;
  provenance: Provenance;
}

export interface LexicalResult {
  rows: LexicalRow[];
  provenance: Provenance;
}

export interface SongProfile {
  songId: string;
  lines: number;
  repeatedLines: number;
  tokens: number;
  distinctTokens: number;
  keywords: KeyItem[];
  provenance: Provenance;
}

export interface KwicHit {
  songId: string;
  artist: string;
  title: string;
  audioPath: string;
  utteranceId: number;
  lineIdx: number;
  timeSec: number | null;
  text: string;
  left: string;
  keyword: string;
  right: string;
  repeatCount: number;
  /** 这一行做过分词校正。KWIC 里标 ✏。 */
  corrected: boolean;
  /** 这一行在音频里的结束时间（行级）。没有时间戳时为 null */
  endSec: number | null;
  endKind: SpanEnd | null;
  /** 关键词占几个 token，多词表达（て+しまう）大于 1 */
  matchLen: number;
  /** 左边最近的几个词（不含标点），由近到远：[L1, L2, …] */
  leftWords: string[];
  /** 右边最近的几个词，由近到远：[R1, R2, …] */
  rightWords: string[];
  /** 这一行是这首歌的第几行（从 0 数）、这首歌一共几行 */
  linePos: number;
  songLines: number;
}

/** 分词校正里的一个词。键名和 Python 存进 token_corrections 的 JSON 一致。 */
export interface TokenEdit {
  surface: string;
  lemma: string;
  pos: string;
}

/** 分词校正编辑器打开一行时拿到的东西。 */
export interface CorrectionView {
  utteranceId: number;
  songId: string;
  artist: string;
  title: string;
  text: string;
  /** 当前生效的分词 */
  tokens: TokenEdit[];
  /** 第一次校正之前的分词，撤销时回到这里 */
  original: TokenEdit[];
  corrected: boolean;
}

/** 编辑器里词性下拉的选项。和 Python 分词校正对话框的 _POS_OPTIONS 一致。 */
export const UPOS_TAGS = [
  "NOUN", "VERB", "ADJ", "ADV", "ADP", "AUX", "CCONJ", "SCONJ",
  "DET", "INTJ", "NUM", "PART", "PRON", "PROPN", "PUNCT", "SYM", "X",
] as const;

export interface LyricHit {
  songId: string;
  artist: string;
  title: string;
  utteranceId: number;
  timeSec: number | null;
  text: string;
  /** bm25 分，越小越相关。短查询走 LIKE 兜底时恒为 0（无相关性排序）。 */
  rank: number;
}

// ────────────────────────────── 全局搜索 ──────────────────────────────

// ────────────────────────────── 语料 ──────────────────────────────

export interface WordFrequency {
  lemma: string;
  pos: string;
  freq: number;
  songCount: number;
  surfaces: string[];
}

/**
 * 统计页、报告共用的筛选，也就是「子语料」。演唱者用 people.id，空数组是全部。
 * 其余条件不给就是不限（对应 `jp_corpus::stats::StatsFilter`，见 `corpusQuality.ts`）。
 */
export interface StatsFilter {
  performerIds: number[];
  jpOnly: boolean;
  /** 发行年份范围（含两端）。设了年份条件时，年份不明的歌不算进来 */
  yearFrom?: number | null;
  yearTo?: number | null;
  genres?: string[];
  /** 歌词语言：ja / en / ko / zh / mixed */
  languages?: string[];
  albumIds?: number[];
  songIds?: string[];
  /** 当前歌词版本的完整度下限，0~1 */
  minCompleteness?: number | null;
  /** 同一首歌里文本相同的行只算一次（副歌只算一遍） */
  distinctLines?: boolean;
}

/** 统计表一行：词元 × 词性，带 JLPT（本地 jlpt_cache，没有是空串） */
export interface FrequencyRow extends WordFrequency {
  jlpt: string;
}

export interface PosShare {
  pos: string;
  tokenCount: number;
  tokenPct: number;
  typeCount: number;
}

export interface CoverageRow {
  n: number;
  pct: number;
}

/** 语料统计报告。字段和 Python `CorpusReportWorker` 一一对应 */
export interface CorpusReport {
  songCount: number;
  utteranceCount: number;
  tokenCount: number;
  typeCount: number;
  ttr: number;
  /** 词次不到 1000 时没有 */
  sttr: number | null;
  sttrChunk: number | null;
  hapaxCount: number;
  hapaxRatio: number;
  avgTypesPerSong: number;
  avgTokensPerLine: number;
  posDist: PosShare[];
  coverage: CoverageRow[];
  /** [词元, 次数]，前 20 */
  topWords: [string, number][];
}

export interface StatsReport {
  report: CorpusReport;
  /** 筛选的演唱者名字 */
  performers: string[];
  jpOnly: boolean;
  /** 导出 TXT 的内容，后端和报告一起生成（和 Python 版逐字节对过） */
  text: string;
}

export interface PosCount {
  pos: string;
  count: number;
}

export interface WordExample {
  songId: string;
  artist: string;
  title: string;
  utteranceId: number;
  timeSec: number | null;
  text: string;
}

export interface WordInCorpus {
  lemma: string;
  occurrences: number;
  songCount: number;
  artistCount: number;
  firstYear: string | null;
  lastYear: string | null;
  posDistribution: PosCount[];
  examples: WordExample[];
}

// ────────────────────────────── 播放历史 ──────────────────────────────

export interface PlayEvent {
  songId: string;
  listenedSec: number;
  positionSec: number;
  completed: boolean;
  source: string;
}

/** 现在用的是哪个语料库目录，以及是怎么找到的 */
export interface LibraryRootInfo {
  path: string;
  /** env：环境变量；settings：设置里选的；nextToExe / workingDir：自动找到的；default：默认数据目录 */
  source: "env" | "settings" | "nextToExe" | "workingDir" | "default";
  /** 设置里记着的目录，没设过是空串 */
  remembered: string;
  ready: boolean;
}

export interface HealthReport {
  dbPath: string;
  tracks: number;
  lyricLines: number;
  /** false 时「实时分词」降级，其余功能正常。 */
  tokenizerReady: boolean;
  /** 没有可用输出设备时为 false。UI 据此禁用播放，而不是给一个点了没反应的按钮。
   *  变调不单独报：渲染用的库是编进程序里的，能播就能变调。 */
  audioReady: boolean;
}

/** 变调缓存现在占了多少、上限是多少。和 `commands.rs` 的 `PitchCacheStatus` 对应 */
export interface PitchCacheStatus {
  dir: string;
  files: number;
  bytes: number;
  limitBytes: number;
}

// ────────────────────────────── 播放 ──────────────────────────────

export type PlayState = "empty" | "playing" | "paused" | "ended";

export interface LoopRegion {
  startSec: number;
  endSec: number;
}

export interface PlaybackState {
  songId: string;
  playState: PlayState;
  positionSec: number;
  /** 解码器给不出时长的格式会是 null，进度条要能降级。 */
  durationSec: number | null;
  rate: number;
  volume: number;
  loopRegion: LoopRegion | null;
  /** 播到这里自动暂停（检索结果试听一句时设），放完清掉 */
  stopAtSec?: number | null;
  /** 变调半音数，−6…+6，0 是原调。全局生效，之后打开的歌也按这个调 */
  pitchSemitones: number;
  /** 正在渲染这个调的音频（没缓存过的调要先渲染几秒） */
  pitchRendering: boolean;
  /** 最近一次变调失败（已退回原调）。id 变了才提示 */
  pitchError: { id: number; message: string } | null;
}

/** 按流派 / 年代分组的统计。 */
export interface FacetCount {
  /** 年代是「2010s」，流派是原始字符串；空值归到「未分类」「年代不详」 */
  label: string;
  trackCount: number;
  totalDurationSec: number;
}

/** 时长回填的结果。每一种失败单独计数——笼统的「成功 N 个」用户无从修。 */
export interface DurationBackfillReport {
  scanned: number;
  written: number;
  /** 路径失效，文件不在了 */
  missing: number;
  /** 能解码但解码器给不出时长 */
  unknown: number;
  /** 打不开或解不了 */
  failed: number;
  /** 前几条失败详情 */
  samples: string[];
}

/** 倍速档位。和 Rust 侧 state.rs 的钳制范围一致。 */
export const RATE_STEPS = [0.5, 0.75, 0.9, 1.0, 1.1, 1.25, 1.5, 2.0] as const;

/** 变调档位，和 Python 版一样 −6…+6 半音 */
export const PITCH_STEPS = [-6, -5, -4, -3, -2, -1, 0, 1, 2, 3, 4, 5, 6] as const;

export function pitchLabel(semitones: number): string {
  return semitones === 0 ? tr("原调") : tr("{v}{semitones} 半音", { v: semitones > 0 ? "+" : "", semitones });
}

// ────────────────────────────── 调用 ──────────────────────────────

/** Rust 侧的 CommandError 形状。 */
interface CommandError {
  message: string;
}

function isCommandError(value: unknown): value is CommandError {
  return typeof value === "object" && value !== null && "message" in value;
}

/**
 * 统一把 Rust 的错误对象转成 Error。
 *
 * Tauri 的 invoke 在 command 返回 Err 时 reject 的是**序列化后的对象**，
 * 不是 Error 实例——直接扔给 React 会得到 "[object Object]"。
 */
/**
 * 播放控制命令完成时发的信号：播放状态的轮询听到就立刻补拉一次（见 `usePlaybackState`）。
 *
 * 闲着（暂停、停止）的时候轮询降到 1Hz；没有这一下，点了「播放」要等最多一秒
 * 进度条才动。用 window 事件而不是直接调 hook：api 不该反过来依赖 hook。
 */
export const PLAYBACK_KICK = "jpop:playback-kick";

function kicked<T>(pending: Promise<T>): Promise<T> {
  return pending.finally(() => window.dispatchEvent(new Event(PLAYBACK_KICK)));
}

export async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    // 结果里后端写的报错、提示句：英文界面下换成英文（trPayload 只认那几个字段名）
    return trPayload(await invoke<T>(cmd, args));
  } catch (err) {
    // 后端的报错是中文；英文界面下按 Rust 源码里的模板换成英文（locales/backend.ts）
    if (isCommandError(err)) throw new Error(trBackend(err.message));
    throw err instanceof Error ? err : new Error(trBackend(String(err)));
  }
}

/**
 * 可选参数也接受显式的 `undefined`：包装函数常写 `{ query, perKind }`，`perKind` 没给时是 undefined。
 * 开着 `exactOptionalPropertyTypes` 时 `perKind?: number` 不收 undefined；invoke 序列化时它会被丢掉，
 * 和不传是一回事，所以这里放宽
 */
type LooseArgs<T> = { [P in keyof T]: T[P] | ({} extends Pick<T, P> ? undefined : never) };

/** 没有必填参数的命令，参数可以整个省掉 */
type ArgsParam<K extends keyof Commands> = {} extends Commands[K]["args"]
  ? [args?: LooseArgs<Commands[K]["args"]>]
  : [args: LooseArgs<Commands[K]["args"]>];

/**
 * 调一条已经搬进 jp-api 的命令。命令名、参数、返回值都按 Rust 生成的 `Commands` 检查；
 * 报错处理和 `call()` 一样
 */
export function command<K extends keyof Commands>(cmd: K, ...args: ArgsParam<K>): Promise<Commands[K]["output"]> {
  return call<Commands[K]["output"]>(cmd, args[0] as Record<string, unknown> | undefined);
}

export const api = {
  exportLibraryPackage: (path: string) =>
    call<{ files: number; missingAudio: number; missingImages: number }>("export_library_package", { path }),
  importLibraryPackage: (path: string) => call<string>("import_library_package", { path }),
  systemAccent: () => call<Record<"accent" | "light1" | "light2" | "light3" | "dark1" | "dark2" | "dark3", string> | null>("system_accent"),
  health: () => call<HealthReport>("health"),
  /** 语料库目录的现状（设置页显示用） */
  libraryRoot: () => call<LibraryRootInfo>("library_root"),
  /** 换一个语料库目录；传 null 清掉。返回一句给用户看的提示，**要重启才生效** */
  setLibraryRoot: (path: string | null) => call<string>("set_library_root", { path }),

  // 曲库
  listTracks: (limit?: number) => call<Track[]>("list_tracks", { limit }),
  getTrack: (songId: string) => command("get_track", { songId }),
  listAlbums: (artistKey?: string, limit?: number) =>
    call<Album[]>("list_albums", { artistKey, limit }),
  albumTracks: (albumId: number) => call<Track[]>("album_tracks", { albumId }),
  trackCredits: (songId: string) => call<Credit[]>("track_credits", { songId }),
  tokenCorrection: (utteranceId: number) =>
    call<CorrectionView | null>("token_correction", { utteranceId }),
  saveTokenCorrection: (utteranceId: number, tokens: TokenEdit[]) =>
    call<null>("save_token_correction", { utteranceId, tokens }),
  revertTokenCorrection: (utteranceId: number) =>
    call<boolean>("revert_token_correction", { utteranceId }),
  peopleByRole: (role: string, limit?: number) =>
    call<PersonSummary[]>("people_by_role", { role, limit }),
  /** 按 id 取人。命令面板定位到具体人物时用。 */
  personById: (personId: number) =>
    call<PersonSummary | null>("person_by_id", { personId }),
  timelineReleases: () => call<TimelineRelease[]>("timeline_releases"),
  collaborationEdges: () => call<CollabEdge[]>("collaboration_edges"),
  personWorks: (personId: number) => call<PersonWork[]>("person_works", { personId }),
  peopleDirectory: () => call<DirectoryEntry[]>("people_directory"),
  worksByPerson: (personId: number) => call<Track[]>("works_by_person", { personId }),
  collaborators: (personId: number, limit?: number) =>
    call<Collaborator[]>("collaborators", { personId, limit }),

  // 乐队成员
  memberships: () => call<Membership[]>("memberships"),
  bandMembers: (personId: number) => call<Membership[]>("band_members", { personId }),
  bandsOf: (personId: number) => call<Membership[]>("bands_of", { personId }),
  /** 手动加 / 改。成员给 id（库里已有的人）或名字（没署过名的人） */
  membershipPut: (m: { bandId: number; memberId?: number; memberName?: string; part: string; joined: string; leftAt: string }) =>
    call<MembershipPutOutcome>("membership_put", m),
  membershipConfirm: (bandId: number, memberId: number) =>
    call<MembershipPutOutcome>("membership_confirm", { bandId, memberId }),
  membershipReject: (bandId: number, memberId: number) => call<void>("membership_reject", { bandId, memberId }),
  membershipSuggestions: () => call<MembershipSuggestion[]>("membership_suggestions"),
  lyrics: (songId: string) => call<LyricLine[]>("lyrics", { songId }),

  // 检索
  kwic: (query: KwicQuery) => call<KwicHit[]>("kwic", { query }),
  lineSpans: (songId: string) => call<LineSpan[]>("line_spans", { songId }),
  /** 以某一行为中心前后各扩 before / after 行；没有时间戳时是 null */
  listenWindow: (utteranceId: number, before = 0, after = 0) =>
    call<ListenWindow | null>("listen_window", { utteranceId, before, after }),
  corpusSnapshot: () => call<CorpusSnapshot>("corpus_snapshot"),
  corpusFrequency: (query: FrequencyQuery) =>
    call<FrequencyResult>("corpus_frequency", { query }),
  collocations: (query: CollocationQuery) => call<CollocationResult>("collocations", { query }),
  keyness: (query: KeynessQuery) => call<KeynessResult>("keyness", { query }),
  ngrams: (query: NgramQuery) => call<NgramResult>("ngrams", { query }),
  lexicalProfile: (query: LexicalQuery) => call<LexicalResult>("lexical_profile", { query }),
  inflection: (query: InflectionQuery) => call<InflectionResult>("inflection", { query }),
  cqlSearch: (query: CqlQuery) => call<KwicHit[]>("cql_search", { query }),
  /** 只检查语法，不检索。写错了 reject，消息里说第几个字符、哪里错 */
  cqlCheck: (query: string) => call<void>("cql_check", { query }),
  kwicBreakdown: (query: BreakdownQuery) => call<BreakdownResult>("kwic_breakdown", { query }),
  collocationNetwork: (query: NetworkQuery) => call<NetworkResult>("collocation_network", { query }),
  orthography: (query: OrthographyQuery) => call<OrthographyResult>("orthography", { query }),
  vowels: (query: VowelQuery) => call<VowelResult>("vowels", { query }),
  rhyme: (query: RhymeQuery) => call<RhymeResult>("rhyme", { query }),
  rhymeStats: (query: RhymeStatsQuery) => call<RhymeStatsResult>("rhyme_stats", { query }),
  songProfile: (songId: string, limit?: number) => call<SongProfile>("song_profile", { songId, limit }),
  searchLyrics: (text: string, limit?: number) =>
    call<LyricHit[]>("search_lyrics", { text, limit }),
  /** Cmd+K 全局搜索。跨曲目/专辑/人物/词汇/歌词。 */
  quickSearch: (query: string, perKind?: number) =>
    command("quick_search", { query, perKind }),

  // 语料
  overview: () => command("overview"),
  timeline: () => command("timeline"),
  wordFrequency: (pos?: string, limit?: number) =>
    call<WordFrequency[]>("word_frequency", { pos, limit }),
  /** scope：只在这块子语料里看（不给就是整个库） */
  wordInCorpus: (lemma: string, currentSongId?: string, limit?: number, scope?: Subcorpus | null) =>
    call<WordInCorpus>("word_in_corpus", { lemma, currentSongId, limit, scope: scope ?? null }),

  // 统计
  /** 统计表：词元 × 词性的频次，带 JLPT。默认前 300 */
  statsFrequency: (filter: StatsFilter, pos?: string, limit?: number) =>
    call<FrequencyRow[]>("stats_frequency", { filter, pos: pos || null, limit }),
  /** 语料统计报告，连同导出用的 TXT */
  statsReport: (filter: StatsFilter) => call<StatsReport>("stats_report", { filter }),
  /** 把导出内容写到保存对话框选的路径。只接受 .txt / .csv / .html */
  exportText: (path: string, content: string) => call<void>("export_text", { path, content }),
  /** 词云的 PNG。后端只认 .png 路径和 PNG 文件头 */
  exportPng: (path: string, bytes: Uint8Array) => call<void>("export_png", { path, bytes: Array.from(bytes) }),

  // 播放
  /** 位置和播不播一次传：设了变调时要先渲染，渲染好才真正加载 */
  audioLoad: (songId: string, opts: { positionSec?: number | null; autoplay?: boolean } = {}) =>
    kicked(call<void>("audio_load", { songId, positionSec: opts.positionSec ?? null, autoplay: opts.autoplay ?? true })),
  audioSetPitch: (semitones: number) => kicked(call<void>("audio_set_pitch", { semitones })),
  /** 变调缓存的占用和上限。只读。 */
  pitchCacheStatus: () => call<PitchCacheStatus>("pitch_cache_status"),
  /** 改变调缓存的上限（MB），后端立刻按新上限清一遍，返回清完之后的占用。 */
  pitchCacheSetLimit: (limitMb: number) => call<PitchCacheStatus>("pitch_cache_set_limit", { limitMb }),
  audioPlay: () => kicked(call<void>("audio_play")),
  audioPause: () => kicked(call<void>("audio_pause")),
  audioToggle: () => kicked(call<void>("audio_toggle")),
  audioStop: () => kicked(call<void>("audio_stop")),
  audioSeek: (positionSec: number) => kicked(call<void>("audio_seek", { positionSec })),
  audioSetRate: (rate: number) => kicked(call<void>("audio_set_rate", { rate })),
  audioSetVolume: (volume: number) => kicked(call<void>("audio_set_volume", { volume })),
  /** 返回 false 表示区间太短被拒绝。两个参数都省略 = 取消循环。 */
  audioSetLoop: (startSec?: number, endSec?: number) =>
    kicked(call<boolean>("audio_set_loop", { startSec, endSec })),
  /** 播到 positionSec 自动暂停一次；省略 = 取消 */
  audioSetStopAt: (positionSec?: number) => kicked(call<void>("audio_set_stop_at", { positionSec })),
  /** 无副作用的状态读取。 */
  audioState: () => call<PlaybackState>("audio_state"),
  /**
   * 状态读取 **+ 走一拍收听统计**。轮询要用这个——
   * 换歌/停止时它会把上一段写进 play_history，首页的「最近播放」靠它。
   */
  audioTick: () => call<PlaybackState>("audio_tick"),
  audioSpectrum: () => call<number[]>("audio_spectrum"),

  // 首页 / 收藏
  /** 「今天」按本地日期算，所以把本地相对 UTC 的分钟数带过去（东八区 +480） */
  homeSummary: () => command("home_summary", { utcOffsetMinutes: -new Date().getTimezoneOffset() }),
  /** 从本地今天零点起新建了几条制卡笔记；没装 Anki 是 null */
  ankiNotesToday: () => {
    const midnight = new Date();
    midnight.setHours(0, 0, 0, 0);
    return call<number | null>("anki_notes_since", { sinceMs: midnight.getTime() });
  },
  /** 切换收藏，返回切换后的状态。 */

  // 维护
  /** 幂等：只填 duration_sec 为空的行。 */
  backfillDurations: () => call<DurationBackfillReport>("backfill_durations"),

  // 播放历史
  recordPlay: (event: PlayEvent) => call<void>("record_play", { event }),
  recentlyPlayed: (limit?: number) => call<PlayedTrack[]>("recently_played", { limit }),
  mostPlayed: (minListenedSec?: number, limit?: number) =>
    call<PlayedTrack[]>("most_played", { minListenedSec, limit }),

  // 导入：扫描 -> 复核 -> 确认
  /** 扫描目录并和现有曲库比对。**只读，什么都不写。** */
  scanFolder: (path: string, maxDepth?: number) =>
    call<ScanResult>("scan_folder", { path, maxDepth }),
  /** 扫描选中的若干**文件**（也能夹着目录）。同样只读。 */
  scanFiles: (paths: string[], maxDepth?: number) =>
    call<ScanResult>("scan_files", { paths, maxDepth }),
  /** 执行上一次扫描的结果。写库就在这一步。 */
  runImport: (tokenize?: boolean, fetchLyrics = true) => call<ImportReport>("run_import", { tokenize, fetchLyrics }),
  /**
   * 语料库的文件夹里有没有还没导入的音频。只读，**不记成待导入的一批**——
   * 要导的话拿结果里的路径再调 `scanFiles`。两个参数是用户说过「别再看 / 别再提」的（见 `newSongs.ts`）。
   */
  libraryNewAudio: (ignoredFolders: string[] = [], ignoredFiles: string[] = []) =>
    call<NewAudio>("library_new_audio", { ignoredFolders, ignoredFiles }),

  // 歌词：补齐 / 自己导入
  /** 库里还没有歌词的歌。 */
  lyricsMissing: () => call<MissingLyrics[]>("lyrics_missing"),
  /** 批量补齐，后台跑。进度走 lyrics://progress 事件。 */
  lyricsFillStart: (songIds?: string[]) => call<void>("lyrics_fill_start", { songIds }),
  lyricsFillCancel: () => call<void>("lyrics_fill_cancel"),
  lyricsFillRunning: () => call<boolean>("lyrics_fill_running"),
  /** 补一首：先看音频旁边有没有 .lrc，没有再上网搜。挑不出来返回 null。 */
  lyricsFillOne: (songId: string) => call<AttachedLyrics | null>("lyrics_fill_one", { songId }),
  /** 用自己的一份歌词文件覆盖这首歌的歌词。 */
  lyricsImportFile: (songId: string, path: string) =>
    call<AttachedLyrics>("lyrics_import_file", { songId, path }),
  /** 只列已有逐行歌词、仍缺真实逐字时间的歌，不触发在线搜索。 */
  lyricsUpgradeStart: () => call<void>("lyrics_upgrade_start"),
  lyricsUpgradeCancel: () => call<void>("lyrics_upgrade_cancel"),
  lyricsUpgradeStatus: () => call<LyricsUpgradeProgress>("lyrics_upgrade_status"),
  lyricsTimedTargets: () => call<TimedTarget[]>("lyrics_timed_targets"),
  lyricsTimedSearch: (songId: string) => call<TimedSearch>("lyrics_timed_search", { songId }),
  lyricsTimedApply: (songId: string, candidateId: string) =>
    call<AttachedLyrics>("lyrics_timed_apply", { songId, candidateId }),
  lyricsSourcesGet: () => call<TimedSourceSettings>("lyrics_sources_get"),
  /** secret 缺省保留，空字符串清除；只发送给后端，不在前端持久化。 */
  lyricsSourcesSet: (config: TimedSourceConfig) =>
    call<TimedSourceSettings>("lyrics_sources_set", { config }),

  // 数据迁移
  /** 预览：把那个目录的数据搬过来会发生什么。只读。 */
  migratePlan: (path: string) => call<MigratePlan>("migrate_plan", { path }),
  /** 真的搬。进度走 migrate://progress 事件。 */
  migrateRun: (path: string, options: { dictionaries: boolean; history: boolean }) =>
    call<MigrateOutcome>("migrate_run", { path, options }),

  // 分词词典
  /** 当前语料库目录里有没有 Sudachi 词典。 */
  tokenizerStatus: () => call<TokenizerStatus>("tokenizer_status", {}),
  /** 把别处那一份 Sudachi 词典复制进当前语料库目录，并立刻装上（207MB，要等几秒）。 */
  tokenizerInstall: (path: string) => call<InstalledDict>("tokenizer_install", { path }),
  /** 去网上下一份词典（43MB，解开 207MB）。进度走 tokenizer://progress 事件。 */
  tokenizerDownload: () => call<InstalledDict>("tokenizer_download", {}),
  // 诊断
  /** 攒一段诊断文本：版本、库、能力、最近日志。不联网。 */
  diagnosticsReport: () => call<string>("diagnostics_report", {}),
  /** 把那段文本存到 path。 */
  diagnosticsSave: (path: string) => call<string>("diagnostics_save", { path }),

  /** 有歌词但没分词的歌。这些歌点词查不了、也没有振假名。 */
  tokenizeMissingList: () => call<UntokenizedSong[]>("tokenize_missing_list", {}),
  /** 给那些歌补上分词。进度走 tokenize://progress 事件。 */
  tokenizeMissingRun: () => call<Tokenized>("tokenize_missing_run", {}),

  // 检查更新
  /** 问一次 GitHub Releases：有没有比正在跑的这一版更新的。 */
  /** 这几行歌词的词级时间（逐字歌词 lrc、手动校准 manual） */
  wordTimings: (utteranceIds: number[]) => call<WordTiming[]>("word_timings", { utteranceIds }),
  /** 打轴结果存成新的一版歌词：只改时间不改字（见 karaoke.ts 的 toSavePayload） */
  lyricsSaveTiming: (
    songId: string,
    lines: { timeSec: number | null; text: string; units: { charStart: number; charEnd: number; startSec: number; endSec: number | null }[] }[],
    note = "",
  ) => call<{ lyricLines: number; tokens: number; correctionsRestored: number }>("lyrics_save_timing", { songId, lines, note }),
  /** 整首歌的波形轮廓，每秒 perSec 格，0–255 */
  audioPeaks: (songId: string, perSec: number) => call<number[]>("audio_peaks", { songId, perSec }),
  /** 手动校准：这一行第 charStart..charEnd 个字从 startSec 开始 */
  wordTimeSet: (utteranceId: number, charStart: number, charEnd: number, startSec: number) =>
    call<void>("word_time_set", { utteranceId, charStart, charEnd, startSec }),
  wordTimeClear: (utteranceId: number, charStart: number) => call<void>("word_time_clear", { utteranceId, charStart }),
  /** 词元的正规化写法和读音（词云合并异体写法用）。没装分词词典时是空表 */
  lemmaForms: (lemmas: string[]) => call<LemmaForm[]>("lemma_forms", { lemmas }),
  updateCheck: () => call<UpdateStatus>("update_check"),
  updatePreferences: () => call<UpdatePreferences>("update_preferences"),
  updateSetChannel: (channel: UpdateChannel) => call<UpdatePreferences>("update_set_channel", { channel }),
  updateSkip: (channel: UpdateChannel, id: string) => call<UpdatePreferences>("update_skip", { channel, id }),
  /** 最近几次发布，给「查看更新日志」用。 */
  updateChangelog: (limit?: number) => call<ReleaseInfo[]>("update_changelog", { limit }),
  /**
   * 下载安装包。进度走 update://progress 事件，返回落盘路径。
   * 只传版本号：下哪个文件、期望的哈希都由后端按它自己那次检查决定，且必须比当前版本新。
   */
  updateDownload: (version: string) => call<string>("update_download", { version }),
  /**
   * 拉起安装程序并退出应用（NSIS 要替换正在运行的 exe）。
   * 不收路径：后端只启动它自己这一轮下好、校验过的那个文件。
   */
  updateInstall: () => call<void>("update_install", {}),
  /** 丢弃上一次扫描的结果。 */
  cancelImport: () => call<void>("cancel_import"),

  // 刮削：识别 / 补 metadata / 封面
  scrapeSummary: () => call<ScrapeSummaryCounts>("scrape_summary"),
  /** 复核队列。默认取「需确认」的。 */
  scrapeReviewQueue: (statuses?: ScrapeStatusName[], limit?: number) =>
    call<ReviewItem[]>("scrape_review_queue", { statuses, limit }),
  /** 某个文件的尝试历史。「为什么反复失败」用它回答。 */
  scrapeAttempts: (filePath: string, limit?: number) =>
    call<ScrapeAttempt[]>("scrape_attempts", { filePath, limit }),
  /** 刮一首，同步，一两秒。 */
  scrapeTrack: (songId: string) => call<ScrapeSummaryCounts>("scrape_track", { songId }),
  /** 批量刮削，后台跑。返回这次要刮几首，进度走 scrape://progress 事件。 */
  scrapeStart: (onlyMissing?: boolean, limit?: number) =>
    call<number>("scrape_start", { onlyMissing, limit }),
  /** 给已识别的歌补专辑信息（发行类型、曲目数）。返回要查的歌数，0 表示都齐了 */
  scrapeAlbumFillStart: () => call<number>("scrape_album_fill_start"),
  /** 一键刮削：识别曲目 → 歌手照片 → 补封面 → 补专辑信息，后台按顺序跑完 */
  scrapeAllStart: () => call<void>("scrape_all_start"),
  scrapeCancel: () => call<void>("scrape_cancel"),
  scrapeIsRunning: () => call<boolean>("scrape_is_running"),
  /** 用户在复核界面选定一条候选。真的会写 songs、信用和封面。 */
  scrapeAccept: (filePath: string, candidateIndex: number) =>
    call<ManualApply>("scrape_accept", { filePath, candidateIndex }),
  scrapeSkip: (filePath: string, reason?: string) =>
    call<void>("scrape_skip", { filePath, reason }),
  /** 把失败的打回待刮。needs-review 的不动——那缺的是决策不是重试。 */
  scrapeRetryFailed: () => call<number>("scrape_retry_failed"),

  // 歌手照片 / 专辑封面
  /** 库里的歌手，连同已经刮到的资料。合作曲的斜杠已拆开。 */
  artistRoster: () => call<ArtistRow[]>("artist_roster"),
  /** 库的完整度：识别、封面、歌词、时长各齐了多少（刮削页那几行） */
  libraryCompleteness: () => call<Completeness>("library_completeness"),
  /** 刮一个歌手：MusicBrainz 拿资料和别名，Deezer 拿照片。 */
  /** 用自己选的图片当歌手照片；返回存下来的路径 */
  artistImageSet: (name: string, path: string) => call<string>("artist_image_set", { name, path }),
  /** 用回刮削下的照片 */
  artistImageReset: (name: string) => call<string>("artist_image_reset", { name }),
  scrapeArtist: (name: string) => call<ArtistOutcome>("scrape_artist", { name }),
  /** 批量刮歌手，后台跑。和曲目刮削共用一个作业标志。 */
  scrapeArtistsStart: (onlyMissing?: boolean) =>
    call<number>("scrape_artists_start", { onlyMissing }),
  /** 用曲目封面填 albums.artwork_path。不额外发网络请求。 */
  fillAlbumArtwork: () => call<number>("fill_album_artwork"),
  /** 给识别成功但没有封面的歌补封面：用刮削时存下的候选重取，不重新搜索 */
  scrapeBackfillCovers: () => call<CoverBackfill>("scrape_backfill_covers"),

  // Anki
  /** Anki 那边什么情况。连不上不是错误，message 里是处置建议。 */
  ankiStatus: () => call<AnkiStatus>("anki_status"),
  /** 候选词，按语料频次排，标出已有 / 已学过的。 */
  ankiWords: (opts?: {
    pos?: string[];
    minCount?: number;
    songIds?: string[];
    limit?: number;
    skipStudied?: boolean;
  }) => call<WordCandidate[]>("anki_words", opts ?? {}),
  /** 组一张卡看看。**不碰 Anki**，纯预览。 */
  ankiPreview: (lemma: string, pos?: string, maxExamples?: number, maxDicts?: number) =>
    call<AnkiCard>("anki_preview", { lemma, pos, maxExamples, maxDicts }),
  /** 建/更新「JPOP Corpus」笔记类型。返回是不是新建的。 */
  ankiEnsureNoteType: () => call<boolean>("anki_ensure_note_type"),
  /** 批量导出，后台跑。进度走 anki://progress 事件。 */
  ankiExportStart: (
    words: { lemma: string; pos: string }[],
    deck: string,
    maxExamples?: number,
    maxDicts?: number,
    opts?: { dupMode?: AnkiDupMode; dupScope?: AnkiDupScope; clipAudio?: boolean },
  ) =>
    call<number>("anki_export_start", {
      words,
      deck,
      maxExamples,
      maxDicts,
      dupMode: opts?.dupMode,
      dupScope: opts?.dupScope,
      clipAudio: opts?.clipAudio,
    }),
  /** 更新选中的词：只重查词典字段，不动例句和音频。后台跑，进度同样走 anki://progress。 */
  ankiUpdateStart: (words: { lemma: string; pos: string }[], deck: string, dupScope?: AnkiDupScope) =>
    call<number>("anki_update_start", { words, deck, dupScope }),
  /** 范围内有几张 JPOP Corpus 旧卡。只读。 */
  ankiRefreshPreview: (deck: string, scope: AnkiRefreshScope) =>
    call<number>("anki_refresh_preview", { deck, scope }),
  /** 刷新旧牌组。后台跑。 */
  ankiRefreshStart: (deck: string, scope: AnkiRefreshScope) =>
    call<void>("anki_refresh_start", { deck, scope }),
  ankiCancel: () => call<void>("anki_cancel"),
  ankiIsRunning: () => call<boolean>("anki_is_running"),
  /** 挖词报告：读 collection、写 output/corpus_report.html 并用浏览器打开。now 是本地时间 YYYY-MM-DD HH:MM */
  ankiMiningReport: (now: string, deckContains?: string) =>
    call<MiningReportResult>("anki_mining_report", { now, deckContains }),
};

/** UPOS → 中文标签。只覆盖 UI 里会显示的那些。 */
export const POS_LABELS: Record<string, string> = {
  NOUN: tr("名词"),
  PROPN: tr("专名"),
  VERB: tr("动词"),
  ADJ: tr("形容词"),
  ADV: tr("副词"),
  AUX: tr("助动词"),
  PRON: tr("代词"),
  DET: tr("连体词"),
  NUM: tr("数词"),
  ADP: tr("助词"),
  SCONJ: tr("接续助词"),
  CCONJ: tr("接续词"),
  PART: tr("终助词"),
  INTJ: tr("感叹词"),
};

/** 实词。只有这些在歌词里可点击——助词点开也没有研究价值。 */
export const CONTENT_POS = new Set(["NOUN", "PROPN", "VERB", "ADJ", "ADV"]);

export const ROLE_LABELS: Record<string, string> = {
  lyricist: tr("作词"),
  composer: tr("作曲"),
  arranger: tr("编曲"),
  translator: "translator",
  performer: tr("演唱"),
};

/** 长时段显示：14.7 小时这种。总时长用它，单曲用 formatDuration。 */
export function formatLongDuration(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds <= 0) return "—";
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.round((seconds % 3600) / 60);
  if (hours === 0) return tr("{minutes} 分", { minutes });
  return tr("{hours} 小时 {minutes} 分", { hours, minutes });
}

export function formatDuration(seconds: number | null): string {
  if (seconds === null || !Number.isFinite(seconds) || seconds <= 0) return "—";
  const total = Math.round(seconds);
  const m = Math.floor(total / 60);
  const s = total % 60;
  return `${m}:${String(s).padStart(2, "0")}`;
}

// ────────────────────────────── 导入 ──────────────────────────────

/**
 * 对一个扫描到的文件打算做什么。
 *
 * 和 `rust/crates/jp-import/src/plan.rs` 的 `Action` 对应，
 * 那边用了 `#[serde(tag = "kind")]`，所以这里是可辨识联合。
 */
export type ImportAction =
  | { kind: "new"; songId: string; versionOf?: { songId: string; existingPath: string; reason: string } }
  | { kind: "alreadyImported"; songId: string; fileChanged?: boolean }
  | { kind: "possibleDuplicate"; songId: string; existingPath: string; reason?: string }
  | { kind: "duplicateInBatch"; firstPath: string }
  | { kind: "skipped"; reason: string };

export interface PlanItem {
  path: string;
  fileName: string;
  title: string;
  artist: string;
  album: string;
  durationSec: number | null;
  hasLyrics: boolean;
  /** 读 tag 时出的问题。null 表示一切正常。 */
  warning: string | null;
  /** 歌手是从哪儿定出来的。`folder` 只是猜（文件恰好放在哪个文件夹里），`none` 是定不出 */
  artistSource: "tag" | "fileName" | "folder" | "none";
  action: ImportAction;
}

export interface PlanSummary {
  total: number;
  new: number;
  alreadyImported: number;
  possibleDuplicates: number;
  /** 已在库中、但文件变了（导入时刷新文件信息） */
  filesChanged?: number;
  duplicatesInBatch: number;
  skipped: number;
}

export interface ScanResult {
  summary: PlanSummary;
  items: PlanItem[];
  /** 分词器不可用时导入照常，只是不写 tokens。按下导入前要说清楚。 */
  tokenizerReady: boolean;
  /** 选中了但不是音频、因此没进计划的文件名（.lrc、封面图这些）。 */
  ignored: string[];
}

/** 查新歌时去看的一个文件夹（`library_new_audio`）。 */
export interface WatchedFolder {
  path: string;
  /** library：语料库目录自己；libraryAudio：库里有歌直接放在这儿；parent：它的子文件夹大多是库里的；source：用户设的音乐文件夹 */
  reason: "library" | "libraryAudio" | "parent" | "source";
  /** 往下看几层。1 是只看直接放在这里的文件 */
  depth: number;
  /** 库里有多少首歌在它下面 */
  songs: number;
  /** 里面库里没有的音频文件数 */
  unknown: number;
  /** 其中会被当成新歌导入的 */
  new: number;
}

/** 语料库文件夹里还没导入的音频。`scan` 只含库里没有的文件，和导入页扫出来的是同一种东西 */
export interface NewAudio {
  folders: WatchedFolder[];
  scan: ScanResult;
}

/** 还没有歌词的一首歌（`lyrics_missing`）。 */
export interface MissingLyrics {
  songId: string;
  title: string;
  artist: string;
  durationSec: number | null;
  audioPath: string;
  /** 音频旁边就有一份 .lrc——这种不用上网 */
  siblingLrc: string | null;
}

/** 歌词是哪来的。 */
export type LyricsSource = "embedded" | "sibling" | "netease" | "manual" | "qq" | "kugou" | "amll" | "apple" | "lrclib";

export interface LyricsUpgradeProgress {
  running: boolean; cancelled: boolean; total: number; done: number; upgraded: number; lineFilled: number; skipped: number; notFound: number; failed: number; title: string; error: string;
  results: { songId: string; title: string; status: string; source: string; message: string }[];
}

export interface TimedTarget {
  songId: string;
  title: string;
  artist: string;
  lyricLines: number;
  /** 仅计来源提供的真实逐字时间，不含按字数估算。 */
  timedLines: number;
}

export interface TimedCandidate {
  id: string;
  source: string;
  format: string;
  title: string;
  artist: string;
  lineCount: number;
  timedLineCount: number;
  /** 增量可选字段；缺省时只按实际逐字数量和明确的格式展示精度。 */
  mode?: "karaoke" | "lineSynced" | "plain";
  preview: string[];
  matchNote: string;
}

export interface SourceWarning {
  source: string;
  message: string;
}

export interface TimedSearch {
  songId: string;
  title: string;
  currentLines: number;
  currentTimedLines: number;
  candidates: TimedCandidate[];
  warnings: SourceWarning[];
}

export interface TimedSourceConfig {
  netease: boolean;
  qq: boolean;
  kugou: boolean;
  amll: boolean;
  lrclib: boolean;
  apple: boolean;
  appleStorefront: string;
  appleDeveloperToken?: string;
}

export interface TimedSourceSettings extends Omit<TimedSourceConfig, "appleDeveloperToken"> {
  appleDeveloperTokenSet: boolean;
}

/** 挂上歌词之后的结果。 */
export interface AttachedLyrics {
  songId: string;
  source: LyricsSource;
  /** 在线搜到的那条叫什么，本地来源是文件名 */
  matched: string;
  lyricLines: number;
  tokens: number;
  credits: number;
  correctionsRestored: number;
  lrcPath: string;
}

/** 批量补齐歌词的进度事件（`lyrics://progress`）。 */
export interface LyricsProgress {
  done: number;
  total: number;
  songId: string;
  title: string;
  /** filled / notFound / failed */
  status: string;
  source: string;
  matched: string;
  lyricLines: number;
  /** **这一首**的失败原因，成功时是空串 */
  message: string;
  /**
   * 作业**整体**断在半路的原因，正常结束时是空串。
   *
   * 和 `message` 分开是因为原来它俩是同一个字段：整批黄了和某一首没补上
   * 在界面看来一模一样，而这两件事该说的话完全不同。
   * 四个后台作业（刮削 / Anki / 词典 / 补齐歌词）统一用 `error` 这个名字。
   */
  error: string;
  filled: number;
  notFound: number;
  failed: number;
  finished: boolean;
  cancelled: boolean;
}

/** 迁移预览（`migrate_plan`，只读）。 */
export interface MigratePlan {
  sourceSongs: number;
  newSongs: number;
  duplicateSongs: number;
  lyricLines: number;
  tokens: number;
  people: number;
  albums: number;
  credits: number;
  plays: number;
  favorites: number;
  corrections: number;
  dictTerms: number;
  jlptRows: number;
  /** 当前库已经有词典表了——有的话不覆盖 */
  targetHasDictionaries: boolean;
  samples: string[];
}

/** 迁移结果（`migrate_run`）。库里的数字和文件的数字合在一起。 */
export interface MigrateOutcome {
  songs: number;
  lyricLines: number;
  tokens: number;
  people: number;
  albums: number;
  credits: number;
  plays: number;
  favorites: number;
  corrections: number;
  dictTerms: number;
  jlptRows: number;
  skipped: number;
  idMap: [string, string][];
  coversCopied: number;
  lyricsCopied: number;
  artistPhotosCopied: number;
  dictionariesCopied: boolean;
  dictionariesBytes: number;
  /** 分词词典（振假名靠它）搬过来了没有 */
  sudachiCopied: boolean;
  sudachiBytes: number;
  /** 搬完之后顺手补的分词（当前库里有歌词、没分词的那些歌） */
  tokenized: Tokenized;
  warnings: string[];
}

/** 有歌词但没分词的歌（`tokenize_missing_list`）。 */
export interface UntokenizedSong {
  songId: string;
  artist: string;
  title: string;
  lyricLines: number;
}

/** 补分词的结果（`tokenize_missing_run`）。 */
export interface Tokenized {
  songs: number;
  lines: number;
  tokens: number;
  correctionsRestored: number;
}

/** 分词词典（Sudachi）在当前语料库目录里的状态（`tokenizer_status`）。 */
export interface TokenizerStatus {
  ready: boolean;
  dictPath: string | null;
  dictBytes: number;
  /** 哪儿来的：随程序自带 / 语料库目录里的 / 0.1.x 的 venv / 都没有 */
  source: "app" | "library" | "venv" | "none";
  /** 导入进来的那一份会放在哪 */
  bundledDir: string;
}

/** 复制 / 下载的结果（`tokenizer_install`、`tokenizer_download`）。 */
export interface InstalledDict {
  bytes: number;
  dir: string;
  /** 词典装上之后顺手补的分词（有歌词、没分词的那些歌） */
  tokenized: Tokenized;
  /** 顺手补分词失败的原因；空串是没失败（包括没有要补的） */
  tokenizeError: string;
}

/** 下词典的进度（`tokenizer://progress`）。 */
export interface DictProgress {
  received: number;
  total: number;
  /** downloading / extracting / done */
  stage: string;
}

/** 词典压缩包多大——界面上要先告诉用户这要下多少 */
export const DICT_DOWNLOAD_BYTES = 45_128_544;

/** 后端说「没有词典」时错误里一定有这一句，界面据此换成「下载」那条横幅 */
export const NO_DICTIONARY = tr("找不到 Sudachi 词典");

/** 一次发布里能装的那个文件（`update_check` 给的，只用来显示；下载时只回传版本号）。 */
export interface UpdateAsset {
  name: string;
  size: number;
  url: string;
  /** GitHub 给的 sha256，装之前要对上 */
  sha256: string | null;
}

/** 一次发布。`notes` 是 Markdown 原文。 */
export interface ReleaseInfo {
  buildId: string | null;
  version: string;
  tag: string;
  name: string;
  notes: string;
  publishedAt: string;
  url: string;
  prerelease: boolean;
  /** 能直接装的安装包；只发了 msi 时是 null */
  installer: UpdateAsset | null;
}

export interface UpdateStatus {
  channel: UpdateChannel;
  buildId: string;
  skipped: boolean;
  message: string;
  current: string;
  latest: ReleaseInfo | null;
  updateAvailable: boolean;
}

export type UpdateChannel = "stable" | "debug";
export interface UpdatePreferences {
  channel: UpdateChannel;
  current: string;
  buildId: string;
  skippedStable: string;
  skippedDebug: string;
}

/** 下载进度事件（`update://progress`）。 */
export interface UpdateProgress {
  received: number;
  total: number;
  /** downloading / done */
  stage: string;
  message: string;
}

export const LYRICS_SOURCE_LABELS: Record<LyricsSource, string> = {
  embedded: tr("音频文件内嵌"),
  sibling: tr("音频旁边的 .lrc"),
  netease: tr("在线搜到"),
  manual: tr("手动导入"),
  qq: tr("QQ 音乐"),
  kugou: tr("酷狗音乐"),
  amll: "AMLL",
  apple: tr("Apple Music（元数据）"),
  lrclib: "LRCLIB",
};

export type ImportOutcome =
  | {
      kind: "imported";
      lyricLines: number;
      tokens: number;
      credits: number;
      /** 删歌再导入时套回去的分词校正行数 */
      correctionsRestored: number;
    }
  | { kind: "failed"; error: string };

export interface ImportedTrack {
  songId: string;
  path: string;
  title: string;
  outcome: ImportOutcome;
}

export interface ImportReport {
  tracks: ImportedTrack[];
  /**
   * 用户中途点了停止。**`tracks` 里的那些是真导进去了**——一首歌一个事务，
   * 停在哪儿哪儿之前就是完成的。所以结果页要说「停在第 N 首」，
   * 既不能说「全部完成」，也不能说「什么都没做」。
   */
  cancelled: boolean;
  /** 已在库中、但文件变了而刷新了文件信息的首数 */
  filesRefreshed?: number;
  /** metadata/songs.csv 同步：updated / noFile / unchanged，其余是出错原因（库已经导进去了） */
  csv?: string;
}

/** `import://progress`。导入可能要好几分钟，界面得知道走到哪儿了。 */
export interface ImportProgress {
  done: number;
  total: number;
  /** 刚导完的那首 */
  title: string;
  finished: boolean;
  cancelled: boolean;
}

export const ACTION_LABELS: Record<ImportAction["kind"], string> = {
  new: tr("新增"),
  alreadyImported: tr("已在库中"),
  possibleDuplicate: tr("疑似重复"),
  duplicateInBatch: tr("本批重复"),
  skipped: tr("跳过"),
};

// ────────────────────────────── 刮削 ──────────────────────────────

/** 刮削状态。取值和 `rust/crates/jp-scraper/src/status.rs` 一致，直接落库。 */
export type ScrapeStatusName =
  | "pending"
  | "running"
  | "success"
  | "low_confidence"
  | "failed"
  | "skipped";

export interface ScrapeSummaryCounts {
  pending: number;
  running: number;
  success: number;
  lowConfidence: number;
  failed: number;
  skipped: number;
  total: number;
}

/** 一次扣分及其理由。分数只是一个数字的话，没法回答「为什么匹配错了」。 */
export interface Penalty {
  reason: string;
  delta: number;
}

export interface MatchBreakdown {
  title_score: number;
  artist_score: number;
  album_score: number;
  duration_score: number;
  track_number_score: number;
  provider_score: number;
  /** 只包含**实际参与计算**的分项 */
  weights: Record<string, number>;
  penalties: Penalty[];
  final_score: number;
}

export interface ScrapeCandidate {
  provider: string;
  providerId: string;
  title: string;
  artist: string;
  album: string;
  albumArtist: string;
  year: string;
  genre: string;
  durationSec: number | null;
  trackNumber: number | null;
  discNumber: number | null;
  artworkUrl: string;
  thumbUrl: string;
  providerConfidence: number;
  breakdown: MatchBreakdown | null;
}

export interface ReviewItem {
  filePath: string;
  songId: string;
  status: ScrapeStatusName;
  confidence: number;
  provider: string;
  errorType: string;
  errorMessage: string;
  retryCount: number;
  lastAttemptAt: string;
  /** 本地文件现在写的是什么，用来和候选对照 */
  localTitle: string;
  localArtist: string;
  localAlbum: string;
  candidates: ScrapeCandidate[];
  /** 最佳候选的打分解释，一行 */
  explain: string;
}

export interface ScrapeAttempt {
  id: number;
  filePath: string;
  provider: string;
  status: ScrapeStatusName;
  confidence: number;
  errorType: string;
  errorMessage: string;
  attemptedAt: string;
}

/** 批量刮削的进度事件（`scrape://progress`）。 */
export interface ScrapeProgress {
  /** "track" 或 "artist"。两种作业共用一个事件通道。 */
  kind: string;
  done: number;
  total: number;
  songId: string;
  title: string;
  status: string;
  confidence: number;
  matched: string;
  coverSaved: boolean;
  finished: boolean;
  cancelled: boolean;
  /**
   * 整批**断在半路**的原因（库打不开、解析器建不起来……），正常结束时是空串。
   *
   * 以前没有这个字段：出错时后端只往日志里写一行，发过来的终态仍然是
   * `finished: true, cancelled: false`——界面显示「完成」，而其实一首都没刮完。
   */
  error: string;
  /** 一键刮削（scrape_all_start）里这是第几步、一共几步；单项作业里都是 0 */
  step: number;
  steps: number;
}

export const SCRAPE_STATUS_LABELS: Record<ScrapeStatusName, string> = {
  pending: tr("待刮"),
  running: tr("进行中"),
  success: tr("已匹配"),
  low_confidence: tr("需确认"),
  failed: tr("失败"),
  skipped: tr("已跳过"),
};

/** 失败原因 → 该怎么办。分类的意义就在这里。 */
export const ERROR_HINTS: Record<string, string> = {
  timeout: tr("请求超时，稍后重试"),
  rate_limit: tr("被限流，等一会儿再重试"),
  network: tr("网络不通"),
  unavailable: tr("对方服务暂时不可用"),
  invalid_response: tr("返回结构不对，可能是接口变了"),
  not_found: tr("对方明确说没有这条记录"),
  no_results: tr("搜索没有结果，改写法或换源才有用，重试没用"),
  no_match: tr("有候选但都不够像，需要人工挑"),
  download_failed: tr("元数据对上了，封面没下下来"),
  unknown: tr("未分类的错误"),
};

// ────────────────────────── 歌手 / 专辑封面 ──────────────────────────

/** 补封面的结果 */
export interface CoverBackfill {
  /** 检查了几首（库里没有封面的） */
  checked: number;
  filled: number;
  /** 刮削记录里连候选都没有，得重刮 */
  noCandidate: number;
  failed: number;
  samples: string[];
}

/** 齐了几个、一共几个 */
export interface CompletenessCount {
  done: number;
  total: number;
}

/** 和 `jp_corpus::completeness::Completeness` 对应。封面按文件真的在盘上算 */
export interface Completeness {
  identified: CompletenessCount;
  /** 复核时跳过的，不算缺 */
  skipped: number;
  trackCovers: CompletenessCount;
  albumCovers: CompletenessCount;
  /** 发行类型和整张碟曲目数都有了的专辑 */
  albumInfo: CompletenessCount;
  lyrics: CompletenessCount;
  durations: CompletenessCount;
}

export interface ArtistRow {
  name: string;
  imagePath: string;
  /** Group / Person */
  artistType: string;
  country: string;
  formed: string;
  updatedAt: string;
  /** 库里有这个歌手的曲目数 */
  trackCount: number;
  /** 照片文件是不是真的在盘上。库里记了路径但文件被删了也算没有。 */
  hasImage: boolean;
}

export interface ArtistOutcome {
  name: string;
  /** MusicBrainz 认出来的规范名，没认出来时是空串 */
  canonicalName: string;
  artistType: string;
  country: string;
  formed: string;
  /** 乐队解散 / 个人去世的日期，可能只有年份 */
  ended: string;
  hasEnded: boolean;
  /** MusicBrainz 编号。同名有好几个条目时不认，这里是空串 */
  mbid: string;
  imagePath: string;
  /** 这一轮从 MusicBrainz 写进去的成员关系条数 */
  memberships: number;
  notFound: boolean;
}

/** 人工确认之后实际写了什么。 */
export interface ManualApply {
  /** 补进 songs 的字段数（只补空的，不覆盖已有值） */
  fieldsFilled: number;
  /** 标成 source='manual' 的信用条数——自动流程从此不许动它们 */
  creditsProtected: number;
  /** 新加的信用条数（候选里的演唱者本来没有信用记录） */
  creditsAdded: number;
  coverPath: string | null;
}

// ────────────────────────────── Anki ──────────────────────────────

/** 挖词报告生成的结果 */
export interface MiningReportResult {
  path: string;
  collectionPath: string;
  cards: number;
  studied: number;
  words: number;
  artists: number;
  songs: number;
  decks: number;
  /** 有卡的笔记类型 */
  noteTypes: string[];
  /** 浏览器没打开时的原因；文件已经写好了 */
  openError: string;
}

export interface AnkiStatus {
  /** Anki 开着而且装了 AnkiConnect */
  connected: boolean;
  /** 连不上时的处置建议 */
  message: string;
  version: number;
  decks: string[];
  /** 「JPOP Corpus」笔记类型在不在 */
  noteTypeReady: boolean;
  /** 读到的 collection 路径，空表示没找到 */
  collectionPath: string;
  /** 已经进过 Anki 的词数 */
  knownWords: number;
  /** 其中复习过的 */
  studiedWords: number;
}

export interface WordCandidate {
  lemma: string;
  /** UPOS */
  pos: string;
  /** 在语料里出现几次 */
  count: number;
  /** 出现在几首歌里 */
  songCount: number;
  inAnki: boolean;
  /** 复习过。加进去没看过不算。 */
  studied: boolean;
}

export interface CardExample {
  songId: string;
  artist: string;
  title: string;
  timeSec: number | null;
  text: string;
  surface: string;
  audioPath: string;
  endSec: number | null;
  /** 歌词行 id。音频文件名 jpop_{id}.mp3 用它 */
  utteranceId: number;
}

export interface AnkiCard {
  expression: string;
  reading: string;
  meaning: string;
  sentence: string;
  sentenceAudio: string;
  source: string;
  jlpt: string;
  pitch: string;
  freq: string;
  partOfSpeech: string;
  /** 实际查到释义用的形；和词不同时释义顶部有「辞書形：…」 */
  lookupTerm: string;
  examples: CardExample[];
  /** 语料里没有这个词的例句 */
  noExamples: boolean;
  noDefinitions: boolean;
}

/** 导出进度事件（`anki://progress`）。 */
export interface AnkiProgress {
  /** export / update / refresh */
  job: string;
  done: number;
  total: number;
  lemma: string;
  /** added / updated / alreadyComplete / skipped / noExamples / refreshed / notFound / failed */
  outcome: string;
  newSentences: number;
  message: string;
  finished: boolean;
  cancelled: boolean;
  /** 整批中断的原因（比如 Anki 中途关了）。空表示正常结束。四处统一叫 `error`。 */
  error: string;
}

export const ANKI_OUTCOME_LABELS: Record<string, string> = {
  added: tr("新增"),
  updated: tr("追加例句"),
  alreadyComplete: tr("已是最新"),
  skipped: tr("已有，跳过"),
  noExamples: tr("无例句"),
  refreshed: tr("已刷新"),
  notFound: tr("Anki 里没有"),
  failed: tr("失败"),
};

/** 已有这个词时：追加新例句 / 跳过 */
export type AnkiDupMode = "append" | "skip";
/** 查重范围：当前牌组 / 主牌组及子牌组 */
export type AnkiDupScope = "deck" | "root";
/** 刷新旧牌组的范围 */
export type AnkiRefreshScope = "deck" | "deckAndChildren" | "rootAndChildren";

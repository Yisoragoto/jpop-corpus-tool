import { useDismiss } from "../dismiss";
import { Segmented } from "../components/Segmented";
import { useMenuFocus } from "../menuFocus";
import { Icon } from "../components/Icon";
/**
 * 资料库：原来的「曲库」和「人物」合成一页。Library → 人 / 专辑 / 歌 → Lyrics → 点词 → Corpus。
 *
 * 三栏。左栏四种找法（音乐人、幕后、专辑、歌曲，见 `LibraryBrowser`）。
 * 中栏看的是一个人的档案、一张专辑，或者一首歌的歌词——歌词跟随播放，实词可点；
 * 右栏跟着中栏变：看人时是合作者，看歌时是该词在全语料里的样子，
 * 点例句可以跳到另一首歌——这就是要求书第十八条那条回路。
 */

import { Fragment, useCallback, useEffect, useMemo, useRef, useState, type CSSProperties, type MouseEvent as ReactMouseEvent, type ReactNode } from "react";

import {
  api,
  CONTENT_POS,
  formatDuration,
  POS_LABELS,
  ROLE_LABELS,
  type Album,
  type PlaybackState,
  type Track,
} from "../api";
import { Stat } from "../components/Stat";
import { CommandButton } from "../components/CommandButton";
import { useArtistPhotos } from "../components/PerformerPicker";
import { LibraryBrowser, useDirectory } from "../components/LibraryBrowser";
import { AlbumView, PersonProfile } from "../components/PersonProfile";
import { GraphView } from "../components/GraphView";
import { focusTimelineOn, TimelineView } from "../components/TimelineView";
import { CloudView, focusCloudOn } from "../components/CloudView";
import { Cover } from "../components/Cover";
import { Avatar } from "../components/Avatar";
import { AudioRepair } from "../components/AudioRepair";
import { LibrarySources } from "../components/LibrarySources";
import { WatchedFolders } from "../components/WatchedFolders";
import { ImportPage, type ImportRequest } from "./ImportPage";
import { ScrapePage } from "./ScrapePage";
import { LyricsStage } from "../components/LyricsStage";
import { KaraokeStage } from "../components/KaraokeStage";
import { SongEditor } from "../components/SongEditor";
import { LyricsEditor } from "../components/LyricsEditor";
import { SongLineagePanel } from "../components/SongLineagePanel";
import { LyricSourcesPanel } from "../components/LyricSourcesPanel";
import { SubcorpusPicker } from "../components/SubcorpusPicker";
import { LyricsTools } from "../components/LyricsTools";
import { LyricsFill } from "../components/LyricsFill";
import { lyricFontStack, useLyricFontFiles } from "../fonts";
import { refreshFurigana, retryFurigana, useLyricsDisplay, useSongFurigana } from "../lyricsDisplay";
import { csvProblem, describeDelete, describeEdit, libraryApi, type MissingAudio } from "../libraryAdmin";
import { segmentLine, type Piece } from "../lyricSegments";
import { albumOwner, sameView, type LibraryView } from "../libraryIndex";
import { morph, prefersReducedMotion } from "../motion";
import { holdFullscreen, releaseFullscreen } from "../fullscreen";
import { WORD_EXAMPLE_LIMIT, type LibraryActions, type LibraryState } from "../useLibrary";
import type { WordJump } from "../wordCloud";
import { timedLines } from "../usePlayback";
import { activeLineLoop, startLineLoop, stopLineLoop, useLineLoopRegion } from "../lineLoop";
import { LoopAdjustBar } from "../components/LoopAdjustBar";
import { ReadingEditor, type ReadingTarget } from "../components/ReadingEditor";
import { useFollowScroll, useSyncedLine } from "../playbackClock";
import { useAppSettings } from "../settings";
import { useKaraoke } from "../useKaraoke";
import { charTimeline, lyricEndBound, validLyricTime, type WordTiming } from "../wordTiming";
import { audition } from "../listen";
import { SongProfile } from "../components/SongProfile";
import { dictApi, type FindTermsResult } from "../dict/api";
import { LookupResults } from "../dict/LookupResults";
import { MineButton } from "../dict/MineButton";
import { mineApi, useMineSettings, type MineCheck } from "../dict/mine";
import { ColumnSplitter, useColumnWidths } from "../components/ColumnSplitter";
import { tr } from "../i18n";

/** 查词是从哪一行第几个词发起的（制卡时用来取例句、切音频）。点释义里的链接查词时没有。 */
interface LineContext {
  songId: string;
  utteranceId: number;
  tokenIndex: number;
}

/** 右栏里的查词：从点的那个词起往后查（和 Yomitan 一样取最长匹配，活用形会还原）。 */
interface LyricLookup {
  text: string;
  line: LineContext | null;
  result: FindTermsResult | null;
  loading: boolean;
  error: string | null;
}

/** 查词结果的命中长度按 Unicode 字符计，这里也按字符截。 */
function matchedPrefix(text: string, length: number): string {
  return Array.from(text).slice(0, length).join("");
}

/** 一个词里的字：有注音的套 ruby */
function renderPieces(pieces: Piece[], renderText: (text: string) => ReactNode = (text) => text): ReactNode {
  return pieces.map((piece, k) =>
    piece.reading === undefined ? (
      <Fragment key={k}>{renderText(piece.text)}</Fragment>
    ) : (
      <ruby key={k}>
        {renderText(piece.text)}
        <rt>{piece.reading}</rt>
      </ruby>
    ),
  );
}

/**
 * 这首歌的真实单位时间，供高亮与点击定位共用；换歌（歌词重读）时重取。
 * 取不到就使用逐行 / 纯文本显示，不生成逐字时间。
 */
function useSongWordTimings(lyrics: { utteranceId: number }[], enabled: boolean): WordTiming[] {
  const [state, setState] = useState<{ lyrics: unknown; list: WordTiming[] }>({ lyrics: null, list: [] });
  useEffect(() => {
    if (!enabled || lyrics.length === 0) return;
    let alive = true;
    api.wordTimings(lyrics.map((l) => l.utteranceId)).then(
      (list) => alive && setState({ lyrics, list }),
      () => alive && setState({ lyrics, list: [] }),
    );
    return () => {
      alive = false;
    };
  }, [lyrics, enabled]);
  return enabled && state.lyrics === lyrics ? state.list : NO_TIMINGS;
}

/** 词里有汉字才有振假名可改（含「々」） */
const HAS_KANJI = /[\p{Script=Han}々]/u;

const NO_TIMINGS: WordTiming[] = [];

/** 右栏看的是词典还是例句，记住——下次查词还停在你上次看的那一页。 */
const CORPUS_TAB_KEY = "jp.library.corpusTab";

type CorpusTab = "dict" | "examples";

function readStoredTab(): CorpusTab {
  try {
    return localStorage.getItem(CORPUS_TAB_KEY) === "examples" ? "examples" : "dict";
  } catch {
    return "dict";
  }
}

interface Props {
  library: LibraryState;
  actions: LibraryActions;
  playback: PlaybackState;
  audioReady: boolean;
  onAudioError: (message: string) => void;
  /** 删歌、改歌之后总览的数字要重拉 */
  onLibraryChanged: () => void;
  /** 导入、刮削之后加一：音乐人和专辑列表要重拉 */
  libraryVersion: number;
  /** 从命令面板跳过来时要看的人。消费掉就清空 */
  focusPersonId: number | null;
  onFocusConsumed: () => void;
  /** 词云里点「在检索页看」：带着词云的范围 */
  onSearchWord: (lemma: string, jump?: WordJump) => void;
  /** 外面（分析页）请求打开词云 */
  cloudWanted?: boolean;
  onCloudConsumed?: () => void;
  /** 外面（播放条左下角那张卡片）请求打开全屏歌词 */
  stageWanted?: boolean;
  /** 收到了，把请求清掉 */
  onStageConsumed?: () => void;
  /** 全屏歌词关掉了（App 用它回到进全屏之前的那一页） */
  onStageClosed?: () => void;
  /** 外面（底部「正在唱」字幕）请求回到正在放的这首歌的歌词 */
  songWanted?: boolean;
  onSongConsumed?: () => void;
  /** 外面（别的页面上的「词的去处」）点「看例句和释义」：打开这个词的释义和例句 */
  examplesWanted?: { lemma: string; jump: WordJump } | null;
  onExamplesConsumed?: () => void;
  /** 移出、恢复、删了歌、导入、刮削之后：曲目列表、总览都要重拉 */
  onLibraryReload: () => void;
  /** 外面要打开的工具栏（页头的「添加音乐」、命令面板、状态点、拖进窗口的文件）。`nonce` 让同一个请求能再发一次 */
  toolWanted?: LibraryTool | null;
  onToolConsumed?: () => void;
  /** 按一个列表往下放（播放队列在 App 上，切页也接着放） */
  onPlayList: (tracks: Track[], start?: number) => void;
}

/** 曲库里的三个工具视图。`add` 可以带着要扫的文件夹或文件 */
export type LibraryTool =
  | { kind: "sources"; nonce: number }
  | { kind: "tidy"; nonce: number }
  | { kind: "add"; nonce: number; scan?: ImportRequest };

export function LibraryPage({
  library,
  actions,
  playback,
  audioReady,
  onAudioError,
  onLibraryChanged,
  libraryVersion,
  focusPersonId,
  onFocusConsumed,
  onSearchWord,
  cloudWanted = false,
  onCloudConsumed,
  stageWanted = false,
  onStageConsumed,
  onStageClosed,
  songWanted = false,
  onSongConsumed,
  examplesWanted = null,
  onExamplesConsumed,
  onLibraryReload,
  toolWanted = null,
  onToolConsumed,
  onPlayList,
}: Props) {
  const { tracks, selected, lyrics, credits, lyricsLoading, word, wordJump, wordLoading, activeLemma } =
    library;
  const lyricsRef = useRef<HTMLDivElement>(null);
  const currentLineRef = useRef<HTMLParagraphElement>(null);
  const [lookup, setLookup] = useState<LyricLookup | null>(null);
  const lookupSeq = useRef(0);
  const [corpusTab, setCorpusTab] = useState<CorpusTab>(readStoredTab);
  const pickTab = useCallback((tab: CorpusTab) => {
    setCorpusTab(tab);
    try {
      localStorage.setItem(CORPUS_TAB_KEY, tab);
    } catch {
      // 存不了就只在这次会话里生效
    }
  }, []);

  // 连点几个词时只认最后一次的结果；查的时候先留着上一次的结果，免得右栏闪一下
  const lookUp = useCallback((text: string, line: LineContext | null = null) => {
    const seq = ++lookupSeq.current;
    setLookup((prev) => ({ text, line, result: prev?.result ?? null, loading: true, error: null }));
    dictApi.lookup(text).then(
      (result) => {
        if (lookupSeq.current === seq) setLookup({ text, line, result, loading: false, error: null });
      },
      (e: unknown) => {
        if (lookupSeq.current === seq) {
          setLookup({ text, line, result: null, loading: false, error: String((e as { message?: string })?.message ?? e) });
        }
      },
    );
  }, []);
  // 释义里的站内链接：没有例句上下文
  const lookUpLink = useCallback((text: string) => lookUp(text, null), [lookUp]);

  // 查到结果后问一次 Anki：哪些词已经有卡了
  const mineSettings = useMineSettings();
  const [mineCheck, setMineCheck] = useState<{ result: FindTermsResult; check: MineCheck } | null>(null);
  const lookupResult = lookup?.result ?? null;
  useEffect(() => {
    if (lookupResult === null || lookupResult.dictionaryEntries.length === 0) {
      setMineCheck(null);
      return;
    }
    let alive = true;
    const expressions = lookupResult.dictionaryEntries.map((e) => e.headwords[0]?.term ?? "");
    mineApi.check(mineSettings.model, expressions).then(
      (check) => {
        if (alive) setMineCheck({ result: lookupResult, check });
      },
      () => {
        if (alive) setMineCheck(null);
      },
    );
    return () => {
      alive = false;
    };
  }, [lookupResult, mineSettings.model]);

  // 两边的宽度可以拖，并且记住
  // 大屏（27 寸、2560 宽）第一次打开时两边给宽一点；拖过的照记住的来
  const columns = useColumnWidths(
    "library",
    window.innerWidth >= 1900 ? { left: 320, right: 400 } : { left: 260, right: 320 },
  );
  const artistPhotos = useArtistPhotos();
  // 左栏可以收起来，给中栏（词云、时间轴、歌词）多留地方。记住
  const [browserHidden, setBrowserHidden] = useState(() => {
    try {
      return localStorage.getItem("jp.library.browserHidden") === "1";
    } catch {
      return false;
    }
  });
  const toggleBrowser = useCallback(() => {
    setBrowserHidden((v) => {
      try {
        localStorage.setItem("jp.library.browserHidden", v ? "0" : "1");
      } catch {
        // 只在这次会话里生效
      }
      return !v;
    });
  }, []);
  // 封面按歌查：词云里列出的歌要显示它自己的封面
  const coverOf = useCallback((songId: string) => tracks.find((t) => t.id === songId)?.coverPath ?? "", [tracks]);

  // 曲库维护：编辑、删除（两步确认，不弹窗）、找回丢了的音频
  const [panel, setPanel] = useState<null | "edit" | "repair" | "lineage" | "lyrics" | "sources">(null);
  const [confirmDelete, setConfirmDelete] = useState(false);
  // 维护操作的结果说明，记着是哪首歌的：删掉之后（没有选中的歌）也要看得到删了什么
  const [maintainNote, setMaintainNote] = useState<{ forSong: string | null; text: string } | null>(null);
  const note = maintainNote !== null && maintainNote.forSong === (selected?.id ?? null) ? maintainNote.text : "";
  const [missing, setMissing] = useState<MissingAudio[]>([]);
  const refreshMissing = useCallback(() => {
    libraryApi.missingAudio().then(setMissing, () => undefined);
  }, []);
  useEffect(() => refreshMissing(), [refreshMissing]);
  const missingIds = useMemo(() => new Set(missing.map((m) => m.songId)), [missing]);
  useEffect(() => {
    setConfirmDelete(false);
    setPanel((p) => (p === "edit" ? null : p));
  }, [selected?.id]);

  const deleteSelected = useCallback(async () => {
    if (!selected) return;
    const id = selected.id;
    try {
      const result = await libraryApi.remove(id);
      setConfirmDelete(false);
      await actions.refreshAfterChange([id], true);
      onLibraryChanged();
      refreshMissing();
      setMaintainNote({ forSong: null, text: describeDelete(result) });
      const problem = csvProblem(result.csv);
      if (problem) onAudioError(problem);
    } catch (err) {
      onAudioError(String((err as { message?: string })?.message ?? err));
    }
  }, [selected, actions, onLibraryChanged, refreshMissing, onAudioError]);

  // 换歌时收起查词
  useEffect(() => {
    lookupSeq.current++;
    setLookup(null);
  }, [selected?.id]);

  // 字体、字号、振假名等显示设置；振假名开着时取这首歌的注音；选了自带或导入的字体就按文件加载
  // 有歌词、一个词都没分的歌：查不了词、没有振假名，而且看上去和别的歌没两样。
  // 词典装好之后后端会顺手补，但没词典时入库、或者迁移时被当成「已在库中」跳过的歌，
  // 用户只看得到症状——所以就在歌词上方说清楚，并给一个就地补的按钮。
  const untokenized = !lyricsLoading && lyrics.length > 0 && lyrics.every((line) => line.tokens.length === 0);
  const [tokenizing, setTokenizing] = useState(false);
  const tokenizeNow = useCallback(async () => {
    setTokenizing(true);
    try {
      await api.tokenizeMissingRun();
      retryFurigana();
      await actions.reloadLyrics();
      onLibraryChanged();
    } catch (err) {
      onAudioError(err instanceof Error ? err.message : String(err));
    } finally {
      setTokenizing(false);
    }
  }, [actions, onLibraryChanged, onAudioError]);
  // 歌词状态在外壳里，换页不清：在设置页补完分词回来，这首歌拿的还是补之前那份。
  // 挂载时看一眼，没分词就重读一次（只有这种歌才多读这一次）。
  useEffect(() => {
    if (untokenized) void actions.reloadLyrics();
    // 只在进这一页时看一次，所以依赖是空的
  }, []);

  const display = useLyricsDisplay();
  const furigana = useSongFurigana(selected?.id, display.furigana, display.furiganaMode, onAudioError);
  // 右键一个词改读音（#63）
  const [readingTarget, setReadingTarget] = useState<ReadingTarget | null>(null);
  const closeReading = useCallback(() => setReadingTarget(null), []);
  useLyricFontFiles([display.fontFamily, display.fallbackFamily], onAudioError);
  // 全屏歌词；stageSide 是全屏里右边的查词栏（点了词才出来）
  const [stageOpen, setStageOpen] = useState(false);
  // 播放条左下角那张卡片点一下就进全屏。**请求 + 消费**，和跨页跳转那条路一样：
  // 点卡片时这一页往往还没挂载（人在分析页），用「计数变了才算」会把请求漏掉——
  // 挂载时读到的就是新值，看着像没变过。
  useEffect(() => {
    if (!stageWanted) return;
    onStageConsumed?.();
    if (selected !== null) setStageOpen(true);
  }, [stageWanted, selected, onStageConsumed]);
  const [stageSide, setStageSide] = useState(false);
  const closeStage = useCallback(() => setStageOpen(false), []);
  // 卡拉 OK（封面背景 + KTV 逐字歌词 + 打轴）。换歌就关掉，免得拿着上一首的歌词打轴
  const [karaokeOpen, setKaraokeOpen] = useState(false);
  const closeKaraoke = useCallback(() => setKaraokeOpen(false), []);
  const openKaraoke = useCallback(() => { setStageOpen(false); setKaraokeOpen(true); }, []);
  // 全屏歌词关掉（不是转去卡拉 OK）：告诉 App，从别的页面进来的就回那一页
  const stageWasOpen = useRef(false);
  useEffect(() => {
    if (stageWasOpen.current && !stageOpen && !karaokeOpen) onStageClosed?.();
    stageWasOpen.current = stageOpen;
  }, [stageOpen, karaokeOpen, onStageClosed]);
  useEffect(() => setKaraokeOpen(false), [selected?.id]);
  // 每行拆成「词之间的原文 + 词（里面带注音）」。播放轮询每秒重渲染 10 次，拆分结果要缓存
  const lineSegments = useMemo(
    () =>
      lyrics.map((line) => {
        if (line.tokens.length === 0) return null;
        return (
          segmentLine(line.text, line.tokens, furigana?.get(line.utteranceId) ?? []) ??
          // 注音对不上就不注音，词照样能点
          segmentLine(line.text, line.tokens, [])
        );
      }),
    [lyrics, furigana],
  );
  const lyricsStyle = {
    "--lyric-size": `${display.fontSize}px`,
    "--ruby-size": `${display.rubySize}px`,
    "--lyric-gap": `${display.lineGap}px`,
    "--lyric-letter": `${display.letterSpacing}px`,
    "--lyric-font": lyricFontStack(display.fontFamily, display.fallbackFamily),
  } as CSSProperties;

  // 当前行由位置推导，不是引擎给的——见 usePlayback.ts。
  // **歌词属于 selected，位置属于正在放的那一首**，换歌的一瞬间两者不是同一首。
  const lyricsArePlaying = selected !== null && playback.songId === selected.id;
  // 循环的那一段：区间和微调由 Rust 算（见 lineLoop.ts），这里只显示和调整
  const lineLoop = activeLineLoop(useLineLoopRegion(), playback.loopRegion, selected?.id ?? "");
  const loopTimedIds = useMemo(
    () => lyrics.filter((l) => l.timeSec !== null).map((l) => l.utteranceId),
    [lyrics],
  );
  const loopedIds = useMemo(() => {
    if (!lineLoop) return new Set<number>();
    const a = loopTimedIds.indexOf(lineLoop.firstUtteranceId);
    const b = loopTimedIds.indexOf(lineLoop.lastUtteranceId);
    return new Set(a >= 0 && b >= a ? loopTimedIds.slice(a, b + 1) : [lineLoop.firstUtteranceId]);
  }, [lineLoop, loopTimedIds]);

  // 每行独立验证真实单位；部分行缺失或异常时，只降级该行。
  const karaokeEnabled = useAppSettings().karaokeLyrics;
  const wordTimings = useSongWordTimings(lyrics, true);
  const timelines = useMemo(() => {
    const byLine = new Map<number, WordTiming[]>();
    for (const timing of wordTimings) {
      const list = byLine.get(timing.utteranceId) ?? [];
      list.push(timing);
      byLine.set(timing.utteranceId, list);
    }
    return lyrics.map((line, index) => {
      if (line.tokens.length > 0 && lineSegments[index] === null) return null;
      const next = lyrics.slice(index + 1).find((other) => validLyricTime(other.timeSec)
        && (!validLyricTime(line.timeSec) || other.timeSec > line.timeSec))?.timeSec ?? null;
      const end = lyricEndBound(next, selected?.durationSec ?? null);
      return charTimeline(line.text, line.timeSec, end, byLine.get(line.utteranceId) ?? NO_TIMINGS);
    });
  }, [lyrics, wordTimings, lineSegments, selected?.durationSec]);
  // 只有纯文本时保持 null。若来源本身提供完整词段，可使用其真实起点定位当前行。
  const syncedLyrics = useMemo(() => lyrics.map((line, index) => ({
    ...line, timeSec: validLyricTime(line.timeSec) ? line.timeSec : timelines[index]?.starts[0] ?? null,
  })), [lyrics, timelines]);
  // 当前行：播放器位置为准、两拍之间按倍速插值（playbackClock.ts），行变了才重渲染
  const timedSynced = useMemo(() => timedLines(syncedLyrics), [syncedLyrics]);
  const currentLine = useSyncedLine(
    timedSynced,
    playback.positionSec,
    playback.playState === "playing",
    playback.rate,
    lyricsArePlaying,
  );
  // 自己滚了歌词就先不跟，等点「回到当前歌词」或换歌
  const follow = useFollowScroll(lyricsRef, selected?.id);
  const karaoke = karaokeEnabled && lyricsArePlaying ? timelines[currentLine] ?? null : null;
  useKaraoke(
    karaoke,
    playback.positionSec,
    playback.playState === "playing",
    playback.rate,
    `${stageOpen}|${furigana !== null}|${display.furiganaMode}`,
  );

  // 换歌先回到开头。歌词栏是个常驻的滚动容器，内容换了 scrollTop 不会跟着变，
  // 上一首滚到了 3:38 的位置，新歌一进来就停在半腰。
  // 放在跨页跳转那个 effect 前面：那边用 rAF 滚到指定行，后发生，赢。
  useEffect(() => {
    lyricsRef.current?.scrollTo({ top: 0 });
  }, [selected?.id]);

  // 上边那道渐隐只在滚起来之后才有：停在顶上时淡的就是曲目标题，那样难看。
  useEffect(() => {
    const box = lyricsRef.current;
    if (box === null) return;
    let frame = 0;
    const measure = () => {
      frame = 0;
      box.classList.toggle("scrolled", box.scrollTop > 8);
    };
    const onScroll = () => {
      if (frame === 0) frame = requestAnimationFrame(measure);
    };
    measure();
    box.addEventListener("scroll", onScroll, { passive: true });
    return () => {
      box.removeEventListener("scroll", onScroll);
      if (frame !== 0) cancelAnimationFrame(frame);
    };
  }, [selected?.id]);

  // 跨页跳转过来时滚到指定行
  useEffect(() => {
    const target = library.pendingScrollUtterance;
    if (target === null || lyrics.length === 0) return;
    requestAnimationFrame(() => {
      lyricsRef.current
        ?.querySelector(`[data-utt="${target}"]`)
        ?.scrollIntoView({ block: "center", behavior: prefersReducedMotion() ? "auto" : "smooth" });
      actions.consumeScroll();
    });
  }, [library.pendingScrollUtterance, lyrics, actions]);

  // 歌词跟随。只在播放时滚——用户手动翻歌词时被抢走滚动位置很烦人。
  // 也只在看的就是正在放的那一首时滚：否则换歌、或者一边放一边翻别的歌时，
  // 另一首的位置会把这一屏歌词拖走。
  // 自己滚过（follow.paused）就不抢，直到点「回到当前歌词」。
  useEffect(() => {
    if (!lyricsArePlaying || playback.playState !== "playing" || follow.paused) return;
    currentLineRef.current?.scrollIntoView({ block: "center", behavior: prefersReducedMotion() ? "auto" : "smooth" });
  }, [currentLine, playback.playState, lyricsArePlaying, follow.paused]);

  /** 一行歌词：词之间的原文 + 可点的词（里面带振假名）。普通视图和全屏共用 */
  const renderLineText = (idx: number): ReactNode => {
    const line = lyrics[idx];
    if (line === undefined || selected === null) return null;
    const songId = selected.id;
    // 逐字点亮的那一行：每个字包一层 span（`data-c` 是字符下标），按渲染顺序数下去
    const karaokeLine = karaoke !== null && idx === currentLine;
    // 只有当前行拆成一个个字：其余行原样输出，播放轮询每秒重渲染 10 次，整首都拆开太重
    let c = 0;
    const chars = (text: string): ReactNode => {
      if (!karaokeLine) return text;
      return [...text].map((ch) => {
        const at = c++;
        return (
          <span key={at} className="kc" data-c={at}>
            {ch}
          </span>
        );
      });
    };
    const pieces = (list: Piece[]): ReactNode => renderPieces(list, chars);
    return (
      <span className={karaokeLine ? "text karaoke-line" : "text"} lang="ja"
        data-lyrics-mode={karaokeLine ? "karaoke" : validLyricTime(syncedLyrics[idx]?.timeSec ?? null) ? "lineSynced" : "plain"}>
        {line.tokens.length === 0
          ? chars(line.text)
          : (lineSegments[idx] ?? line.tokens.map((_, index) => ({ kind: "token" as const, index, pieces: [] }))).map((segment, k) => {
              if (segment.kind === "gap") return <Fragment key={`gap-${k}`}>{chars(segment.text)}</Fragment>;
              const i = segment.index;
              const token = line.tokens[i];
              if (token === undefined) return null;
              // 分词对不齐原文时（拆分结果是 null）退回只显示词
              // 从这个词起到行尾，交给词典做最长匹配
              const rest = () => line.tokens.slice(i).map((t) => t.surface).join("");
              const context = { songId, utteranceId: line.utteranceId, tokenIndex: i };
              const lookupToken = () => {
                if (CONTENT_POS.has(token.pos)) void actions.openWord(token.lemma);
                lookUp(rest(), context);
                setStageSide(true);
              };
              const content = segment.pieces.length > 0 ? pieces(segment.pieces) : chars(token.surface);
              // 右键改读音：只有带汉字的词才有振假名可改
              const editReading = HAS_KANJI.test(token.surface)
                ? (e: ReactMouseEvent) => {
                    e.preventDefault();
                    e.stopPropagation();
                    const reading = segment.pieces.map((p) => p.reading ?? p.text).join("");
                    const shown = segment.pieces.some((p) => p.reading !== undefined) ? reading : "";
                    setReadingTarget({ songId, surface: token.surface, reading: shown, x: e.clientX, y: e.clientY });
                  }
                : undefined;
              return CONTENT_POS.has(token.pos) ? (
                <button
                  key={i}
                  className={`token ${activeLemma === token.lemma ? "on" : ""}`}
                  onClick={(e) => {
                    // 点词只查词、不动播放进度（全屏里点行才是跳转）
                    e.stopPropagation();
                    lookupToken();
                  }}
                  onContextMenu={editReading}
                  title={`${token.lemma} · ${POS_LABELS[token.pos] ?? token.pos}`}
                >
                  {content}
                </button>
              ) : (
                <span
                  key={i}
                  className="token-lookup"
                  onClick={(e) => {
                    e.stopPropagation();
                    lookupToken();
                  }}
                  onContextMenu={editReading}
                  title={tr("查词典")}
                >
                  {content}
                </span>
              );
            })}
      </span>
    );
  };

  /**
   * 歌手照片。合作署名（`ずっと真夜中でいいのに。/森カリオペ`）退到第一位演唱者：
   * 信用表本来就是按 `/` 拆的，第一位是主唱，和封面目录的约定一致。
   * 名字本身**精确匹配**，别名不猜——和人物页一样。
   */
  const photoOf = useCallback(
    (artist: string): string =>
      artistPhotos.get(artist) || artistPhotos.get(artist.split("/")[0]?.trim() ?? "") || "",
    [artistPhotos],
  );

  // ── 中栏在看什么 ──
  //
  // 来的路记在一个栈里，左上角的返回按钮一层层退回去。歌本身在 `selected` 里（外壳持有，换页不丢）。
  // 改了成员之后自己加一，和外面的版本号加在一起：两边都只增不减，和一变就重拉
  const [membersVersion, setMembersVersion] = useState(0);
  const bumpMembers = useCallback(() => setMembersVersion((v) => v + 1), []);
  const data = useDirectory(libraryVersion + membersVersion, onAudioError);
  const [view, setView] = useState<LibraryView | null>(() =>
    focusPersonId !== null ? { kind: "person", id: focusPersonId } : selected !== null ? { kind: "song" } : null,
  );
  const trail = useRef<LibraryView[]>([]);
  const [canBack, setCanBack] = useState(false);
  const viewRef = useRef(view);
  viewRef.current = view;
  /** 上一次「看到」的那首。外面换了选中的歌（命令面板、检索）时据此切到歌词 */
  const lastSongId = useRef(selected?.id ?? null);
  const selectedIdRef = useRef(selected?.id ?? null);
  selectedIdRef.current = selected?.id ?? null;
  const go = useCallback((next: LibraryView) => {
    const current = viewRef.current;
    // 离开一首歌时记下是哪一首：「返回」回到的是它，不是后来换上的那首
    const leaving = current?.kind === "song" ? { kind: "song" as const, songId: current.songId ?? selectedIdRef.current ?? undefined } : current;
    const arriving = next.kind === "song" ? { kind: "song" as const } : next;
    // 同一个人、只换了要定位的专辑：不进栈。从一首歌换到另一首要进栈（「返回」回到上一首）
    if (leaving !== null && !sameView(leaving, next)) {
      trail.current = [...trail.current.slice(-30), leaving];
      setCanBack(true);
    }
    viewRef.current = arriving;
    setView(arriving);
  }, []);
  const back = useCallback(() => {
    const previous = trail.current.pop();
    setCanBack(trail.current.length > 0);
    if (previous === undefined) return;
    if (previous.kind === "song" && previous.songId !== undefined && previous.songId !== selectedIdRef.current) {
      // 回到之前看的那首：只是看，不动正在放的
      lastSongId.current = previous.songId;
      void actions.openTrackById(previous.songId, { autoPlay: false });
    }
    const arriving = previous.kind === "song" ? { kind: "song" as const } : previous;
    viewRef.current = arriving;
    setView(arriving);
  }, [actions]);

  // 什么都没看时（第一次进来、没选过歌），先打开排第一的音乐人——中栏空着像没加载出来
  useEffect(() => {
    if (view !== null || data === null) return;
    const first = data.dir.musicians[0];
    if (first !== undefined) setView({ kind: "person", id: first.entry.id });
  }, [view, data]);

  // 别处（命令面板、首页、检索）打开了一首歌：切到歌
  useEffect(() => {
    const id = selected?.id ?? null;
    if (id === lastSongId.current) return;
    lastSongId.current = id;
    if (id !== null) go({ kind: "song", songId: id });
  }, [selected?.id, go]);

  // 页头「添加音乐」、命令面板、状态点、拖进窗口：打开对应的工具视图
  const [importRequest, setImportRequest] = useState<ImportRequest | null>(null);
  const consumeImportRequest = useCallback(() => setImportRequest(null), []);
  useEffect(() => {
    if (toolWanted === null) return;
    go({ kind: toolWanted.kind });
    if (toolWanted.kind === "add" && toolWanted.scan !== undefined) setImportRequest(toolWanted.scan);
    onToolConsumed?.();
  }, [toolWanted, go, onToolConsumed]);
  /** 来源里扫出来的新文件、启动检查发现的新歌：放进「添加音乐」的计划里 */
  const reviewFiles = useCallback(
    (paths: string[]) => {
      go({ kind: "add" });
      setImportRequest({ paths, nonce: Date.now() });
    },
    [go],
  );
  /** 导完了：回到这首新歌（不自动放） */
  const openImported = useCallback(
    (songId: string) => {
      go({ kind: "song" });
      void actions.openTrackById(songId, { autoPlay: false });
    },
    [go, actions],
  );
  const [repairOpen, setRepairOpen] = useState(false);

  // 命令面板点了一个人
  useEffect(() => {
    if (focusPersonId === null) return;
    go({ kind: "person", id: focusPersonId });
    onFocusConsumed();
  }, [focusPersonId, go, onFocusConsumed]);

  /** 专辑：对得上演唱者就去他的档案并定位到这一张，对不上就单独看这张专辑 */
  const openAlbum = useCallback(
    (album: Album) => {
      const owner = albumOwner(album.albumArtist);
      const who = data?.dir.musicians.find((m) => m.entry.name === owner);
      if (who !== undefined) go({ kind: "person", id: who.entry.id, albumId: album.id });
      else go({ kind: "album", albumId: album.id, title: album.title });
    },
    [data, go],
  );

  // 命令面板点了一张专辑（经由 useLibrary 的 albumFilter 传过来）
  useEffect(() => {
    const wanted = library.albumFilter;
    if (wanted === null || data === null) return;
    const album = data.albums.find((a) => a.id === wanted.albumId);
    if (album !== undefined) openAlbum(album);
    else go({ kind: "album", albumId: wanted.albumId, title: wanted.title });
    void actions.setAlbumFilter(null);
  }, [library.albumFilter, data, openAlbum, go, actions]);

  /** 打开一个人：头像从点的地方飞到档案头 */
  const openPerson = useCallback(
    (id: number, from?: HTMLElement) => {
      if (view?.kind === "person" && view.id === id) return;
      morph(() => go({ kind: "person", id }), {
        name: "person-photo",
        from: from?.querySelector(".avatar"),
        to: () => document.querySelector(".profile-photo .avatar"),
      });
    },
    [view, go],
  );

  /** 面包屑上的专辑：在目录里找到就按专辑的规矩走，找不到就单独看 */
  const openAlbumById = (albumId: number, title: string) => {
    const album = data?.albums.find((a) => a.id === albumId);
    if (album !== undefined) openAlbum(album);
    else go({ kind: "album", albumId, title });
  };
  const performers = credits.filter((c) => c.role === "performer");
  const songContext = useMemo(
    () => (selected === null ? null : { personIds: performers.map((c) => c.personId), albumId: selected.albumId }),
    // performers 每次渲染都是新数组；按 id 串比较
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [selected?.id, selected?.albumId, performers.map((c) => c.personId).join(",")],
  );
  /** 右栏的署名按人合并：同一个人作曲又编曲只占一行 */
  const creditPeople = useMemo(() => {
    const byPerson = new Map<number, { personId: number; name: string; roles: string[] }>();
    for (const c of credits) {
      const row = byPerson.get(c.personId) ?? { personId: c.personId, name: c.name, roles: [] };
      if (!row.roles.includes(c.role)) row.roles.push(c.role);
      byPerson.set(c.personId, row);
    }
    return [...byPerson.values()];
  }, [credits]);

  // 歌名旁的「⋯」：编辑、换歌词、删除收在里面。点外面或按 Esc 关
  const [menuOpen, setMenuOpen] = useState(false);
  const menuRef = useRef<HTMLDivElement>(null);
  useMenuFocus(menuRef, menuOpen, () => setMenuOpen(false));
  useEffect(() => setMenuOpen(false), [selected?.id]);
  useDismiss(menuRef, menuOpen, () => setMenuOpen(false));

  /** 打开一首歌：封面从点的地方飞到歌词栏的标题旁（共享元素过渡） */
  const openWithMorph = (track: Track, button: HTMLElement, animate = true) => {
    if (selected?.id === track.id) {
      go({ kind: "song", songId: track.id });
      return;
    }
    const open = () => {
      go({ kind: "song", songId: track.id });
      lastSongId.current = track.id;
      // 只是打开看：正在放的歌不换（播放条空着时顺手备上，按空格就能放）
      void actions.openTrack(track, { autoPlay: false });
    };
    // 已经在看歌词、或者从左栏点的：直接换，不做飞过去的动画。
    // 动画期间页面不接收点击，左栏的双击（播放）会丢掉第二下
    if (!animate || view?.kind === "song") {
      open();
      return;
    }
    morph(
      () => {
        go({ kind: "song", songId: track.id });
        lastSongId.current = track.id;
        // 只是打开看：正在放的歌不换（播放条空着时顺手备上，按空格就能放）
        void actions.openTrack(track, { autoPlay: false });
      },
      {
        name: "track-cover",
        from: button.querySelector(".cover"),
        to: () => document.querySelector(".lyrics .track-head .cover"),
      },
    );
  };

  /**
   * 词云里点一首歌：从那一句开始放，人留在词云里（不切到歌词）。
   * `fullscreen` 时同时进全屏歌词（窗口也全屏）；退出全屏歌词，回到的还是词云。
   * 全屏歌词要等这首歌真的选上了再开，否则会先闪一下上一首。
   */
  const [stageFor, setStageFor] = useState<string | null>(null);
  const playLine = useCallback(
    (songId: string, utteranceId: number, timeSec: number | null, fullscreen: boolean) => {
      lastSongId.current = songId;
      if (fullscreen) setStageFor(songId);
      void actions.openTrackById(songId, {
        scrollTo: utteranceId, seekTo: validLyricTime(timeSec) ? timeSec : null, autoPlay: validLyricTime(timeSec),
      });
    },
    [actions],
  );
  useEffect(() => {
    if (stageFor === null || selected?.id !== stageFor) return;
    setStageFor(null);
    holdFullscreen("stage");
    setStageOpen(true);
  }, [stageFor, selected?.id]);
  // 全屏歌词关了：放开窗口全屏（词云全屏、F11 还开着的话窗口照旧全屏）
  useEffect(() => {
    if (!stageOpen) releaseFullscreen("stage");
  }, [stageOpen]);
  useEffect(() => () => releaseFullscreen("stage"), []);

  // 底部字幕点「回到这一行」：切到歌词（歌词自己会跟着当前行滚过去）
  useEffect(() => {
    if (!songWanted) return;
    onSongConsumed?.();
    if (selected !== null) {
      lastSongId.current = selected.id;
      go({ kind: "song" });
    }
  }, [songWanted, selected, go, onSongConsumed]);

  // 别的页面上的「词的去处」点「看例句和释义」：和词云里点的是同一件事
  useEffect(() => {
    if (examplesWanted === null) return;
    onExamplesConsumed?.();
    go({ kind: "song" });
    lookUp(examplesWanted.lemma);
    void actions.openWord(examplesWanted.lemma, examplesWanted.jump);
  }, [examplesWanted, onExamplesConsumed, go, lookUp, actions]);

  // 分析页点「打开词云」
  useEffect(() => {
    if (!cloudWanted) return;
    go({ kind: "cloud" });
    onCloudConsumed?.();
  }, [cloudWanted, go, onCloudConsumed]);


  // 「词典」这一页的内容。标题行只说查的是哪几个字——折叠交给上面的标签页
  const dictionarySection = lookup !== null && (
    <section className="corpus-dict">
      <h3 className="corpus-dict-head">
        <span className="matched" lang="ja">
          {lookup.result !== null && lookup.result.originalTextLength > 0
            ? matchedPrefix(lookup.text, lookup.result.originalTextLength)
            : matchedPrefix(lookup.text, 8)}
        </span>
        <button className="corpus-dict-close" onClick={() => setLookup(null)} title={tr("关闭这次查词")}>
          <Icon name="close" />
        </button>
      </h3>
      {(
        <LookupResults
          result={lookup.result}
          loading={lookup.loading}
          error={lookup.error}
          emptyText={tr("词典里没有查到（在「词典」页导入词典）")}
          onLookup={lookUpLink}
          compact
          entryActions={(entry) => {
            const check = mineCheck?.result === lookup.result ? mineCheck.check : null;
            const index = lookup.result?.dictionaryEntries.indexOf(entry) ?? -1;
            return (
              <MineButton
                entry={entry}
                context={{
                  lookupText: lookup.text,
                  songId: lookup.line?.songId,
                  utteranceId: lookup.line?.utteranceId,
                  tokenIndex: lookup.line?.tokenIndex,
                  artist: lookup.line?.songId === selected?.id ? selected?.artist : undefined,
                }}
                existing={check !== null && index >= 0 ? check.notes[index] : undefined}
                unavailable={check !== null && !check.connected ? check.message : ""}
                onError={onAudioError}
              />
            );
          }}
        />
      )}
    </section>
  );

  // 右栏：词头（这个词是什么）+ 标签页（词典 / 例句）+ 内容。全屏歌词的查词栏用同一份。
  //
  // 为什么要标签页：原来是「统计 → 词典 → 例句」一路堆下来，想看例句每次都得滚到底，
  // 而词典的释义可以很长。现在两页并列，**选了哪一页记住**——下次查词还停在这一页。
  const examplesSection = word && !wordLoading && (
    <div className="examples">
      {word.examples.map((ex) => (
        <div key={ex.utteranceId} className="example-row">
          <button
            className={`example ${ex.songId === selected?.id ? "same" : ""}`}
            onClick={() =>
              void actions.openTrackById(ex.songId, {
                scrollTo: ex.utteranceId,
                seekTo: ex.timeSec,
                autoPlay: false,
              })
            }
          >
            <span className="ex-text">{ex.text}</span>
            <span className="ex-meta">
              {ex.artist} · {ex.title}
            </span>
          </button>
          {ex.timeSec !== null && (
            <button
              className="kwic-play"
              onClick={() => void audition(actions, ex.utteranceId).catch((e) => onAudioError(String(e)))}
              title={tr("试听这一句（到行尾自动停）")}
              aria-label={tr("试听这一句")}
            >
              <Icon name="play" />
            </button>
          )}
        </div>
      ))}
      {word.examples.length === 0 && <p className="muted">{tr("没有例句")}</p>}
      {word.examples.length >= WORD_EXAMPLE_LIMIT && (
        <p className="muted small">{tr("只列了前 {n} 句，全部在检索页看", { n: WORD_EXAMPLE_LIMIT })}</p>
      )}
    </div>
  );

  const corpusContent = (
    <>
      {!word && !wordLoading && lookup === null && selected !== null && (
        <div className="song-facts">
          <h3 className="side-head">{tr("这首歌")}</h3>
          <dl className="facts">
            {selected.album && <><dt>{tr("专辑")}</dt><dd>{selected.album}</dd></>}
            {selected.year && <><dt>{tr("年份")}</dt><dd>{selected.year}</dd></>}
            {selected.genre && <><dt>{tr("流派")}</dt><dd>{selected.genre}</dd></>}
            {selected.durationSec !== null && <><dt>{tr("时长")}</dt><dd>{formatDuration(selected.durationSec)}</dd></>}
            <dt>{tr("歌词")}</dt><dd>{lyrics.length > 0 ? tr("{length} 行", { length: lyrics.length }) : tr("没有")}</dd>
          </dl>
          {credits.length > 0 && (
            <>
              <h3 className="side-head">{tr("署名")}</h3>
              {creditPeople.map((c, i) => (
                <button key={c.personId} className="peer" style={{ ["--n" as string]: i }} onClick={() => openPerson(c.personId)}>
                  <Avatar path={c.roles.includes("performer") ? photoOf(c.name) : ""} name={c.name} size={30} />
                  <span className="peer-text">
                    <b>{c.name}</b>
                    <small>{c.roles.map((r) => ROLE_LABELS[r] ?? r).join(" / ")}</small>
                  </span>
                </button>
              ))}
            </>
          )}
          <SongProfile songId={selected.id} onSearchWord={onSearchWord} />
          <p className="muted small hint">{tr("点歌词里的词，这里换成释义和它在整个语料里的例句")}</p>
        </div>
      )}
      {!word && !wordLoading && lookup === null && selected === null && (
        <p className="muted pad">{tr("点歌词里的词：看释义，以及它在整个语料里的样子")}</p>
      )}
      {wordLoading && <p className="muted pad">{tr("查询中…")}</p>}
      {word && !wordLoading && (
        <>
          <h2 className="lemma">{word.lemma}</h2>
          <div className="numbers">
            <Stat label={tr("出现")} value={word.occurrences} align="start" />
            <Stat label={tr("歌曲")} value={word.songCount} align="start" />
            <Stat label={tr("歌手")} value={word.artistCount} align="start" />
          </div>
          {wordJump !== null && wordJump.label !== "" && (
            <p className="muted small word-scope">
              {tr("只看 {label}", { label: wordJump.label })}
              <button className="link-btn" onClick={() => void actions.openWord(word.lemma)}>{tr("看整个库")}</button>
            </p>
          )}
          <SubcorpusPicker onError={onAudioError} onChange={() => void actions.openWord(word.lemma, wordJump)} />
          {word.firstYear && (
            <p className="muted small">
              {word.firstYear} — {word.lastYear}
            </p>
          )}
          <div className="chips">
            {word.posDistribution.slice(0, 4).map((p) => (
              <span className="chip" key={p.pos}>
                {POS_LABELS[p.pos] ?? p.pos} {p.count}
              </span>
            ))}
          </div>
        </>
      )}

      {(word !== null || lookup !== null) && !wordLoading && (
        <>
          <Segmented
            className="corpus-tabs"
            label={tr("查词栏显示什么")}
            value={corpusTab}
            onChange={pickTab}
            options={[
              { value: "dict", label: tr("词典") },
              { value: "examples", label: <>{tr("例句")}{word ? ` ${word.examples.length}` : ""}</> },
            ]}
          />
          {corpusTab === "dict"
            ? dictionarySection || <p className="muted pad">{tr("这次没有查词典（点歌词里的词会查）")}</p>
            : examplesSection || <p className="muted pad">{tr("没有例句")}</p>}
        </>
      )}
    </>
  );

  const backButton = canBack && (
    <button className="btn nav-back" onClick={back} title={tr("返回")} aria-label={tr("返回")}>
      <Icon name="back" />
    </button>
  );
  const songView = view?.kind === "song" || view === null;
  /** 关系网、时间轴、词云、档案占中栏加右栏 */
  const wide = view !== null && view.kind !== "song";

  // 空曲库：整页只有「添加音乐」。这就是全部的引导
  const tool = view?.kind === "sources" || view?.kind === "tidy" || view?.kind === "add";
  if (tracks.length === 0 && !tool) {
    return (
      <div className="library-empty">
        <ImportPage
          onError={onAudioError}
          onImported={onLibraryReload}
          request={importRequest}
          onRequestConsumed={consumeImportRequest}
          onOpenSong={openImported}
        />
      </div>
    );
  }

  return (
    <div
      className={`columns library-page ${browserHidden ? "browser-hidden" : ""}`}
      style={browserHidden ? { gridTemplateColumns: `0px 0px minmax(0, 1fr) 6px ${columns.widths.right}px` } : columns.style}
      ref={columns.container}
    >
      {browserHidden && (
        <button className="btn browser-reveal" onClick={toggleBrowser} title={tr("展开左栏")} aria-label={tr("展开左栏")}>
          <Icon name="panelShow" />
        </button>
      )}
      <LibraryBrowser
        data={data}
        tracks={tracks}
        view={view ?? { kind: "song" }}
        selectedSongId={selected?.id ?? null}
        missingIds={missingIds}
        onOpenPerson={openPerson}
        onOpenAlbum={openAlbum}
        onOpenTrack={(track, from) => openWithMorph(track, from, false)}
        onPlayList={onPlayList}
        songContext={songContext}
        playingSongId={playback.songId}
        playingNow={playback.playState === "playing"}
        onOpenGraph={() => go({ kind: "graph", focus: view?.kind === "person" ? view.id : null })}
        onOpenTimeline={() => go({ kind: "timeline" })}
        onOpenCloud={() => go({ kind: "cloud" })}
        onHide={toggleBrowser}
      />

      <ColumnSplitter
        className="split-left"
        edge="left"
        label={tr("曲库左栏宽度")}
        onDrag={columns.drag}
        onNudge={columns.nudge}
        onReset={columns.reset}
      />

      {view?.kind === "graph" && (
        <main className="pane graph-pane">
          {backButton}
          <GraphView data={data} initialFocus={view.focus ?? null} onOpenPerson={(id) => go({ kind: "person", id })} />
        </main>
      )}

      {view?.kind === "cloud" && (
        <main className="pane graph-pane cloud-pane">
          {backButton}
          <CloudView
            playing={playback.songId !== null ? { songId: playback.songId, utteranceId: lyrics[currentLine]?.utteranceId ?? -1 } : null}
            nowLine={
              lyricsArePlaying && selected !== null && lyrics[currentLine] !== undefined
                ? { songId: selected.id, title: selected.title, artist: selected.artist, text: lyrics[currentLine]!.text }
                : null
            }
            onPlayLine={playLine}
            coverOf={coverOf}
            covered={stageOpen}
            libraryVersion={libraryVersion}
            onSearchWord={onSearchWord}
            onShowExamples={(lemma, jump) => {
              go({ kind: "song" });
              // 释义：原来只有点歌词里的词才查词典，从词云过来右栏只剩例句
              lookUp(lemma);
              void actions.openWord(lemma, jump);
            }}
            onError={onAudioError}
          />
        </main>
      )}

      {view?.kind === "sources" && (
        <main className="pane profile-pane sources-pane" data-tool="sources">
          {backButton}
          <LibrarySources onReview={reviewFiles} onChanged={() => { onLibraryReload(); refreshMissing(); void actions.reloadLyrics(); }} onError={onAudioError} version={libraryVersion} />
          {missing.length > 0 && (
            <div className="sources-missing">
              <div className="section-head">
                <h2>{tr("找不到音频的歌")}</h2>
                <span className="muted small">{tr("{length} 首", { length: missing.length })}</span>
                {!repairOpen && <CommandButton icon="folder" label={tr("找回…")} onClick={() => setRepairOpen(true)} />}
              </div>
              {repairOpen && (
                <AudioRepair
                  missing={missing}
                  onApplied={(ids) => {
                    refreshMissing();
                    void actions.refreshAfterChange(ids, false);
                  }}
                  onClose={() => setRepairOpen(false)}
                  onError={onAudioError}
                />
              )}
            </div>
          )}
          <WatchedFolders onReview={reviewFiles} onError={onAudioError} disabled={false} refreshKey={libraryVersion} />
        </main>
      )}

      {view?.kind === "tidy" && (
        <main className="pane tool-pane" data-tool="tidy">
          {backButton}
          <ScrapePage onError={onAudioError} onChanged={onLibraryReload} />
        </main>
      )}

      {view?.kind === "add" && (
        <main className="pane tool-pane">
          {backButton}
          <ImportPage
            onError={onAudioError}
            onImported={onLibraryReload}
            request={importRequest}
            onRequestConsumed={consumeImportRequest}
            onOpenSong={openImported}
          />
        </main>
      )}

      {view?.kind === "timeline" && (
        <main className="pane graph-pane timeline-pane">
          {backButton}
          <TimelineView
            data={data}
            version={libraryVersion}
            playingSongId={playback.songId}
            onOpenPerson={(id) => go({ kind: "person", id })}
            onOpenAlbum={(id, albumId) => go({ kind: "person", id, albumId })}
            onPlaySong={(songId) => {
              // 只放不看：人留在时间树里，歌词栏也不换
              void actions.playTrackById(songId);
            }}
            onError={onAudioError}
          />
        </main>
      )}

      {(view?.kind === "person" || view?.kind === "album") && (
        <main className="pane profile-pane" key={view.kind === "person" ? `p${view.id}` : `a${view.albumId}`}>
          {backButton}
          {view.kind === "person" ? (
            <PersonProfile
              personId={view.id}
              data={data}
              focusAlbumId={view.albumId ?? null}
              playingSongId={playback.songId}
              playingNow={playback.playState === "playing"}
              onOpenPerson={openPerson}
              onOpenTrack={openWithMorph}
              onPlayList={onPlayList}
              onMembersChanged={bumpMembers}
              onOpenCloud={() => {
                focusCloudOn(view.id);
                go({ kind: "cloud" });
              }}
              onOpenGraph={() => go({ kind: "graph", focus: view.id })}
              onOpenTimeline={() => {
                focusTimelineOn(view.id);
                go({ kind: "timeline" });
              }}
              onError={onAudioError}
            />
          ) : (
            <AlbumView
              album={data?.albums.find((a) => a.id === view.albumId) ?? null}
              title={view.title}
              playingSongId={playback.songId}
              playingNow={playback.playState === "playing"}
              onOpenTrack={openWithMorph}
              onPlayList={onPlayList}
              onError={onAudioError}
            />
          )}
        </main>
      )}

      {/* 歌词栏一直挂着、看人时只是藏起来：回到这首歌时滚动位置还在 */}
      <main
        className={`pane lyrics ${furigana !== null ? "with-furigana" : ""} ${songView ? "" : "is-hidden"}`}
        ref={lyricsRef}
        style={lyricsStyle}
      >
        {backButton}
        {follow.paused && lyricsArePlaying && currentLine >= 0 && (
          <div className="follow-resume">
            <button className="btn" onClick={() => {
              follow.resume();
              currentLineRef.current?.scrollIntoView({ block: "center", behavior: "smooth" });
            }}>
              {tr("回到当前歌词")}
            </button>
          </div>
        )}
        {panel === "repair" && (
          <AudioRepair
            missing={missing}
            onApplied={(ids) => {
              refreshMissing();
              void actions.refreshAfterChange(ids, false);
              setMaintainNote({ forSong: selected?.id ?? null, text: tr("找回了 {length} 首的音频", { length: ids.length }) });
            }}
            onClose={() => setPanel(null)}
            onError={onAudioError}
          />
        )}
        {panel !== "repair" && note && !selected && <p className="maintain-note">{note}</p>}
        {panel !== "repair" && !selected && <p className="muted pad">{tr("从左侧选一位音乐人、一张专辑或一首歌")}</p>}
        {panel !== "repair" && selected && (
          <>
            <nav className="crumbs" aria-label={tr("这首歌在哪")}>
              {performers.length > 0
                ? performers.map((c, i) => (
                    <Fragment key={c.personId}>
                      {i > 0 && <span className="crumb-sep">/</span>}
                      <button onClick={() => openPerson(c.personId)}>{c.name}</button>
                    </Fragment>
                  ))
                : <span>{selected.artist || tr("未知歌手")}</span>}
              {selected.album && (
                <>
                  <span className="crumb-sep"><Icon name="chevronRight" /></span>
                  {selected.albumId !== null ? (
                    <button onClick={() => openAlbumById(selected.albumId!, selected.album)}>{selected.album}</button>
                  ) : (
                    <span>{selected.album}</span>
                  )}
                </>
              )}
              <span className="crumb-sep"><Icon name="chevronRight" /></span>
              <b>{selected.title}</b>
            </nav>
            <div className="track-head track-head-row">
              <Cover path={selected.coverPath} size={96} alt="" rounded={6} />
              <div className="track-head-text">
                <h1>{selected.title}</h1>
                <p className="muted">
                  {selected.artist}
                  {selected.album && ` · ${selected.album}`}
                  {selected.year && ` · ${selected.year}`}
                </p>
                {credits.length > 0 && (
                  <ul className="credits">
                    {credits.map((c) => (
                      <li key={`${c.role}-${c.personId}`}>
                        <button className="credit-link" onClick={() => openPerson(c.personId)} title={tr("看 {name} 的档案", { name: c.name })}>
                          <span className="role">{ROLE_LABELS[c.role] ?? c.role}</span>
                          {c.name}
                        </button>
                      </li>
                    ))}
                  </ul>
                )}
              </div>
              <div className="track-side">
                <div className="track-tools">
                  <LyricsTools display={display} onError={onAudioError} onExpand={() => setStageOpen(true)} onKaraoke={lyrics.length > 0 ? openKaraoke : undefined} />
                  <div className="more-menu" ref={menuRef}>
                    <button
                      className={`btn more-btn ${menuOpen ? "on" : ""}`}
                      onClick={() => setMenuOpen((v) => !v)}
                      title={tr("更多")}
                      aria-label={tr("更多")}
                      aria-expanded={menuOpen}
                    >
                      <Icon name="more" />
                    </button>
                    {menuOpen && (
                      <div className="menu-panel" role="menu">
                        <button role="menuitem" onClick={() => { setMenuOpen(false); setPanel(panel === "edit" ? null : "edit"); }}>{tr("编辑信息")}</button>
                        <button role="menuitem" onClick={() => { setMenuOpen(false); setPanel(panel === "sources" ? null : "sources"); }}>{tr("歌词来源与同步")}</button>
                        <button role="menuitem" onClick={() => { setMenuOpen(false); setPanel(panel === "lineage" ? null : "lineage"); }}>{tr("来源与校验")}</button>
                        {lyrics.length > 0 && (
                          <button role="menuitem" onClick={() => { setMenuOpen(false); setPanel(panel === "lyrics" ? null : "lyrics"); }}>{tr("逐行编辑歌词")}</button>
                        )}
                        {lyrics.length > 0 && (
                          <LyricsFill songId={selected.id} hasLyrics onAttached={() => void actions.reloadLyrics()} onError={onAudioError} />
                        )}
                        <hr />
                        <button role="menuitem" className="danger" onClick={() => { setMenuOpen(false); setConfirmDelete(true); }}>{tr("删除这首歌…")}</button>
                      </div>
                    )}
                  </div>
                </div>
                {confirmDelete && (
                  <span className="confirm-delete">{tr("删掉《{title}》？歌词和分词一起删，音频文件不动", { title: selected.title })}<button className="link-btn danger" onClick={() => void deleteSelected()}>{tr("确认删除")}</button>
                    <button className="link-btn" onClick={() => setConfirmDelete(false)}>{tr("取消")}</button>
                  </span>
                )}
              </div>
            </div>
            {panel === "edit" && (
              <SongEditor
                key={selected.id}
                track={selected}
                onSaved={(report) => {
                  setPanel(null);
                  setMaintainNote({ forSong: selected.id, text: describeEdit(report) });
                  void actions.refreshAfterChange([selected.id], false);
                  onLibraryChanged();
                  const problem = csvProblem(report.csv);
                  if (problem) onAudioError(problem);
                }}
                onCancel={() => setPanel(null)}
                onError={onAudioError}
              />
            )}
            {panel === "lyrics" && (
              <LyricsEditor
                key={selected.id}
                songId={selected.id}
                lines={lyrics}
                onSaved={(text) => {
                  setPanel(null);
                  setMaintainNote({ forSong: selected.id, text });
                  void actions.reloadLyrics();
                }}
                onCancel={() => setPanel(null)}
                onError={onAudioError}
              />
            )}
            {panel === "sources" && (
              <LyricSourcesPanel
                key={selected.id}
                songId={selected.id}
                onLyricsChanged={() => void actions.reloadLyrics()}
                onClose={() => setPanel(null)}
                onError={onAudioError}
              />
            )}
            {panel === "lineage" && (
              <SongLineagePanel
                key={selected.id}
                songId={selected.id}
                onLyricsChanged={() => void actions.reloadLyrics()}
                onClose={() => setPanel(null)}
                onError={onAudioError}
              />
            )}
            {note && <p className="maintain-note">{note}</p>}
            {missingIds.has(selected.id) && (
              <p className="warn small">{tr("这首歌的音频文件找不到了：")}{selected.audioPath || tr("（没有记录路径）")}{tr("。")}
                <button className="link-btn" onClick={() => setPanel("repair")}>{tr("找回")}</button>
              </p>
            )}

            {untokenized && (
              <p className="warn small">{tr("还没分词，点不了词，也没有振假名。")}<button className="link-btn" onClick={() => void tokenizeNow()} disabled={tokenizing}>
                  {tokenizing ? tr("分词中…") : tr("现在补分词")}
                </button>
              </p>
            )}
            {lyricsLoading && <p className="muted pad">{tr("加载歌词…")}</p>}
            {!lyricsLoading && lyrics.length === 0 && (
              <div className="empty-state pad">
                <p>{tr("这首歌还没有歌词")}</p>
                <p className="muted small">{tr("在线搜一下，或者自己选一份歌词文件。")}</p>
                <LyricsFill
                  songId={selected.id}
                  hasLyrics={false}
                  onAttached={() => void actions.reloadLyrics()}
                  onError={onAudioError}
                />
              </div>
            )}

            {lineLoop && (
              <LoopAdjustBar
                region={lineLoop}
                timedIds={loopTimedIds}
                durationSec={playback.durationSec}
                onError={onAudioError}
              />
            )}

            {lyrics.map((line, idx) => {
              const active = idx === currentLine;
              const startSec = syncedLyrics[idx]?.timeSec ?? null;
              const looped = loopedIds.has(line.utteranceId);
              return (
                <p
                  className={`line ${active ? "current" : ""} ${looped ? "looped" : ""}`}
                  key={line.utteranceId}
                  data-utt={line.utteranceId}
                  // 换歌时前十几行依次浮上来，再往后一起出（见 styles.css「动效」）
                  style={{ ["--n" as string]: Math.min(idx, 16) }}
                  ref={active ? currentLineRef : undefined}
                >
                  <button
                    className="time"
                    disabled={!audioReady || !validLyricTime(startSec)}
                    onClick={() => {
                      if (!validLyricTime(startSec)) return;
                      follow.resume();
                      void api.audioSeek(startSec);
                    }}
                    title={!validLyricTime(startSec) ? tr("这行没有时间轴") : tr("跳到这一句")}
                  >
                    {!validLyricTime(startSec) ? "—" : formatDuration(startSec)}
                  </button>
                  <button
                    className="loop-line"
                    disabled={!audioReady || !validLyricTime(line.timeSec)}
                    onClick={async () => {
                      if (looped) {
                        await stopLineLoop();
                      } else if (!(await startLineLoop(line.utteranceId))) {
                        onAudioError(tr("这一句太短，无法循环"));
                      }
                    }}
                    title={looped ? tr("取消单句循环") : tr("循环这一句")}
                  >
                    🔁
                  </button>
                  {renderLineText(idx)}
                </p>
              );
            })}
          </>
        )}
      </main>

      <ColumnSplitter
        className={`split-right ${wide ? "is-hidden" : ""}`}
        edge="right"
        label={tr("查词栏宽度")}
        onDrag={columns.drag}
        onNudge={columns.nudge}
        onReset={columns.reset}
      />

      <aside className={`pane corpus ${wide ? "is-hidden" : ""}`}>{corpusContent}</aside>

      {readingTarget && (
        <ReadingEditor target={readingTarget} onChanged={refreshFurigana} onClose={closeReading} onError={onAudioError} />
      )}

      {stageOpen && selected && (
        <LyricsStage
          title={selected.title}
          meta={[selected.artist, selected.album, selected.year].filter(Boolean).join(" · ")}
          coverPath={selected.coverPath}
          track={selected}
          credits={credits}
          photoOf={photoOf}
          lines={syncedLyrics}
          currentLine={currentLine}
          renderText={renderLineText}
          canSeek={audioReady}
          onSeekLine={(idx) => {
            const time = syncedLyrics[idx]?.timeSec ?? null;
            if (audioReady && validLyricTime(time)) void api.audioSeek(time);
          }}
          display={display}
          withFurigana={furigana !== null}
          style={lyricsStyle}
          side={stageSide && (word !== null || wordLoading || lookup !== null) ? corpusContent : null}
          onCloseSide={() => {
            // 关掉查词栏时把歌词上那个记号也清掉——面板都关了，记号留着没有意义
            setStageSide(false);
            setLookup(null);
            actions.clearWord();
          }}
          onError={onAudioError}
          onClose={closeStage}
          onKaraoke={openKaraoke}
        />
      )}

      {karaokeOpen && selected && (
        <KaraokeStage
          track={selected}
          coverPath={selected.coverPath}
          credits={credits}
          lyrics={lyrics}
          timelines={timelines}
          segments={lineSegments}
          wordTimings={wordTimings}
          playback={playback}
          style={lyricsStyle}
          onSaved={() => void actions.reloadLyrics()}
          onError={onAudioError}
          onClose={closeKaraoke}
        />
      )}
    </div>
  );
}

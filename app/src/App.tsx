import { Icon } from "./components/Icon";
/**
 * 应用外壳：导航 + 页面切换 + 常驻播放条。
 *
 * **播放条常驻、状态在 Rust 侧**，所以切页不会中断播放——
 * 这是要求书第十八条那句「不应该感觉自己在几个独立的软件之间切换」
 * 在架构上的落地，不是靠 UI 技巧堆出来的。
 *
 * Corpus First 体现在首页的**版面顺序**上：先语料概览、再高频词入口，
 * 收听记录排在后面。打开软件第一眼看到的是「这个库里有什么」，
 * 不是「你最近在听什么」。
 */

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "./events";

import { api, NO_DICTIONARY, type HealthReport, type LyricsUpgradeProgress, type MatchField, type NewAudio, type Overview, type QuickHit, type ReleaseInfo } from "./api";
import { UpdateDialog } from "./components/UpdateDialog";
import { LanguagePicker } from "./components/LanguagePicker";
import { needsLanguageChoice } from "./i18n";
import { messageOf } from "./errors";
import { CommandPalette, type PaletteCommand, type PaletteMode } from "./components/CommandPalette";
import { NavIcon } from "./components/NavIcons";
import { CorpusStatus } from "./components/CorpusStatus";
import { invalidatePerformers } from "./components/PerformerPicker";
import { NowCaption } from "./components/NowCaption";
import type { WordPanelLinks } from "./components/WordWhere";
import { Player } from "./components/Player";
import { SudachiBanner } from "./components/SudachiBanner";
import { useUiFont, warmFontOptions } from "./fonts";
import { useTheme, useUiScale } from "./theme";
import { useAppSettings } from "./settings";
import { Stat } from "./components/Stat";
import { AnalyticsPage } from "./pages/AnalyticsPage";
import { HomePage, useHomeData } from "./pages/HomePage";
import { StartupBackdrop, StartupSplash, useCoverWall } from "./components/StartupBackdrop";
import { currentIgnores, newItems } from "./newSongs";
import { AnkiPage } from "./pages/AnkiPage";
import { DictionaryPage } from "./pages/DictionaryPage";
import { KwicPage, type KwicRequest } from "./pages/KwicPage";
import type { WordJump } from "./wordCloud";
import { LibraryPage, type LibraryTool } from "./pages/LibraryPage";
import { CommandButton } from "./components/CommandButton";
import { classifyDrop, dropsClaimed } from "./dropFiles";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { openSettingsSection, SettingsPage } from "./pages/SettingsPage";
import { useLibrary } from "./useLibrary";
import { toggleFullscreen } from "./fullscreen";
import { useHotkeys } from "./useHotkeys";
import { useCurrentLine, usePlaybackState } from "./usePlayback";
import { validLyricTime } from "./wordTiming";
import { tr } from "./i18n";
import { installHooks } from "./e2e";
import { usePlayQueue } from "./playQueue";
import type { Track } from "./api";

/**
 * 正在放的那首歌的信息（播放条要显示）。先在手边的列表里找，找不到再去后端查一次。
 * 引擎只报 id；歌名、封面得自己找。
 */
function usePlayingTrack(songId: string, selected: Track | null, tracks: Track[], queued: Track[]): Track | null {
  const [fetched, setFetched] = useState<Track | null>(null);
  const known = !songId
    ? null
    : selected?.id === songId
      ? selected
      : (queued.find((t) => t.id === songId) ?? tracks.find((t) => t.id === songId) ?? null);
  useEffect(() => {
    if (!songId || known !== null || fetched?.id === songId) return;
    let alive = true;
    void api
      .getTrack(songId)
      .then((t) => alive && setFetched(t))
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [songId, known, fetched?.id]);
  return known ?? (fetched?.id === songId ? fetched : null);
}

/** 和 styles.css「窗口宽窄」那一节的断点一致 */
const NARROW_WINDOW = "(max-width: 1100px)";

type Route = "home" | "kwic" | "library" | "analytics" | "anki" | "dict" | "settings";

const ROUTES: { key: Route; label: string; hint: string }[] = [
  { key: "home", label: tr("首页"), hint: tr("继续听 · 今日 · 语料库") },
  { key: "kwic", label: tr("检索"), hint: tr("KWIC 语境检索与歌词全文") },
  { key: "library", label: tr("曲库"), hint: tr("音乐人 · 专辑 · 歌曲 · 关系网 · 时间轴 · 词云") },
  { key: "analytics", label: tr("分析"), hint: tr("词表 · 词簇 · 活用与写法 · 音系 · 丰富度 · 对比") },
  { key: "anki", label: "Anki", hint: tr("选词 · 用语料例句做卡片") },
  { key: "dict", label: tr("词典"), hint: tr("查词 · 释义 · 音调 · 词频") },
];

/** 设置不排在导航列表里，钉在左下角——和 Windows 11 设置、Niratan 一样 */
const SETTINGS_ROUTE = { key: "settings" as const, label: tr("设置"), hint: tr("外观 · 歌词 · 查词 · 制卡 · 语料处理 · 更新") };

type Status = { kind: "loading" } | { kind: "error"; message: string } | { kind: "ready" };

export default function App() {
  const [status, setStatus] = useState<Status>({ kind: "loading" });
  const [health, setHealth] = useState<HealthReport | null>(null);
  const [overview, setOverview] = useState<Overview | null>(null);
  const [route, setRoute] = useState<Route>("home");
  const [splash, setSplash] = useState(true);
  const [tracksLoaded, setTracksLoaded] = useState(false);
  // 导航栏展开 / 收起（照 WinUI 的 NavigationView）。窄屏和想多留内容宽度时收起
  // 窗口窄于 1100px 时导航自动收成图标，放宽了再展开；中间用户手动开合的照旧
  const [navOpen, setNavOpen] = useState(() => !window.matchMedia(NARROW_WINDOW).matches);
  useEffect(() => {
    const query = window.matchMedia(NARROW_WINDOW);
    const follow = () => setNavOpen(!query.matches);
    query.addEventListener("change", follow);
    return () => query.removeEventListener("change", follow);
  }, []);
  const [notice, setNotice] = useState<string | null>(null);

  const settings = useAppSettings();
  useTheme(settings.theme);
  useUiScale(settings.uiScale);
  useUiFont(settings.uiFont, useCallback((message: string) => setNotice(message), []));
  const audioReady = health?.audioReady ?? false;
  const playback = usePlaybackState(audioReady);
  /** 「进全屏歌词」的请求。曲库页收到之后自己清掉（和跨页跳转同一个路子） */
  const [stageWanted, setStageWanted] = useState(false);
  /** 从别的页面进的全屏歌词：退出来回到那一页（词云就是这样，现在每一页都这样） */
  const [stageReturn, setStageReturn] = useState<Route | null>(null);
  const openStage = useCallback(() => {
    setStageReturn(route === "library" ? null : route);
    setRoute("library");
    setStageWanted(true);
  }, [route]);
  const consumeStage = useCallback(() => setStageWanted(false), []);
  const onStageClosed = useCallback(() => {
    if (stageReturn === null) return;
    setRoute(stageReturn);
    setStageReturn(null);
  }, [stageReturn]);
  /** 底部字幕「回到这一行」：去资料库看这首的歌词 */
  const [songWanted, setSongWanted] = useState(false);
  const consumeSong = useCallback(() => setSongWanted(false), []);
  /** 分析页点「打开词云」：去资料库开词云（请求 + 消费，和全屏歌词一样） */
  const [cloudWanted, setCloudWanted] = useState(false);
  const openCloud = useCallback(() => {
    setRoute("library");
    setCloudWanted(true);
  }, []);
  const consumeCloud = useCallback(() => setCloudWanted(false), []);

  // 变调缓存的上限记在这边的设置里，后端每次启动都从默认值开始：启动时、改了之后各报一次
  useEffect(() => {
    void api.pitchCacheSetLimit(settings.pitchCacheLimitMb).catch(() => undefined);
  }, [settings.pitchCacheLimitMb]);

  // 启动时检查更新（设置里可关）。只问版本号；有新版就弹窗，装不装、什么时候装由人决定
  // （装更新会关掉应用，不能趁人听歌时自己装）。点过「跳过这个版本」的那一版不再弹。
  // 放在这里而不是设置页：用户不进设置也该知道有新版。
  const [updateOffer, setUpdateOffer] = useState<{ current: string; release: ReleaseInfo } | null>(null);
  // 第一次启动：先选界面语言
  const [pickLanguage, setPickLanguage] = useState(needsLanguageChoice);
  useEffect(() => {
    if (!settings.autoCheckUpdates) return;
    let alive = true;
    const timer = setTimeout(() => {
      void api
        .updateCheck()
        .then((status) => {
          if (!alive || !status.updateAvailable || status.latest === null) return;
          if (status.skipped || (status.channel === "stable" && status.latest.version === settings.skippedUpdateVersion)) return;
          setUpdateOffer({ current: status.current, release: status.latest });
        })
        .catch(() => undefined); // 没网、被限流都不该在启动时打扰用户
    }, 4000);
    return () => {
      alive = false;
      clearTimeout(timer);
    };
    // 开关改了之后不重新跑：这一轮已经查过了
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // 启动时看一眼来源文件夹里有没有还没导入的音频（曲库 › 来源里可关）。只读；发现了记在导航栏底部的状态点上，
  // 导不导由人决定。放在这里而不是曲库里：用户往文件夹里丢了歌，不该还得记着去点一下。
  const [newAudio, setNewAudio] = useState<NewAudio | null>(null);
  const ready = status.kind === "ready";
  useEffect(() => {
    if (!ready) return;
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
      setSplash(false);
      return;
    }
    // A missing or very slow image must never block the application.
    const timer = window.setTimeout(() => setSplash(false), 1800);
    return () => window.clearTimeout(timer);
  }, [ready]);
  useEffect(() => {
    if (!ready || !settings.autoCheckNewSongs) return;
    let alive = true;
    // 等首屏的几个查询先走完：翻目录和它们抢的是同一把库锁的开头那一小段
    const timer = setTimeout(() => {
      const ignored = currentIgnores();
      void api
        .libraryNewAudio(ignored.folders, ignored.files)
        .then((found) => {
          if (alive && newItems(found.scan).length > 0) setNewAudio(found);
        })
        // 查不了（盘没插、目录没权限）不该在启动时打扰用户；导入页上手动查的时候会报出来
        .catch((err: unknown) => console.warn(tr("启动时查新歌失败"), err));
    }, 1500);
    return () => {
      alive = false;
      clearTimeout(timer);
    };
    // 开关改了之后不重新跑：这一轮已经查过了
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ready]);
  // 曲库里的工具视图（来源、整理、添加音乐）：请求 + 消费，和全屏歌词一样
  const [libraryTool, setLibraryTool] = useState<LibraryTool | null>(null);
  const consumeLibraryTool = useCallback(() => setLibraryTool(null), []);
  const openTool = useCallback((tool: LibraryTool) => {
    setRoute("library");
    setLibraryTool(tool);
  }, []);
  useEffect(() => installHooks((path) => openTool({ kind: "add", nonce: Date.now(), scan: { paths: [], folder: path, nonce: Date.now() } })), [openTool]);

  // 拖进窗口：一个文件夹或几首音频，去「添加音乐」扫。来源页挂着时它自己接（拖进来是加来源）
  const [dropping, setDropping] = useState(false);
  useEffect(() => {
    let alive = true;
    const off = getCurrentWebview().onDragDropEvent((event) => {
      if (!alive || dropsClaimed()) return;
      const kind = event.payload.type;
      if (kind === "enter" || kind === "over") setDropping(true);
      else if (kind === "leave") setDropping(false);
      else if (kind === "drop") {
        setDropping(false);
        const target = classifyDrop(event.payload.paths);
        if (target === null) return;
        if (target.kind === "mixed") setNotice(tr("一次拖一个文件夹，或者只拖音频文件"));
        else
          openTool({
            kind: "add",
            nonce: Date.now(),
            scan: target.kind === "folder" ? { paths: [], folder: target.path, nonce: Date.now() } : { paths: target.paths, nonce: Date.now() },
          });
      }
    });
    return () => {
      alive = false;
      void off.then((f) => f());
    };
  }, [openTool]);

  // 字体探测很贵（本机 401 个名字冷着跑 1.8 秒），空闲时先备好，
  // 免得用户点开「显示」面板或设置页时卡在那里。结果会存进 localStorage。
  useEffect(warmFontOptions, []);

  const onError = useCallback((message: string) => setNotice(message), []);

  // 没人 catch 的 Promise 失败。没有这一条的话它们只进控制台——
  // 而这是个桌面程序，用户看不到控制台，表现就是「点了没反应」。
  useEffect(() => {
    const onRejection = (event: PromiseRejectionEvent) => {
      console.error(tr("没人处理的 Promise 失败"), event.reason);
      setNotice(messageOf(event.reason));
    };
    window.addEventListener("unhandledrejection", onRejection);
    return () => window.removeEventListener("unhandledrejection", onRejection);
  }, []);
  const playbackRef = useRef(playback);
  playbackRef.current = playback;
  const getPlayback = useCallback(() => playbackRef.current, []);
  const [library, actions] = useLibrary(audioReady, onError, getPlayback);
  // 播放队列：按了哪个列表的「播放」就顺着往下放，放完一首自动接下一首
  const queue = usePlayQueue(playback, audioReady, onError);
  // 播放条上显示的是**正在放的**那首，不是曲库里正在看的那首（两者可以不同）
  const playingTrack = usePlayingTrack(playback.songId, library.selected, library.tracks, queue.queue.tracks);
  /** 点播放条左下角：进正在放的那首的全屏歌词。正在看的是别的歌时，先把歌词换成它（只是看，不重新加载音频） */
  const openPlayingStage = useCallback(async () => {
    const playingId = playbackRef.current.songId;
    if (playingId && playingId !== library.selected?.id) {
      const opened = await actions.openTrackById(playingId, { autoPlay: false });
      if (!opened) return;
    }
    openStage();
  }, [actions, library.selected?.id, openStage]);

  /**
   * 「词的去处」里点一首歌：从那个词开始放，人留在当前页面。
   * `fullscreen` 时进全屏歌词，退出后回到当前页面。和词云里的同一套规矩。
   */
  const playLine = useCallback(
    async (songId: string, utteranceId: number, timeSec: number | null, fullscreen: boolean) => {
      const timed = validLyricTime(timeSec);
      const opened = await actions.openTrackById(songId, { scrollTo: utteranceId, seekTo: timed ? timeSec : null, autoPlay: timed });
      if (opened && fullscreen) openStage();
    },
    [actions, openStage],
  );

  // 底部「正在唱」：正在放的这首、唱到的这一句
  const captionActive = library.selected !== null && playback.songId === library.selected.id;
  const captionIndex = useCurrentLine(library.lyrics, playback.positionSec, captionActive);
  const captionLine = captionActive ? library.lyrics[captionIndex] : undefined;


  const initialRequests = useRef<{
    tracks: Promise<Track[]>;
    health: Promise<HealthReport>;
    overview: Promise<Overview>;
  } | null>(null);
  useEffect(() => {
    let live = true;
    const start = (initialRequests.current ??= {
      tracks: api.listTracks(1000),
      health: api.health(),
      overview: api.overview(),
    });
    void start.tracks.then((tracks) => {
      if (!live) return;
      actions.setTracks(tracks);
      setTracksLoaded(true);
    }, () => undefined);
    void start.health.then((report) => { if (live) setHealth(report); }, () => undefined);
    void Promise.all([start.tracks, start.health, start.overview]).then(([, , overview]) => {
      if (!live) return;
      setOverview(overview);
      setStatus({ kind: "ready" });
    }, (err: unknown) => {
      if (live) setStatus({ kind: "error", message: err instanceof Error ? err.message : String(err) });
    });
    return () => { live = false; };
    // actions.setTracks 是 useState 的 setter，引用稳定；只需要跑一次
  }, [actions.setTracks]);

  const [palette, setPalette] = useState<PaletteMode | null>(null);
  // 命令面板跳到资料库时要看的人。页面消费掉后清空。
  const [focusPersonId, setFocusPersonId] = useState<number | null>(null);
  const consumeFocus = useCallback(() => setFocusPersonId(null), []);

  useHotkeys({
    onQuickSearch: () => setPalette("search"),
    onCommandPalette: () => setPalette("command"),
    audioReady,
    positionSec: playback.positionSec,
    volume: playback.volume,
    songId: playback.songId,
    loopRegion: playback.loopRegion,
  });

  const goLibrary = useCallback(() => setRoute("library"), []);
  // 分析页点「检索」：带着词跳到检索页，检索页用掉后清空
  const [kwicRequest, setKwicRequest] = useState<KwicRequest | null>(null);
  const searchWord = useCallback((lemma: string, jump?: WordJump) => {
    // 词云里合并了几种写法（想い出・思い出）时每种都查，和词云弹出的歌一致
    const keyword = jump && jump.variants.length > 1 ? jump.variants.join(" ") : lemma;
    setKwicRequest(jump ? { keyword, field: "lemma", nonce: Date.now(), jump } : { keyword, field: "lemma", nonce: Date.now() });
    setRoute("kwic");
  }, []);
  // N-gram 点「检索」：整个词组当一个多词表达（A+B+C）查
  const searchPhrase = useCallback((keyword: string, field: MatchField) => {
    setKwicRequest({ keyword, field, nonce: Date.now() });
    setRoute("kwic");
  }, []);
  // 分析页「活用形」点例词：按词元查，只看这种活用形
  const searchInflected = useCallback((keyword: string, cform: string) => {
    setKwicRequest({ keyword, field: "lemma", nonce: Date.now(), cform });
    setRoute("kwic");
  }, []);
  const consumeKwicRequest = useCallback(() => setKwicRequest(null), []);

  /** 「看例句和释义」：去资料库打开这个词（释义 + 例句 + 制卡都在那里） */
  const [examplesWanted, setExamplesWanted] = useState<{ lemma: string; jump: WordJump } | null>(null);
  const consumeExamples = useCallback(() => setExamplesWanted(null), []);
  const tracks = library.tracks;
  const wall = useCoverWall(tracksLoaded ? tracks : null, health?.dbPath ?? "", settings.coverWall);
  const hasCovers = wall.images.length > 0;
  useEffect(() => {
    if (!splash || !ready || !wall.prepared) return;
    const timer = window.setTimeout(() => setSplash(false), hasCovers ? 420 : 0);
    return () => window.clearTimeout(timer);
  }, [splash, ready, wall.prepared, hasCovers]);
  const coverOf = useCallback((songId: string) => tracks.find((t) => t.id === songId)?.coverPath ?? "", [tracks]);
  const playingNow = playback.songId !== null ? { songId: playback.songId, utteranceId: captionLine?.utteranceId ?? -1 } : null;
  const playingKey = playingNow ? `${playingNow.songId}|${playingNow.utteranceId}` : "";
  /** 各页面右边「词的去处」要接的线，和词云里的一样 */
  const wordLinks = useMemo<WordPanelLinks>(
    () => ({
      playing: playingNow,
      coverOf,
      onPlayLine: (songId, utteranceId, timeSec, fullscreen) => void playLine(songId, utteranceId, timeSec, fullscreen),
      onSearchWord: (lemma, jump) => searchWord(lemma, jump),
      onShowExamples: (lemma, jump) => {
        setExamplesWanted({ lemma, jump });
        setRoute("library");
      },
      onError,
    }),
    // playingNow 每次渲染都是新对象，按 key 比
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [playingKey, coverOf, playLine, searchWord, onError],
  );
  // 维护操作改了库之后要刷新总览，否则数字还是旧的；歌手列表也可能变了
  // **读不出来要说。** 这两条原来是 `.catch(() => undefined)`：库出问题时
  // 界面就显示「0 首歌」，一个字的报错都没有，用户只会以为数据丢了。
  const refreshOverview = useCallback(() => {
    invalidatePerformers();
    api
      .overview()
      .then(setOverview)
      .catch((err: unknown) => setNotice(tr("读不出语料总览：{err}", { err: messageOf(err) })));
  }, []);

  // 导入之后曲库和语料统计都变了，两个都得重拉。
  // 版本号是给「自己拉数据、而且导入时可能正开着」的页面看的：以前导入只发生在导入页，
  // 别的页面切过去时自然会重新拉；现在启动横幅上就能导，人多半还停在首页。
  const [libraryVersion, setLibraryVersion] = useState(0);
  const homeData = useHomeData(route === "home", ready, playback.songId, libraryVersion, onError);
  const onImported = useCallback(() => {
    api
      .listTracks()
      .then(actions.setTracks)
      .catch((err: unknown) => setNotice(tr("读不出曲库：{err}", { err: messageOf(err) })));
    refreshOverview();
    setLibraryVersion((v) => v + 1);
  }, [actions, refreshOverview]);

  // 导入时勾了「补歌词」，歌词是后台一首首补上的：补到一首就重拉当前这首的歌词，整批完了再刷新统计。
  // 不然刚导入、正开着的那首会一直显示「还没有歌词」
  const lyricsSync = useRef({ reload: actions.reloadLyrics, onImported, done: 0 });
  lyricsSync.current.reload = actions.reloadLyrics;
  lyricsSync.current.onImported = onImported;
  useEffect(() => {
    const off = listen<LyricsUpgradeProgress>("lyrics-upgrade://progress", ({ payload }) => {
      const sync = lyricsSync.current;
      if (payload.done > sync.done || !payload.running) void sync.reload();
      sync.done = payload.running ? payload.done : 0;
      if (!payload.running && payload.total > 0) sync.onImported();
    });
    return () => void off.then((stop) => stop());
  }, []);

  // 面板里选中一条结果 → 跳到对应的地方。
  // 每种结果的落点不同，这个映射就是「搜索不是死胡同」的具体实现。
  const onPickHit = useCallback(
    async (hit: QuickHit) => {
      switch (hit.kind) {
        case "track":
          setRoute("library");
          await actions.openTrackById(hit.songId, { autoPlay: false });
          break;
        case "lyric":
          setRoute("library");
          await actions.openTrackById(hit.songId, {
            scrollTo: hit.utteranceId,
            seekTo: hit.timeSec,
            autoPlay: false,
          });
          break;
        case "word":
          await actions.openWord(hit.lemma);
          setRoute("library");
          break;
        case "person":
          setFocusPersonId(hit.personId);
          setRoute("library");
          break;
        case "album":
          // 资料库收到后打开这张专辑（对得上演唱者就是他的档案、定位到这一张）
          await actions.setAlbumFilter({ albumId: hit.albumId, title: hit.title });
          setRoute("library");
          break;
      }
    },
    [actions],
  );

  const paletteCommands = useMemo<PaletteCommand[]>(
    () => [
      {
        id: "play",
        label: playback.playState === "playing" ? tr("暂停") : tr("播放"),
        hint: "Space",
        ...(audioReady ? {} : { disabled: tr("没有音频设备") }),
        run: () => void api.audioToggle(),
      },
      {
        id: "loop-off",
        label: tr("取消单句循环"),
        hint: "Ctrl+L",
        ...(playback.loopRegion ? {} : { disabled: tr("当前没有循环") }),
        run: () => void api.audioSetLoop(),
      },
      { id: "fullscreen", label: tr("全屏 / 退出全屏"), hint: "F11", run: () => toggleFullscreen() },
      { id: "go-home", label: tr("打开 首页"), hint: tr("继续听 · 今日 · 语料库"), run: () => setRoute("home") },
      { id: "go-kwic", label: tr("打开 检索"), hint: "KWIC", run: () => setRoute("kwic") },
      { id: "go-library", label: tr("打开 曲库"), hint: tr("音乐人 · 专辑 · 歌曲"), run: () => setRoute("library") },
      { id: "go-analytics", label: tr("打开 分析"), run: () => setRoute("analytics") },
      { id: "add-music", label: tr("添加音乐"), hint: tr("选文件夹或几首歌"), run: () => openTool({ kind: "add", nonce: Date.now() }) },
      { id: "go-sources", label: tr("打开 曲库 › 来源"), hint: tr("来源文件夹 · 已移出的歌"), run: () => openTool({ kind: "sources", nonce: Date.now() }) },
      { id: "go-tidy", label: tr("打开 曲库 › 整理"), hint: tr("识别 · 封面 · 歌词 · 时长"), run: () => openTool({ kind: "tidy", nonce: Date.now() }) },
      { id: "go-anki", label: tr("打开 Anki"), hint: tr("用语料例句做卡片"), run: () => setRoute("anki") },
      { id: "go-settings", label: tr("打开 设置"), hint: tr("外观 · 歌词 · 查词 · 制卡"), run: () => setRoute("settings") },
      {
        id: "search",
        label: tr("全局搜索…"),
        hint: "Ctrl/Cmd+K",
        run: () => setPalette("search"),
      },
      {
        id: "backfill",
        label: tr("回填时长"),
        hint: tr("补上缺的歌曲时长"),
        run: async () => {
          const report = await api.backfillDurations();
          setNotice(
            tr("扫描 {scanned} 首：写入 {written}", { scanned: report.scanned, written: report.written }) +
              (report.failed ? tr("，失败 {failed}", { failed: report.failed }) : ""),
          );
          refreshOverview();
        },
      },
    ],
    [playback.playState, playback.loopRegion, audioReady, refreshOverview, openTool],
  );

  if (status.kind === "error") {
    return (
      <div className="center">
        <StartupError message={status.message} />
      </div>
    );
  }

  const current = [...ROUTES, SETTINGS_ROUTE].find((r) => r.key === route) ?? { key: route, label: "", hint: "" };

  const startupVisible = splash && route === "home";
  const shell = ready && (
    <div className={`app ${dropping ? "dropping" : ""}`} data-route={route} data-track-count={overview?.tracks ?? 0} data-library-path={health?.dbPath ?? ""} inert={startupVisible}>
      <aside className={`sidebar ${navOpen ? "" : "collapsed"}`}>
        <div className="sidebar-head">
          <button
            className="icon-btn nav-toggle"
            onClick={() => setNavOpen((v) => !v)}
            title={navOpen ? tr("收起导航") : tr("展开导航")}
          >
            <NavIcon name="menu" />
          </button>
          <span className="brand-text">JPOP Corpus</span>
        </div>

        <nav className="nav">
          {ROUTES.map((r) => (
            <button
              key={r.key}
              className={route === r.key ? "on" : ""}
              onClick={() => setRoute(r.key)}
              title={`${r.label} · ${r.hint}`}
            >
              <NavIcon name={r.key} />
              <span className="nav-label">{r.label}</span>
            </button>
          ))}
        </nav>

        <div className="sidebar-foot">
          <CorpusStatus
            version={libraryVersion}
            newSongs={newAudio === null ? 0 : newItems(newAudio.scan).length}
            onNewSongs={() => {
              const paths = newAudio === null ? [] : newItems(newAudio.scan).map((item) => item.path);
              setNewAudio(null);
              openTool({ kind: "add", nonce: Date.now(), scan: { paths, nonce: Date.now() } });
            }}
            onSources={() => openTool({ kind: "sources", nonce: Date.now() })}
            onCorpusSettings={() => {
              openSettingsSection("corpus");
              setRoute("settings");
            }}
          />
          <button className="nav-search" onClick={() => setPalette("search")} title={tr("搜索全库 (Ctrl K)")}>
            <NavIcon name="search" />
            <span className="nav-label">{tr("搜索全库")}</span>
            <kbd>Ctrl K</kbd>
          </button>
          <nav className="nav">
            <button
              className={route === "settings" ? "on" : ""}
              onClick={() => setRoute("settings")}
              title={`${SETTINGS_ROUTE.label} · ${SETTINGS_ROUTE.hint}`}
            >
              <NavIcon name="settings" />
              <span className="nav-label">{SETTINGS_ROUTE.label}</span>
            </button>
          </nav>
        </div>
      </aside>

      <main className="main">
        <header className="cmdbar">
          <div className="page-head">
            <h1>{current.label}</h1>
            <span className="muted small">{current.hint}</span>
          </div>
          {overview && (
            <div className="stats">
              <Stat label={tr("曲目")} value={overview.tracks} />
              <Stat label={tr("歌词行")} value={overview.lyricLines} />
              <Stat label={tr("词汇")} value={overview.vocabulary} />
            </div>
          )}
          {/* 曲库的两个管理视图和「添加音乐」一起放在页头（原来在左栏底下，占掉列表一大块）。
              每页最多一个主按钮，固定在页头右侧。空曲库不显示：那时整页就是「添加音乐」 */}
          {route === "library" && (overview?.tracks ?? 0) > 0 && (
            <span className="cmdbar-tools">
              <button className="ghost" data-tool="sources" onClick={() => openTool({ kind: "sources", nonce: Date.now() })} title={tr("来源：曲库从哪些文件夹读歌")}>
                <Icon name="folder" />
                <span>{tr("来源")}</span>
              </button>
              <button className="ghost" data-tool="tidy" onClick={() => openTool({ kind: "tidy", nonce: Date.now() })} title={tr("整理：识别、封面、歌词、时长")}>
                <Icon name="broom" />
                <span>{tr("整理")}</span>
              </button>
            </span>
          )}
          {route === "library" && (overview?.tracks ?? 0) > 0 && (
            <span className="cmdbar-primary">
              <CommandButton icon="add" label={tr("添加音乐")} primary onClick={() => openTool({ kind: "add", nonce: Date.now() })} />
            </span>
          )}
        </header>

        {health && !health.audioReady && (
          <div className="banner">{tr("没有可用的音频输出设备，播放已禁用；歌词与语料浏览不受影响。")}</div>
        )}
        {/* 没有词典是唯一一条「能当场解决」的报错：横幅上直接给下载按钮，别让用户去设置里找 */}
        {notice && notice.includes(NO_DICTIONARY) && (
          <SudachiBanner
            message={notice}
            onDone={() => {
              setNotice(null);
              void api.health().then(setHealth).catch(() => undefined);
            }}
            onDismiss={() => setNotice(null)}
          />
        )}
        {notice && !notice.includes(NO_DICTIONARY) && (
          <div className="banner error" role="alert"><Icon name="info" /><span>{notice}</span><button className="icon-btn banner-close" onClick={() => setNotice(null)} aria-label={tr("关闭")}><Icon name="close" /></button></div>
        )}
        <div className="body">
        <HomePage
          actions={actions}
          onNavigate={setRoute}
          onPickHit={onPickHit}
          active={route === "home"}
          data={homeData}
          onAddMusic={overview && overview.tracks === 0 ? () => openTool({ kind: "add", nonce: Date.now() }) : undefined}
        />
        {route === "kwic" && (
          <KwicPage
            actions={actions}
            playback={playback}
            onNavigate={goLibrary}
            onError={onError}
            request={kwicRequest}
            onRequestConsumed={consumeKwicRequest}
          />
        )}
        {route === "library" && (
          <LibraryPage
            library={library}
            actions={actions}
            playback={playback}
            audioReady={audioReady}
            onAudioError={onError}
            onLibraryChanged={refreshOverview}
            libraryVersion={libraryVersion}
            focusPersonId={focusPersonId}
            onFocusConsumed={consumeFocus}
            onSearchWord={searchWord}
            cloudWanted={cloudWanted}
            onCloudConsumed={consumeCloud}
            stageWanted={stageWanted}
            onStageConsumed={consumeStage}
            onStageClosed={onStageClosed}
            songWanted={songWanted}
            onSongConsumed={consumeSong}
            examplesWanted={examplesWanted}
            onExamplesConsumed={consumeExamples}
            onLibraryReload={onImported}
            toolWanted={libraryTool}
            onToolConsumed={consumeLibraryTool}
            onPlayList={queue.playList}
          />
        )}
        {route === "anki" && <AnkiPage onError={onError} />}
        {route === "settings" && (
          <SettingsPage health={health} onError={onError} onChanged={refreshOverview} />
        )}
        {route === "dict" && (
          <DictionaryPage
            onError={onError}
            wordLinks={wordLinks}
            onOpenSettings={() => {
              openSettingsSection("dict");
              setRoute("settings");
            }}
          />
        )}
        {route === "analytics" && (
          <AnalyticsPage
            key={libraryVersion}
            overview={overview}
            actions={actions}
            onNavigate={goLibrary}
            wordLinks={wordLinks}
            onSearchPhrase={searchPhrase}
            onSearchInflected={searchInflected}
            onOpenCloud={openCloud}
            onError={onError}
          />
        )}
        </div>
        {route !== "library" && library.selected !== null && captionLine !== undefined && (
          <NowCaption
            track={library.selected}
            line={captionLine}
            onReveal={() => {
              setSongWanted(true);
              setRoute("library");
            }}
            onFullscreen={openStage}
          />
        )}
      </main>

      {pickLanguage && <LanguagePicker onDone={() => setPickLanguage(false)} />}

      {updateOffer !== null && !pickLanguage && (
        <UpdateDialog
          current={updateOffer.current}
          release={updateOffer.release}
          offerSkip
          onClose={() => setUpdateOffer(null)}
        />
      )}

      {palette && (
        <CommandPalette
          mode={palette}
          commands={paletteCommands}
          onClose={() => setPalette(null)}
          onPickHit={onPickHit}
        />
      )}

      <Player
        state={playback}
        title={playingTrack?.title ?? ""}
        artist={playingTrack?.artist ?? ""}
        coverPath={playingTrack?.coverPath}
        disabled={!audioReady}
        showSpectrum={settings.spectrum}
        // 没选中曲目时没有歌词可全屏，卡片就不可点
        onOpenStage={playingTrack !== null || library.selected !== null ? () => void openPlayingStage() : null}
        onPrevious={queue.previous}
        onNext={queue.next}
        upNext={queue.upNext?.title ?? null}
        onError={onError}
      />
    </div>
  );
  return (
    <>
      <StartupBackdrop images={wall.images} opening={splash} visible={route === "home" || !ready} />
      {shell}
      {(route === "home" || !ready) && <StartupSplash fading={!splash} />}
    </>
  );
}

/** 打不开语料库：一句原因，加两条出路。不再叫人去跑脚本（那是开发机上的事，见 README） */
function StartupError({ message }: { message: string }) {
  const [report, setReport] = useState<string | null>(null);
  const [note, setNote] = useState("");
  const showReport = async () => {
    try {
      setReport(await api.diagnosticsReport());
    } catch (err) {
      setNote(messageOf(err));
    }
  };
  const pickLibrary = async () => {
    try {
      const picked = await openDialog({ directory: true, title: tr("选择语料库目录") });
      if (typeof picked !== "string") return;
      setNote(tr("{rootNote}，重启后生效。", { rootNote: await api.setLibraryRoot(picked) }));
    } catch (err) {
      setNote(messageOf(err));
    }
  };
  return (
    <div className="error-box">
      <h2>{tr("打不开语料库")}</h2>
      <p>{message}</p>
      <div className="toolbar">
        <CommandButton icon="report" label={tr("打开诊断")} onClick={() => void showReport()} />
        <CommandButton icon="folder" label={tr("换一个库…")} onClick={() => void pickLibrary()} />
      </div>
      {note !== "" && <p className="muted small">{note}</p>}
      {report !== null && <pre className="diagnostics-text">{report}</pre>}
    </div>
  );
}

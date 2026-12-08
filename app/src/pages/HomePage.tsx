import { useDismiss } from "../dismiss";
import { Icon } from "../components/Icon";
/**
 * 首页 = 打开就能接着干的地方。
 *
 * 版面照一张参考图定的（2026-10-15）：顶上一条全库搜索；左边一大块「继续听」，
 * 下面一排最近播放；右边一列「今日」「语料库」「最近添加」。
 *
 * 这一页是「区块不是方框」的例外：几块面板用半透明填充压在云母上，
 * 没有描边——左右两栏需要靠面板分出层次，平铺在页底色上会糊成一片。
 *
 * **每一块都要能点进去**：点曲目进曲库、点搜索结果去对应的地方。
 * 点不动、也不回答「我该干什么 / 我进步了没有」的东西不放。
 */

import { useCallback, useEffect, useRef, useState } from "react";

import {
  api,
  formatDuration,
  formatLongDuration,
  type AddedTrack,
  type ContinueTrack,
  type HomeSummary,
  type PlayedTrack,
  type QuickHit,
} from "../api";
import { useCoverColor } from "../coverColor";
import { Cover } from "../components/Cover";
import { LoadError } from "../components/LoadError";
import { hitHint, hitKey, hitLabel, KIND_LABELS, useQuickSearch } from "../components/CommandPalette";
import { formatRelative } from "../relativeTime";
import { useAppSettings } from "../settings";
import type { LibraryActions } from "../useLibrary";
import { tr } from "../i18n";
import { CommandButton } from "../components/CommandButton";

interface Props {
  actions: LibraryActions;
  onNavigate: (route: "library" | "kwic" | "analytics") => void;
  /** 选中一条搜索结果。和 Ctrl K 面板走同一个落点映射（在 App 里） */
  onPickHit: (hit: QuickHit) => void | Promise<void>;
  active: boolean;
  data: ReturnType<typeof useHomeData>;
  /** 曲库是空的时候才给：「继续听」那一块换成「添加音乐」 */
  onAddMusic?: (() => void) | undefined;
}

export function useHomeData(active: boolean, ready: boolean, playbackSongId: string, libraryVersion: number, onError: (message: string) => void) {
  const [home, setHome] = useState<HomeSummary | null>(null);
  /** 今天制了几张卡。没装 Anki 是 null，那一句就不显示 */
  const [cardsToday, setCardsToday] = useState<number | null>(null);
  /** 首次读取失败：页面上直接说，不再停在「加载中」 */
  const [loadError, setLoadError] = useState<string | null>(null);
  const pending = useRef<{ playbackSongId: string; libraryVersion: number } | null>(null);

  const load = useCallback(() => {
    if (pending.current?.playbackSongId === playbackSongId && pending.current.libraryVersion === libraryVersion) return;
    const request = { playbackSongId, libraryVersion };
    pending.current = request;
    api
      .homeSummary()
      .then((summary) => {
        if (pending.current !== request) return;
        setHome(summary);
        setLoadError(null);
      })
      .catch((e) => {
        if (pending.current !== request) return;
        const message = String(e?.message ?? e);
        setLoadError(message);
        onError(message);
      })
      .finally(() => {
        if (pending.current === request) pending.current = null;
      });
  }, [onError, playbackSongId, libraryVersion]);

  useEffect(() => {
    if (active) load();
  }, [active, load]);

  const hasSummary = home !== null;
  useEffect(() => {
    if (!ready || !active || !hasSummary) return;
    let live = true;
    // 读 Anki 要复制一份 collection，慢的时候别拖着首页；读不到就当没有
    api
      .ankiNotesToday()
      .then((count) => { if (live) setCardsToday(count); })
      .catch(() => { if (live) setCardsToday(null); });
    return () => { live = false; };
  }, [ready, active, hasSummary]);

  return { home, cardsToday, loadError, load };
}

export function HomePage({ actions, onNavigate, onPickHit, active, data, onAddMusic }: Props) {
  const { home, cardsToday, loadError, load } = data;
  const open = useCallback(
    async (songId: string) => {
      onNavigate("library");
      await actions.openTrackById(songId, { autoPlay: false });
    },
    [actions, onNavigate],
  );

  /** 留在首页接着放：底下的播放条会动起来，不必跳走 */
  const resume = useCallback(
    async (songId: string, fromSec: number) => {
      await actions.openTrackById(songId, { seekTo: fromSec, autoPlay: true });
    },
    [actions],
  );

  if (!home) {
    if (!active) return null;
    if (loadError !== null) return <LoadError message={loadError} onRetry={load} />;
    return <div className="page muted pad" role="status">{tr("加载中…")}</div>;
  }

  return (
    <div className="page home" hidden={!active}>
      {active && <HomeSearch onPickHit={onPickHit} />}

      <div className="home-grid">
        <section className="home-panel home-main">
          <h2 className="home-panel-title">{tr("继续听")}</h2>
          {onAddMusic ? (
            <div className="home-add">
              <CommandButton icon="add" label={tr("添加音乐")} primary onClick={onAddMusic} />
            </div>
          ) : home.continueTrack === null ? (
            <p className="section-empty">{tr("还没有收听记录。去曲库挑一首，听满 5 秒就会出现在这里。")}</p>
          ) : (
            <ContinueHero
              track={home.continueTrack}
              onResume={(from) => void resume(home.continueTrack!.songId, from)}
              onOpen={() => void open(home.continueTrack!.songId)}
            />
          )}
          {home.recentlyPlayed.length > 1 && (
            <div className="home-recent">
              {home.recentlyPlayed.slice(1, 9).map((t) => (
                <RecentTile key={t.songId} track={t} onClick={() => void open(t.songId)} />
              ))}
            </div>
          )}
        </section>

        <div className="home-side">
          <TodayPanel home={home} cardsToday={cardsToday} />
          <CorpusPanel home={home} onMore={() => onNavigate("analytics")} />
          <AddedPanel tracks={home.recentlyAdded} onOpen={(id) => void open(id)} />
        </div>
      </div>
    </div>
  );
}

/** 顶上那条搜索栏。和 Ctrl K 共用一套查询与落点，结果就在栏下面展开 */
function HomeSearch({ onPickHit }: { onPickHit: (hit: QuickHit) => void | Promise<void> }) {
  const [text, setText] = useState("");
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(0);
  const query = text.trim();
  const { hits, busy } = useQuickSearch(query);
  const boxRef = useRef<HTMLDivElement>(null);

  useEffect(() => setActive(0), [hits]);

  // 点到外面、Tab 走开、按 Esc 都收起（Esc 之后焦点留在框里，接着打字又会展开）
  useDismiss(boxRef, open, () => setOpen(false));

  const pick = (index: number) => {
    const hit = hits[index];
    if (!hit) return;
    setOpen(false);
    setText("");
    void onPickHit(hit);
  };

  const onKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      setActive((i) => (hits.length === 0 ? 0 : (i + 1) % hits.length));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setActive((i) => (hits.length === 0 ? 0 : (i - 1 + hits.length) % hits.length));
    } else if (e.key === "Enter") {
      e.preventDefault();
      pick(active);
    }
  };

  const showList = open && query.length > 0;

  return (
    <div className="home-search" ref={boxRef}>
      <Icon name="search" className="home-search-icon" />
      <input
        type="search"
        value={text}
        placeholder={tr("搜歌名、歌手、专辑、歌词、词")}
        onChange={(e) => {
          setText(e.target.value);
          setOpen(true);
        }}
        onFocus={() => setOpen(true)}
        onKeyDown={onKeyDown}
        aria-label={tr("搜索全库")}
        role="combobox"
        aria-expanded={showList}
        aria-controls="home-search-list"
        aria-autocomplete="list"
        aria-activedescendant={showList && hits[active] ? `home-hit-${active}` : undefined}
      />
      <kbd>Ctrl K</kbd>
      {showList && (
        <div className="home-search-list palette-list" role="listbox" id="home-search-list" aria-label={tr("搜索全库")}>
          {hits.map((hit, i) => (
            <button
              key={hitKey(hit)}
              id={`home-hit-${i}`}
              role="option"
              aria-selected={i === active}
              // ↑↓ 和 Enter 在输入框上选，结果行不再各占一个 Tab 位
              tabIndex={-1}
              className="palette-row"
              data-active={i === active}
              onMouseEnter={() => setActive(i)}
              onClick={() => pick(i)}
            >
              <span className="palette-kind">{KIND_LABELS[hit.kind]}</span>
              <span className="palette-label">{hitLabel(hit)}</span>
              <span className="palette-hint">{hitHint(hit)}</span>
            </button>
          ))}
          {!busy && hits.length === 0 && <p className="muted pad">{tr("没有结果")}</p>}
        </div>
      )}
    </div>
  );
}

/** 「继续听」那一大块。底色取自封面，和全屏歌词同一套取色 */
function ContinueHero({
  track,
  onResume,
  onOpen,
}: {
  track: ContinueTrack;
  onResume: (fromSec: number) => void;
  onOpen: () => void;
}) {
  const color = useCoverColor(track.coverPath);
  const duration = track.durationSec ?? 0;
  // 听完了（或者停在最后几秒）就从头放，不然从停下的地方接着放
  const finished = track.completed || (duration > 0 && duration - track.positionSec < 3);
  const from = finished ? 0 : track.positionSec;
  const pct = duration > 0 ? Math.min(100, (track.positionSec / duration) * 100) : 0;

  return (
    <div className="home-hero" style={color ? { background: color } : undefined}>
      <button className="home-hero-cover" onClick={onOpen} title={tr("在曲库里打开")}>
        <Cover path={track.coverPath} size={168} rounded={10} />
      </button>
      <div className="home-hero-body">
        <span className="home-hero-meta">{tr("{lastPlayed} · 听过 {playCount} 次", { lastPlayed: formatRelative(track.lastPlayed), playCount: track.playCount })}</span>
        <button className="home-hero-title" onClick={onOpen}>
          {track.title}
        </button>
        <span className="home-hero-artist">{track.artist}</span>
        {track.stoppedLine !== "" && (
          <span className="home-hero-line" title={tr("上次停在这一行")}>
            「{track.stoppedLine}」
          </span>
        )}
        <div className="home-hero-progress">
          <div className="home-hero-bar">
            <div style={{ width: `${finished ? 100 : pct}%` }} />
          </div>
          <span>
            {finished ? tr("听完了") : `${formatDuration(track.positionSec)} / ${formatDuration(track.durationSec)}`}
          </span>
        </div>
        <div className="home-hero-actions">
          <button className="primary" onClick={() => onResume(from)}>
            <Icon name="play" /> {finished ? tr("再听一遍") : tr("从 {from} 继续", { from: formatDuration(from) })}
          </button>
          <button className="home-hero-secondary" onClick={onOpen}>{tr("看歌词")}</button>
        </div>
      </div>
    </div>
  );
}

/** 最近播放的一格，右上角标上次停在哪 */
function RecentTile({ track, onClick }: { track: PlayedTrack; onClick: () => void }) {
  const duration = track.durationSec ?? 0;
  const done = track.lastCompleted || (duration > 0 && duration - track.lastPositionSec < 3);
  const badge = done ? tr("听完") : duration > 0 ? `${Math.round((track.lastPositionSec / duration) * 100)}%` : "";
  return (
    <button className="tile" onClick={onClick} title={`${track.title} · ${track.artist}`}>
      <span className="home-tile-cover">
        <Cover path={track.coverPath} size={120} rounded={8} />
        {badge !== "" && <span className="home-badge">{badge}</span>}
      </span>
      <span className="tile-title">{track.title}</span>
      <span className="tile-sub">{formatRelative(track.lastPlayed)}</span>
    </button>
  );
}

function TodayPanel({ home, cardsToday }: { home: HomeSummary; cardsToday: number | null }) {
  const { dailyGoalMinutes } = useAppSettings();
  const { today } = home;
  const minutes = Math.floor(today.listenedSec / 60);
  const ratio = Math.min(1, minutes / dailyGoalMinutes);
  const extras = [
    cardsToday !== null ? tr("今天制卡 {cardsToday} 张", { cardsToday }) : "",
    today.streakDays > 0 ? tr("连续 {streakDays} 天", { streakDays: today.streakDays }) : "",
  ].filter((s) => s !== "");

  return (
    <section className="home-panel">
      <h2 className="home-panel-title">{tr("今日")}</h2>
      <div className="home-today">
        <Ring ratio={ratio} label={`${Math.round(ratio * 100)}%`} />
        <div className="home-today-text">
          <div className="home-today-big">
            {minutes} <span>{tr("/ {dailyGoalMinutes} 分钟", { dailyGoalMinutes })}</span>
          </div>
          <div className="muted small">
            {today.songs === 0 ? tr("今天还没听") : tr("{songs} 首 · 听到 {linesHeard} 行歌词", { songs: today.songs, linesHeard: today.linesHeard.toLocaleString() })}
          </div>
        </div>
      </div>
      {extras.length > 0 && <p className="home-today-extra">{extras.join(" · ")}</p>}
    </section>
  );
}

/** 进度环。SVG 画，不引图表库 */
function Ring({ ratio, label }: { ratio: number; label: string }) {
  const r = 22;
  const c = 2 * Math.PI * r;
  return (
    <svg className="home-ring" viewBox="0 0 56 56" width="56" height="56" role="img" aria-label={tr("完成 {label}", { label })}>
      <circle cx="28" cy="28" r={r} className="home-ring-track" />
      {/* 0 的时候不画：圆头线帽会留下一个点，像是有进度 */}
      {ratio > 0 && (
        <circle
          cx="28"
          cy="28"
          r={r}
          className="home-ring-fill"
          strokeDasharray={`${c * ratio} ${c}`}
          transform="rotate(-90 28 28)"
        />
      )}
      <text x="28" y="32" textAnchor="middle">
        {label}
      </text>
    </svg>
  );
}

function CorpusPanel({ home, onMore }: { home: HomeSummary; onMore: () => void }) {
  const { overview, reach } = home;
  const reachPct = reach.totalLemmas > 0 ? Math.round((reach.heardLemmas / reach.totalLemmas) * 100) : 0;
  const rows: [string, string, string?][] = [
    [tr("曲目"), tr("{tracks} 首 · {totalDurationSec}", { tracks: overview.tracks, totalDurationSec: formatLongDuration(overview.totalDurationSec) })],
    [tr("歌词"), tr("{lyricLines} 行 · {vocabulary} 个词", { lyricLines: overview.lyricLines.toLocaleString(), vocabulary: overview.vocabulary.toLocaleString() })],
    [tr("歌手 / 专辑"), tr("{people} 人 · {albums} 张", { people: overview.people, albums: overview.albums })],
    [tr("你听过"), tr("{heardSongs} 首", { heardSongs: reach.heardSongs }), tr("听满 30 秒才算")],
    [
      tr("碰到过的词"),
      `${reachPct}%`,
      tr("听过的歌里出现过 {heardLemmas} 个实词（名词、动词、形容词、副词），全库 {totalLemmas} 个", { heardLemmas: reach.heardLemmas.toLocaleString(), totalLemmas: reach.totalLemmas.toLocaleString() }),
    ],
  ];
  return (
    <section className="home-panel">
      <header className="home-panel-head">
        <h2 className="home-panel-title">{tr("语料库")}</h2>
        <button className="link-btn" onClick={onMore}>{tr("完整分析 →")}</button>
      </header>
      <dl className="home-stats">
        {rows.map(([k, v, tip]) => (
          <div key={k} title={tip}>
            <dt>{k}</dt>
            <dd>{v}</dd>
          </div>
        ))}
      </dl>
    </section>
  );
}

function AddedPanel({ tracks, onOpen }: { tracks: AddedTrack[]; onOpen: (songId: string) => void }) {
  if (tracks.length === 0) return null;
  return (
    <section className="home-panel">
      <h2 className="home-panel-title">{tr("最近添加")}</h2>
      <ul className="home-added">
        {tracks.map((t) => (
          <li key={t.songId}>
            <button onClick={() => onOpen(t.songId)} title={`${t.title} · ${t.artist}`}>
              <Cover path={t.coverPath} size={44} rounded={6} />
              <span className="rank-text">
                <span className="rank-title">{t.title}</span>
                <span className="rank-artist">
                  {t.artist} · {formatRelative(t.addedAt)}
                </span>
              </span>
            </button>
          </li>
        ))}
      </ul>
    </section>
  );
}

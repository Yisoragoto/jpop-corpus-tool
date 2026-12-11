/**
 * 循环区间的调整栏（#64）：时间轴开始晚了、结束早了，循环时听不全，在这里挪一挪。
 *
 * 上方是双手柄剪辑滑轨，可直接拖左右手柄预览并松手提交；
 * 下方起点、终点各有 −0.5 / −0.1 / +0.1 / +0.5 秒，改了马上生效；改起点会从新起点重放。
 * 键盘：`[` `]` 挪起点，Shift+`[` `]` 挪终点，按着 Alt 一下 0.5 秒（见 useHotkeys.ts）。
 * 调过的按行记住，试听和制卡截的那一段也用调过的。
 */

import { useEffect, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";

import { tr } from "../i18n";
import {
  COARSE_STEP_MS,
  FINE_STEP_MS,
  clampTrimEdge,
  extendLineLoop,
  nudgeLineLoop,
  resetLineLoop,
  setLineLoopDelta,
  stopLineLoop,
  trimRailBounds,
  type LoopRegion,
} from "../lineLoop";

interface Props {
  region: LoopRegion;
  /** 这首歌有时间戳的行，按时间顺序：往前 / 往后加一行用 */
  timedIds: readonly number[];
  /** 当前音频总时长（秒），用于限制终点手柄不超过曲尾 */
  durationSec?: number | null | undefined;
  onError: (message: string) => void;
}

interface EdgeDrag {
  regionKey: string;
  edge: "start" | "end";
  originSec: number;
  startClientX: number;
  secondsPerPx: number;
  seconds: number;
}

/** 和 macOS LoopAdjustBar 一致：两个手柄宽 16px，分别贴在区间左右外侧，缩到最窄也不互相挡住 */
const HANDLE_WIDTH = 16;

function regionIdentity(region: LoopRegion): string {
  return `${region.songId}:${region.firstUtteranceId}:${region.lastUtteranceId}:${region.startDeltaMs}:${region.endDeltaMs}`;
}

/** 0:12.3 —— 微调的粒度是 0.1 秒，显示也到 0.1 秒 */
export function formatLoopTime(sec: number): string {
  const tenths = Math.round(Math.max(0, sec) * 10);
  const m = Math.floor(tenths / 600);
  const s = (tenths % 600) / 10;
  return `${m}:${s.toFixed(1).padStart(4, "0")}`;
}

/** +0.3 / −0.2：调过多少。没调过是空 */
function formatDelta(ms: number): string {
  if (ms === 0) return "";
  return `${ms > 0 ? "+" : "−"}${(Math.abs(ms) / 1000).toFixed(1)}`;
}

const STEPS = [-COARSE_STEP_MS, -FINE_STEP_MS, FINE_STEP_MS, COARSE_STEP_MS];

function stepLabel(ms: number): string {
  return `${ms > 0 ? "+" : "−"}${Math.abs(ms) / 1000}`;
}

export function LoopAdjustBar({ region, timedIds, durationSec, onError }: Props) {
  const railRef = useRef<HTMLDivElement | null>(null);
  const [drag, setDrag] = useState<EdgeDrag | null>(null);
  const regionKey = regionIdentity(region);

  useEffect(() => {
    setDrag(null);
  }, [regionKey]);

  const a = timedIds.indexOf(region.firstUtteranceId);
  const b = timedIds.indexOf(region.lastUtteranceId);
  const lines = a >= 0 && b >= 0 ? b - a + 1 : 1;
  const adjusted = region.startDeltaMs !== 0 || region.endDeltaMs !== 0;

  const run = (job: Promise<boolean>) =>
    void job.then((ok) => {
      if (!ok) onError(tr("这一段调不了了，可能歌词刚换过"));
    }, (e: unknown) => onError(String(e)));

  const displayTime = (which: "start" | "end"): number => {
    if (drag && drag.regionKey === regionKey && drag.edge === which) return drag.seconds;
    return which === "start" ? region.startSec : region.endSec;
  };

  const displayDeltaMs = (which: "start" | "end"): number => {
    if (drag && drag.regionKey === regionKey && drag.edge === which) {
      const base = which === "start" ? region.baseStartSec : region.baseEndSec;
      return Math.round((drag.seconds - base) * 1000);
    }
    return which === "start" ? region.startDeltaMs : region.endDeltaMs;
  };

  const { lower, upper, span } = trimRailBounds(region, durationSec);
  const startSec = displayTime("start");
  const endSec = displayTime("end");
  const ratioOf = (sec: number) => Math.min(1, Math.max(0, (sec - lower) / span));
  const startRatio = ratioOf(startSec);
  const endRatio = ratioOf(endSec);

  const onHandlePointerDown = (which: "start" | "end") => (e: PointerEvent<HTMLButtonElement>) => {
    if (e.button !== 0) return;
    const rail = railRef.current;
    if (!rail) return;
    const trackWidth = Math.max(1, rail.getBoundingClientRect().width - 2 * HANDLE_WIDTH);
    const originSec = which === "start" ? region.startSec : region.endSec;
    e.currentTarget.setPointerCapture(e.pointerId);
    setDrag({
      regionKey,
      edge: which,
      originSec,
      startClientX: e.clientX,
      secondsPerPx: span / trackWidth,
      seconds: originSec,
    });
  };

  const onHandlePointerMove = (which: "start" | "end") => (e: PointerEvent<HTMLButtonElement>) => {
    if (!drag || drag.regionKey !== regionKey || drag.edge !== which) return;
    const raw = drag.originSec + (e.clientX - drag.startClientX) * drag.secondsPerPx;
    const clamped = clampTrimEdge(region, which, raw, durationSec);
    if (clamped !== drag.seconds) {
      setDrag({ ...drag, seconds: clamped });
    }
  };

  const finishDrag = (which: "start" | "end", commit: boolean) => {
    if (!drag || drag.regionKey !== regionKey || drag.edge !== which) return;
    const finalSeconds = drag.seconds;
    setDrag(null);
    if (!commit) return;
    const base = which === "start" ? region.baseStartSec : region.baseEndSec;
    const nextDeltaMs = Math.round((finalSeconds - base) * 1000);
    const prevDeltaMs = which === "start" ? region.startDeltaMs : region.endDeltaMs;
    if (nextDeltaMs === prevDeltaMs) return;
    run(
      setLineLoopDelta(
        which === "start" ? { startDeltaMs: nextDeltaMs } : { endDeltaMs: nextDeltaMs },
        region,
      ),
    );
  };

  const onHandleKeyDown = (which: "start" | "end") => (e: KeyboardEvent<HTMLButtonElement>) => {
    if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
    e.preventDefault();
    const step = (e.key === "ArrowLeft" ? -1 : 1) * (e.altKey || e.shiftKey ? COARSE_STEP_MS : FINE_STEP_MS);
    run(nudgeLineLoop(which === "start" ? { startMs: step } : { endMs: step }));
  };

  const edge = (which: "start" | "end") => {
    const sec = displayTime(which);
    const delta = displayDeltaMs(which);
    const keys = which === "start" ? "[ ]" : "Shift+[ ]";
    return (
      <div className="loop-edge" role="group" aria-label={which === "start" ? tr("起点") : tr("终点")}>
        <span className="loop-edge-label">{which === "start" ? tr("起点") : tr("终点")}</span>
        {STEPS.slice(0, 2).map((ms) => (
          <button key={ms} className="loop-step" onClick={() => run(nudgeLineLoop(which === "start" ? { startMs: ms } : { endMs: ms }))}
            title={tr("提前 {sec} 秒（{keys}）", { sec: Math.abs(ms) / 1000, keys })}>
            {stepLabel(ms)}
          </button>
        ))}
        <span className="loop-time">
          {formatLoopTime(sec)}
          {delta !== 0 && <small>{formatDelta(delta)}</small>}
        </span>
        {STEPS.slice(2).map((ms) => (
          <button key={ms} className="loop-step" onClick={() => run(nudgeLineLoop(which === "start" ? { startMs: ms } : { endMs: ms }))}
            title={tr("推后 {sec} 秒（{keys}）", { sec: ms / 1000, keys })}>
            {stepLabel(ms)}
          </button>
        ))}
      </div>
    );
  };

  return (
    <div className="loop-adjust" aria-label={tr("循环区间")}>
      <div className="loop-adjust-top">
        <span className="loop-adjust-title">
          {lines > 1 ? tr("循环 {n} 行", { n: lines }) : tr("循环这一句")}
        </span>
        <span className="loop-adjust-actions">
          <button className="link-btn" disabled={a <= 0} onClick={() => run(extendLineLoop(timedIds, "before"))}>
            {tr("往前加一行")}
          </button>
          <button className="link-btn" disabled={b < 0 || b >= timedIds.length - 1} onClick={() => run(extendLineLoop(timedIds, "after"))}>
            {tr("往后加一行")}
          </button>
          <button className="link-btn" disabled={!adjusted} onClick={() => run(resetLineLoop())} title={tr("回到按时间轴算的起止")}>
            {tr("重置")}
          </button>
          <button className="link-btn" onClick={() => void stopLineLoop()} title="Ctrl+L">
            {tr("取消循环")}
          </button>
        </span>
      </div>

      <div className="loop-trim-rail" ref={railRef}>
        <div className="loop-trim-track">
          <div
            className="loop-trim-fill"
            style={{
              left: `${startRatio * 100}%`,
              width: `${Math.max(0, (endRatio - startRatio) * 100)}%`,
            }}
          />
        </div>
        <button
          type="button"
          className={`loop-trim-handle start ${drag?.edge === "start" ? "dragging" : ""}`}
          role="slider"
          aria-label={tr("拖动调整循环起点")}
          aria-valuemin={lower}
          aria-valuemax={upper}
          aria-valuenow={Number(startSec.toFixed(2))}
          aria-valuetext={formatLoopTime(startSec)}
          title={tr("起点")}
          style={{ left: `calc((100% - ${HANDLE_WIDTH * 2}px) * ${startRatio})` }}
          onPointerDown={onHandlePointerDown("start")}
          onPointerMove={onHandlePointerMove("start")}
          onPointerUp={() => finishDrag("start", true)}
          onPointerCancel={() => finishDrag("start", false)}
          onKeyDown={onHandleKeyDown("start")}
        >
          <span aria-hidden="true">‹</span>
        </button>
        <button
          type="button"
          className={`loop-trim-handle end ${drag?.edge === "end" ? "dragging" : ""}`}
          role="slider"
          aria-label={tr("拖动调整循环终点")}
          aria-valuemin={lower}
          aria-valuemax={upper}
          aria-valuenow={Number(endSec.toFixed(2))}
          aria-valuetext={formatLoopTime(endSec)}
          title={tr("终点")}
          style={{ left: `calc((100% - ${HANDLE_WIDTH * 2}px) * ${endRatio} + ${HANDLE_WIDTH}px)` }}
          onPointerDown={onHandlePointerDown("end")}
          onPointerMove={onHandlePointerMove("end")}
          onPointerUp={() => finishDrag("end", true)}
          onPointerCancel={() => finishDrag("end", false)}
          onKeyDown={onHandleKeyDown("end")}
        >
          <span aria-hidden="true">›</span>
        </button>
      </div>

      <div className="loop-adjust-edges">
        {edge("start")}
        {edge("end")}
      </div>
    </div>
  );
}

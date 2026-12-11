import { describe, expect, it } from "vitest";

import { formatLoopTime } from "./components/LoopAdjustBar";
import { activeLineLoop, clampTrimEdge, loopKeyChange, trimRailBounds, type LoopRegion } from "./lineLoop";

const key = (code: string, shiftKey = false, altKey = false) => ({ code, shiftKey, altKey });

describe("循环快捷键", () => {
  it("[ ] 挪起点，Shift 挪终点，Alt 步长 0.5 秒", () => {
    expect(loopKeyChange(key("BracketLeft"))).toEqual({ startMs: -100 });
    expect(loopKeyChange(key("BracketRight"))).toEqual({ startMs: 100 });
    expect(loopKeyChange(key("BracketLeft", true))).toEqual({ endMs: -100 });
    expect(loopKeyChange(key("BracketRight", true, true))).toEqual({ endMs: 500 });
    expect(loopKeyChange(key("KeyL"))).toBeNull();
  });
});

describe("当前循环", () => {
  const region: LoopRegion = {
    songId: "001", firstUtteranceId: 1, lastUtteranceId: 2, startSec: 10, endSec: 14.2,
    baseStartSec: 10, baseEndSec: 14, startDeltaMs: 0, endDeltaMs: 200, endFromWords: true,
  };

  it("播放器循环的就是这一段才算", () => {
    expect(activeLineLoop(region, { startSec: 10, endSec: 14.2 }, "001")).toBe(region);
    // 被别处取消了、换了一段、换了歌
    expect(activeLineLoop(region, null, "001")).toBeNull();
    expect(activeLineLoop(region, { startSec: 20, endSec: 24 }, "001")).toBeNull();
    expect(activeLineLoop(region, { startSec: 10, endSec: 14.2 }, "002")).toBeNull();
  });

  it("时间显示到 0.1 秒", () => {
    expect(formatLoopTime(0)).toBe("0:00.0");
    expect(formatLoopTime(72.34)).toBe("1:12.3");
    expect(formatLoopTime(59.96)).toBe("1:00.0");
  });

  it("剪辑滑轨窗口与边界约束（±10 秒、0 与时长、最小 0.3 秒）", () => {
    // 起点在 3s，音频总长 20s：下界夹到 0，上界夹到 20
    const nearStart: LoopRegion = {
      ...region,
      startSec: 3, endSec: 12, baseStartSec: 3, baseEndSec: 12, startDeltaMs: 0, endDeltaMs: 0,
    };
    expect(trimRailBounds(nearStart, 20)).toEqual({ lower: 0, upper: 20, span: 20 });
    expect(trimRailBounds(nearStart, 0)).toEqual({ lower: 0, upper: 22, span: 22 });

    // 起点最多提前到 0，最多推后到 endSec - 0.3
    expect(clampTrimEdge(nearStart, "start", -5, 20)).toBe(0);
    expect(clampTrimEdge(nearStart, "start", 15, 20)).toBeCloseTo(11.7, 5);
    // 终点最多提前到 startSec + 0.3，最多推后到 min(baseEnd + 10, duration)
    expect(clampTrimEdge(nearStart, "end", 1, 20)).toBeCloseTo(3.3, 5);
    expect(clampTrimEdge(nearStart, "end", 30, 20)).toBe(20);

    // 基准范围超过 ±10s 的被夹在 ±10s 内
    const mid: LoopRegion = {
      ...region,
      startSec: 50, endSec: 65, baseStartSec: 50, baseEndSec: 65, startDeltaMs: 0, endDeltaMs: 0,
    };
    expect(clampTrimEdge(mid, "start", 20, 200)).toBe(40);
    expect(clampTrimEdge(mid, "start", 64, 200)).toBe(60);
    expect(clampTrimEdge(mid, "end", 51, 200)).toBe(55);
    expect(clampTrimEdge(mid, "end", 90, 200)).toBe(75);
  });
});

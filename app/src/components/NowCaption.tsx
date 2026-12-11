/**
 * 「正在唱」：融入底部播放条左侧的一行字幕，显示正在放的那一句。
 *
 * 人在首页、分析、词典、检索页听歌时，不用切去曲库也看得见唱到哪一句，
 * 最近在「词的去处」里打开的那个词会标亮；点击歌词直接回到曲库并滚到这一句。
 * 资料库自己有歌词栏和词云字幕，那里不显示这一条（App 决定）。
 */

import { useMemo } from "react";

import type { LyricLine } from "../api";
import { useFocusWord } from "../focusWord";
import { tr } from "../i18n";

interface Props {
  line: LyricLine;
  onReveal: () => void;
}

export function NowCaption({ line, onReveal }: Props) {
  const focus = useFocusWord();
  const parts = useMemo(() => {
    if (line.tokens.length === 0 || focus.length === 0) return [{ text: line.text, hit: false }];
    return line.tokens.map((t) => ({ text: t.surface, hit: focus.includes(t.lemma) }));
  }, [line, focus]);
  return (
    <button
      type="button"
      className="player-caption"
      onClick={onReveal}
      title={`${line.text} — ${tr("去曲库，滚到这一句")}`}
      aria-label={tr("正在播放的这一句")}
    >
      <span className="player-caption-text" lang="ja" key={line.utteranceId}>
        {parts.map((p, i) => (p.hit ? <mark key={i}>{p.text}</mark> : <span key={i}>{p.text}</span>))}
      </span>
    </button>
  );
}

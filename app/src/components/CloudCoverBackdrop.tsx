import { useEffect, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { CoverWall, COVER_WALL_BATCH_SIZE, MIN_COVER_WALL_IMAGES } from "./StartupBackdrop";

const DISPLAY_MS = 24000;
const DECODE_TIMEOUT_MS = 1600;

interface Frame {
  paths: string[];
  batch: number;
  images: HTMLImageElement[];
  hasNewImages: boolean;
}

export function CloudCoverBackdrop({ paths, paused }: { paths: string[]; paused: boolean }) {
  const [index, setIndex] = useState(0);
  const [frame, setFrame] = useState<Frame | null>(null);
  const batchCount = Math.ceil(paths.length / COVER_WALL_BATCH_SIZE);
  const batch = index % Math.max(1, batchCount);

  useEffect(() => {
    if (paths.length < MIN_COVER_WALL_IMAGES) return;
    // Interleave the catalogue across batches so every path is shown in a full cycle.
    const images = paths.filter((_, i) => i % batchCount === batch).map((path) => {
      const image = new Image();
      image.src = convertFileSrc(path);
      return image;
    });
    const decoded = new Set<HTMLImageElement>();
    let pending = images.length;
    let active = true;
    let timedOut = false;
    const publish = () => {
      if (!active) return;
      const ready = images.filter((image) => decoded.has(image));
      const freshUrls = new Set(ready.map(({ src }) => src));
      setFrame((previous) => {
        const old = previous?.paths === paths ? previous.images : [];
        const keep = old.filter(({ src }) => !freshUrls.has(src));
        return {
          paths,
          batch,
          images: [...ready, ...keep.slice(0, Math.max(0, MIN_COVER_WALL_IMAGES - ready.length))],
          hasNewImages: ready.length > 0,
        };
      });
    };
    const timeout = window.setTimeout(() => {
      timedOut = true;
      publish();
    }, DECODE_TIMEOUT_MS);
    for (const image of images) {
      void image.decode().then(() => decoded.add(image), () => undefined).finally(() => {
        if (--pending === 0) window.clearTimeout(timeout);
        if (pending === 0 || (timedOut && decoded.has(image))) publish();
      });
    }
    return () => {
      active = false;
      window.clearTimeout(timeout);
    };
  }, [paths, batch, batchCount]);

  const current = frame?.paths === paths ? frame : null;
  const hasWall = current !== null && current.images.length >= MIN_COVER_WALL_IMAGES;
  useEffect(() => {
    if (paused || batchCount <= 1 || current?.batch !== batch) return;
    const delay = hasWall && current.hasNewImages ? DISPLAY_MS : 800;
    const timer = window.setTimeout(() => setIndex((n) => n + 1), delay);
    return () => window.clearTimeout(timer);
  }, [paused, batchCount, current, batch, hasWall]);

  if (!hasWall) return null;
  return <CoverWall images={current.images} className={`wc-cover-wall${paused ? " wc-cover-wall-paused" : ""}`} />;
}

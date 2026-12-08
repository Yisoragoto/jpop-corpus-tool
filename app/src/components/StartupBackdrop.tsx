import { useEffect, useMemo, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { Icon } from "./Icon";
import type { Track } from "../api";
import { tr } from "../i18n";

const ROWS = 7;
const TILES_PER_ROW = 10;
export const MIN_COVER_WALL_IMAGES = 6;
export const COVER_WALL_BATCH_SIZE = 24;
const FIRST_PAINT_COVERS = 8;
const CACHE_KEY = "jp.startup.covers.v1";

interface CoverCache {
  libraryPath: string;
  paths: string[];
}

function readCoverCache(): CoverCache | null {
  try {
    const cache = JSON.parse(localStorage.getItem(CACHE_KEY) ?? "null");
    if (typeof cache?.libraryPath !== "string" || !Array.isArray(cache.paths)) return null;
    return {
      libraryPath: cache.libraryPath,
      paths: cache.paths.filter((path: unknown) => typeof path === "string" && path.length > 0).slice(0, COVER_WALL_BATCH_SIZE),
    };
  } catch {
    return null;
  }
}

interface DecodedCovers {
  paths: string[];
  images: HTMLImageElement[];
  libraryPath: string;
}

const NO_IMAGES: HTMLImageElement[] = [];

export function useCoverWall(tracks: Track[] | null, libraryPath: string, enabled: boolean) {
  const [cached] = useState(readCoverCache);
  const [decoded, setDecoded] = useState<DecodedCovers | null>(null);
  const paths = useMemo(() => {
    if (!enabled) return null;
    const savedPaths = cached && (!libraryPath || cached.libraryPath === libraryPath) ? cached.paths : null;
    if (tracks === null) return savedPaths;
    const all = [...new Set(tracks.map(({ coverPath }) => coverPath).filter(Boolean))];
    const count = Math.min(COVER_WALL_BATCH_SIZE, all.length);
    const selected = Array.from({ length: count }, (_, index) => all[Math.floor(index * all.length / count)]!);
    return savedPaths && savedPaths.length === count && selected.every((path, i) => path === savedPaths[i])
      ? savedPaths
      : selected;
  }, [tracks, libraryPath, cached, enabled]);

  useEffect(() => {
    if (tracks === null || !libraryPath || paths === null) return;
    try {
      localStorage.setItem(CACHE_KEY, JSON.stringify({ libraryPath, paths }));
    } catch {
      // Local storage may be disabled.
    }
  }, [tracks, libraryPath, paths]);

  const imageLibrary = libraryPath || cached?.libraryPath || "";
  const hasEnoughPaths = paths !== null && paths.length >= MIN_COVER_WALL_IMAGES;
  useEffect(() => {
    if (paths === null || !hasEnoughPaths) {
      setDecoded(null);
      return;
    }
    let active = true;
    const images = paths.map((path) => {
      const image = new Image();
      image.src = convertFileSrc(path);
      return image;
    });
    const loaded = new Set<HTMLImageElement>();
    let pending = images.length;
    let published = false;
    let allowPartial = false;
    const publish = () => {
      published = true;
      setDecoded({ paths, libraryPath: imageLibrary, images: images.filter((item) => loaded.has(item)) });
    };
    const timeout = window.setTimeout(() => {
      allowPartial = true;
      if (!published && loaded.size >= MIN_COVER_WALL_IMAGES) publish();
    }, 900);
    for (const image of images) {
      void image.decode().then(() => loaded.add(image), () => undefined).finally(() => {
        pending -= 1;
        // Publish the first usable batch, then fill in the remaining covers in order.
        const enough = loaded.size >= (allowPartial ? MIN_COVER_WALL_IMAGES : FIRST_PAINT_COVERS);
        if (active && (pending === 0 || (!published && enough))) publish();
      });
    }
    return () => {
      active = false;
      window.clearTimeout(timeout);
    };
  }, [paths, hasEnoughPaths, imageLibrary]);

  const usableImages = hasEnoughPaths && decoded?.libraryPath === imageLibrary && decoded.images.length >= MIN_COVER_WALL_IMAGES;
  return {
    images: usableImages ? decoded.images : NO_IMAGES,
    prepared: !enabled || (tracks !== null && (!hasEnoughPaths || decoded?.paths === paths)),
  };
}

export function CoverWall({ images, opening = false, visible = true, className = "" }: {
  images: HTMLImageElement[];
  opening?: boolean;
  visible?: boolean;
  className?: string;
}) {
  const rows = useMemo(() => {
    if (images.length === 0) return [];
    return Array.from({ length: ROWS }, (_, row) =>
      Array.from({ length: TILES_PER_ROW }, (_, tile) =>
        images[(row * (TILES_PER_ROW + 1) + tile) % images.length]!.src,
      ),
    );
  }, [images]);

  if (rows.length === 0 && !opening) return null;

  return (
    <div className={`cover-wall ${className}${opening ? " cover-wall-opening" : ""}${visible ? "" : " cover-wall-inactive"}`} aria-hidden="true">
      {rows.length > 0 && (
        <div className="cover-wall-grid">
          {rows.map((covers, row) => (
            <div className="cover-wall-row" key={row}>
              {[0, 1].map((copy) => (
                <div className="cover-wall-strip" key={copy}>
                  {covers.map((url, index) => (
                    <span className="cover-wall-tile" key={index}>
                      <img
                        key={url}
                        src={url}
                        alt=""
                        decoding="async"
                        draggable={false}
                        onError={(event) => { event.currentTarget.hidden = true; }}
                      />
                    </span>
                  ))}
                </div>
              ))}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

export function StartupSplash({ fading }: { fading: boolean }) {
  return (
    <div className={`startup-splash${fading ? " startup-splash-fading" : ""}`} aria-hidden={fading}>
      <div className="startup-mark">
        <Icon name="music" />
        <div>
          <strong>JPOP Corpus</strong>
          <div className="startup-status" role="status">{tr("正在打开语料库…")}</div>
        </div>
      </div>
    </div>
  );
}

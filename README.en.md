<div align="center">

# JPOP Corpus Tool

[![license](https://img.shields.io/badge/license-GPL--3.0--or--later-blue)](LICENSE)
[![platform](https://img.shields.io/badge/platform-Windows%2010%2F11%20%C2%B7%20macOS%2014%2B-lightgrey)](https://github.com/Yisoragoto/jpop-corpus-tool/releases)
[![built with](https://img.shields.io/badge/built%20with-Tauri%202%20%C2%B7%20React%2019%20%C2%B7%20Rust%20%C2%B7%20SwiftUI-orange)](#development)

A local Japanese music corpus for Windows and macOS. Import songs and lyrics you own, follow word-timed lyrics with furigana, look words up Yomitan-style, search across your whole library with instant audio playback, run corpus linguistics analyses, and mine real sung lines into Anki cards.

[简体中文](README.md) · **English**

[Download](#download) · [Features](#features) · [Quick start](#quick-start) · [Development](#development) · [Methods](#methods-corpus-linguistics)

<br>

<p align="center">
  <img src="docs/screenshots/macos-home.webp" alt="macOS Home with scrolling cover backdrop" width="32%">&nbsp;
  <img src="docs/screenshots/macos-lyrics-lookup.webp" alt="macOS Full-screen lyrics and dictionary lookup" width="32%">&nbsp;
  <img src="docs/screenshots/macos-karaoke.webp" alt="macOS Karaoke subtitle style" width="32%">
</p>
<p align="center">
  <img src="docs/screenshots/macos-wordcloud.webp" alt="macOS Word cloud with jump-to-word playback" width="32%">&nbsp;
  <img src="docs/screenshots/macos-search-breakdown.webp" alt="macOS Search frequency breakdown by year" width="32%">&nbsp;
  <img src="docs/screenshots/lyrics-lookup.webp" alt="Windows Full-screen lyrics and lookup" width="32%">
</p>
<p align="center">
  <img src="docs/screenshots/karaoke.webp" alt="Windows Karaoke" width="32%">&nbsp;
  <img src="docs/screenshots/artist.webp" alt="Windows Artist profile" width="32%">&nbsp;
  <img src="docs/screenshots/anki-lyrics-card.webp" alt="Anki Lyrics card back" width="32%">
</p>

</div>

> This repository ships source code and build tooling only. It contains no commercial songs, lyrics, third-party dictionaries, Anki decks, or pre-built corpus databases.

---

## Download

Get the latest release from [Releases](https://github.com/Yisoragoto/jpop-corpus-tool/releases):

| Platform | Package | Notes |
| --- | --- | --- |
| **Windows 10/11** | `JPOP.Corpus.Tool_x.y.z_x64-setup.exe` (recommended) or `.msi` | Uses WebView2 (pre-installed on most systems; offered automatically if missing) |
| **macOS 14+** (Apple Silicon & Intel) | `JPOP.Corpus.Tool_x.y.z_macOS_universal.dmg` | Universal build — open and drag `JPOP Corpus` into Applications |

- **First launch on macOS**: the app is not notarized by Apple. If Gatekeeper blocks it, open **System Settings → Privacy & Security → Open Anyway**, or run once in Terminal:
  ```bash
  xattr -dr com.apple.quarantine "/Applications/JPOP Corpus.app"
  ```
- **Cross-platform compatible library**: both clients share one Rust core and database format — a corpus folder copied from Windows opens on macOS as is, and vice versa. Includes **English / Simplified Chinese** UI and **Light / Dark / System** themes.
- **Update channels**: tracks `stable` by default, with an optional `debug` channel in Settings following `main`. Windows verifies SHA-256 and updates in place; macOS notifies you to install the new `.dmg`.

---

## Features

### 1. Library, home & artist profiles
- **Streamlined 7-item navigation**: Home, Search, Library, Analytics, Anki, Dictionaries, and Settings. Home features **Continue listening**, daily listening goals, vocabulary reach, and optional scrolling song-cover backdrops across Splash, Home, and Word cloud.
- **Artist profiles, timelines & relationship graph**: browse by songs, albums, artists, and credits; artist pages gather discography, band members, and frequent collaborators; interactive timelines (vertical/horizontal) and an Obsidian-style collaboration graph.
- **Add music, Organize & Sources**: consolidated into the Library header — drag and drop audio/folders directly into the window, sync watched folders, and fill missing metadata, covers, artist photos, and band members. **Audio files are read-only and never modified.** Decodes FLAC, MP3, M4A, ALAC, AIFF, ADPCM, WAV, OGG, and more.

### 2. Word-timed lyrics, karaoke & loop study
- **Rich timed-lyrics formats**: reads sibling files (`.ttml` > `.qrc`/`.yrc`/`.krc`/`.lys` > `.lrc`/`.eslrc`/`.elrc` > `.srt` > `.txt`) and embedded lyrics (M4A `QRC`/`YRC`/`ESLRC`/`Lyrics A2`/`TTML`/`KRC`/`LYS`, MP3 ID3 `SYLT`, etc.) without faking word timing. Preserves `[kana:…]` and TTML furigana, and attaches translations including Apple Music TTML translations.
- **Custom furigana readings (per-song or library-wide)**: override ateji/gikun readings (e.g. `他人 → ひと`) directly from the lyrics view, updating both display and phonology stats with one-click reset.
- **Fine-tuned line loops with two-handle trim rail**: line loops align to the last sung word and can be adjusted on both Windows and macOS via a **two-handle trim rail**, ±0.1 / ±0.5 s nudges, line extension, and hotkeys. Saved bounds persist per line and also drive previews and Anki audio clips.
- **Karaoke, timing editor & audio DSP**: KTV-style alternating captions with customizable presets (Classic blue / Pink pixel / Plain), waveform timing editor, WSOLA pitch-preserving speed control, and cached Rubber Band pitch shifting.
- **Multi-source online lyric fetching**: QQ Music, Kugou, AMLL TTML DB, LRCLIB, and NetEase (individually toggleable, validated by duration and ≥97% text agreement, never overwriting manual edits or hand-timed lyrics; see [docs/word-lyrics.md](docs/word-lyrics.md) & [docs/karaoke.md](docs/karaoke.md)).

### 3. Word lookup (Yomitan) & Anki mining
- **Yomitan lookup ported to Rust**: import any number of Yomitan zips (glossary / frequency / pitch, drag-to-reorder; dictionaries are not bundled — see [MarvNC/yomitan-dictionaries](https://github.com/MarvNC/yomitan-dictionaries)). Resolves inflected forms, katakana, romaji, and longest-match spans.
- **Single / two-column layout & corpus integration**: toggle between **single-column and two-column** dictionary cards (auto-collapses to single column in narrow panes). Clicking a word in lyrics also shows its corpus frequency, artists, years, and playable example lines across your library.
- **One-click Anki mining**: connects locally to [AnkiConnect](https://ankiweb.net/shared/info/2055492159) (`127.0.0.1:8765`, append-only) to create cards with definitions, pitch, frequency, multiple example lines, and **auto-sliced song audio** using the bundled Lapis-based **Lyrics** note type, plus bulk export and JLPT mining reports.

### 4. Search, word cloud & corpus analytics
- **KWIC / CQL search with instant playback**: match by surface, lemma, reading, normalized form, multi-word sequences (`て+しまう`), nearby words, or **CQL queries** (e.g. `[pos="VERB" & cform="命令形.*"]`). Every hit plays inline (`▶` line / `⟲` with context), with dispersion plots, year/artist breakdowns, and collocation networks.
- **Interactive word cloud**: merges spelling variants, filters function words, supports POS colouring and PNG export; clicking a word lists songs (line-initial hits first) and **plays directly from the exact moment the word is sung**.
- **Corpus linguistics analytics (chorus deduplication)**: every statistic supports **all tokens** vs. **counting repeated lines within a song once** — covering frequency & dispersion (DP, Juilland's D, ARF), 7 collocation measures, N-grams, conjugation & spelling variants, **phonology (morae, vowel distributions, single-vowel words) & rhyme analysis**, sub-corpus comparisons, lexical richness (MATTR, MTLD, Yule's K), song profiles, and **reproducible archived runs**.

### 5. Quality, provenance & safe upgrades
- **Versioned lyrics & revision history**: every replacement, line edit, or timing pass is kept as a restorable version with token corrections re-applied by text; automatic validation detects truncation, duplicates, mojibake, and timing issues.
- **Provenance, content identity & backups**: tracks per-field provenance and audio fingerprints (ISRC / MBID / acoustic fingerprint) so manual edits are never overwritten; automatically backs up `corpus.db` under `backups/` (keeping the latest 3 copies) before schema upgrades.

### 6. Native dual-platform & CLI
- **One Rust core, two native clients**: Windows (Tauri 2 + React 19 Fluent 2) and macOS (native SwiftUI + AVFoundation) share the same `jp-api` / `jp-ffi` core (see [docs/macos-status.md](docs/macos-status.md)), with custom UI font, UI scale, library migration, and diagnostics export.
- **`jp` CLI**: batch command-line front end for scanning, importing, tokenizing, scraping, Anki TSV export, and audio fingerprinting (see [docs/cli.md](docs/cli.md)).

---

## Quick start

1. Click **+ Add music** on Home or the Library header (or drag audio/folders into the window), review the scan plan, and import. Sibling and embedded lyrics are picked up automatically.
2. Install the **Sudachi tokenizer dictionary** from the startup banner or **Settings → Corpus processing** (~43 MB `.xz`, SHA-256 verified, resumable, or import a local copy) to enable furigana, click-to-lookup, and full corpus search.
3. Fill missing covers, artist info, or word-timed lyrics under **Library → Organize**.
4. Import Yomitan `.zip` dictionaries on the **Dictionaries** page; start Anki with AnkiConnect (`2055492159`) for one-click card mining.

<details>
<summary>Data directory lookup order (preserved across uninstalls)</summary>

`corpus.db`, `raw/`, `dictionaries.db`, `sudachi/`, and `backups/` are resolved in order:

1. `JPOP_CORPUS_HOME` environment variable (must contain an initialized `corpus.db`);
2. Directory chosen in Settings (`%LOCALAPPDATA%\JPOP Corpus Tool\settings.json`);
3. First initialized library walking upward from the executable;
4. Current working directory;
5. Default location: `%LOCALAPPDATA%\JPOP Corpus Tool` on Windows, `~/Library/Application Support/JPOP Corpus Tool` on macOS (creates an empty library if absent).

Data lives outside the install folder, so uninstalling never removes your library. The legacy PyQt6 version remains under `legacy/` with a compatible `corpus.db`.

</details>

---

## Development

**Prerequisites**: Node.js 20+, Rust stable (MSVC C++ build tools on Windows), Windows 10/11 (WebView2); macOS client also requires macOS 14+ and Xcode 15.3+ (Swift 5.10).

```powershell
# Windows client
git clone https://github.com/Yisoragoto/jpop-corpus-tool.git
cd jpop-corpus-tool\app
npm install
npm run app:dev      # development mode
npm run app:build    # installers land in rust/target/release/bundle/
```

```bash
# macOS client
./macos/scripts/build-rust.sh      # pass "universal" for arm64 + x86_64 static library
cd macos && swift run JPCorpus     # run directly; ./scripts/bundle.sh builds .app
swift test                         # end-to-end tests against the real libjp_ffi.a
```

```powershell
# Run checks
cd app && npm run typecheck && npm test
cd ..\rust && cargo test --workspace && cargo clippy --workspace --all-targets
```

<details>
<summary>Expand: project layout & design docs</summary>

```text
app/                Windows frontend (React 19 + TypeScript strict + Vite)
macos/              Native macOS client (SwiftUI + AVFoundation) on the same Rust core
rust/crates/
  jp-api/           Shared command table and TypeScript type generation
  jp-app/           Tauri shell: commands, state, path permissions
  jp-ffi/           C ABI (JSON in/out) for the macOS client
  jp-cli/           jp command-line tool
  jp-corpus/        SQLite layer: search, analytics, phonology, sub-corpora, provenance, migrations
  jp-library/       Shared library management, transactions, and file maintenance
  jp-lyric-format/  Unified rich lyrics parser (TTML / QRC / YRC / KRC / LYS / ESLRC / LRC / SRT)
  jp-lyrics/        Lyric editing, versions, timelines, and online fetching
  jp-tokenizer/     Sudachi tokenization, UPOS mapping, and furigana
  jp-setup/         Sudachi dictionary discovery, download, verification, and resume
  jp-audio/         Audio engine: WSOLA speed, Rubber Band pitch, spectrum, loops, waveform
  jp-dict/          Yomitan-style dictionary lookup and import
  jp-anki/          Anki card mining and mining reports
  jp-scraper/       Track identification, covers, artist photos, members, and online lyrics
  jp-scrape/        Shared scrape writer
  jp-import/        Audio scan, plan, and import
  jp-normalize/     Title / artist normalization
  jp-fonts/         System and imported lyric fonts
  jp-update/        stable / debug update checks and verification
  jp-diagnostics/   Diagnostics bundle export
docs/               Subsystem design notes and reconciliation records (Chinese)
scripts/            Release policy guard and check scripts
assets/fonts/       Bundled OFL fonts and licences
examples/           Copyright-free format samples
legacy/             0.1.x PyQt reference app
```

| Docs | Topic |
| --- | --- |
| [clients.md](docs/clients.md) · [macos-status.md](docs/macos-status.md) · [macos-player.md](docs/macos-player.md) | Shared Rust core & client split; macOS capability matrix and player |
| [word-lyrics.md](docs/word-lyrics.md) · [karaoke.md](docs/karaoke.md) | Word-timed lyric sources & validation; karaoke and timing editor |
| [provenance.md](docs/provenance.md) · [content-identity.md](docs/content-identity.md) | Versions, provenance, reproducible runs; ISRC / MBID and audio fingerprints |
| [import.md](docs/import.md) · [tokenizer.md](docs/tokenizer.md) · [token-corrections.md](docs/token-corrections.md) | Import pipeline; Sudachi tokenization, POS mapping, and corrections |
| [dictionary.md](docs/dictionary.md) · [anki.md](docs/anki.md) · [scraper.md](docs/scraper.md) · [scraper-rust.md](docs/scraper-rust.md) | Yomitan port; Anki mining; scraping sources and confidence |
| [updates.md](docs/updates.md) · [cli.md](docs/cli.md) · [testing.md](docs/testing.md) · [BUGS.md](docs/BUGS.md) · [rust-core.md](docs/rust-core.md) · [tauri-shell.md](docs/tauri-shell.md) | Release channels, CLI, testing, and architecture |

</details>

---

## Methods: corpus linguistics

This tool acts as a specialized lyrics corpus: tokenized with **Sudachi (split mode C)** and mapped from UniDic to Universal Dependencies UPOS with full Japanese morphology and readings. Every statistic supports **all tokens vs. chorus-deduplicated lines**, covering dispersion, 7 collocation measures, keyness significance & effect size, CQL, mora-level phonology & rhyme baselines, and reproducible fingerprinted runs.

<details>
<summary>Expand: full statistical formulas, phonology rules & 20 references</summary>

**Corpus & annotation.** Lyrics are stored line by line and tokenized via [sudachi.rs](https://github.com/WorksApplications/sudachi.rs) 0.6.11 with [SudachiDict](https://github.com/WorksApplications/SudachiDict) core (mode C); UniDic POS tags map to [Universal Dependencies UPOS](https://universaldependencies.org/u/pos/) and lemmas use dictionary forms. Each token also keeps fine-grained POS, conjugation type/form, reading, and normalized form (`キミ → 君`, `逢う → 会う`), with manual token corrections preserved across re-tokenization. See [docs/tokenizer.md](docs/tokenizer.md) for the POS mapping reconciliation over 8,443 lyric lines.

**Readings.** Readings come from Sudachi in katakana by written form (particle `は` as `ハ`, `東京` as `トウキョウ`). User reading overrides replace them by surface form and propagate to both furigana display and phonology statistics. Tokens without kana readings (mostly English) are excluded from phonology counts and reported explicitly.

**Phonology & rhyme.** Readings are normalized to sung pronunciation and split into morae: yōon merge into one mora (`キャ`, `ティ`), while `ッ`, `ン`, `ー` each count as one mora; particles `は`/`へ`/`を` map to `ワ`/`エ`/`オ`, `ヅ`/`ヂ` to `ズ`/`ジ`, `いう` to `ユー`; adjacent identical vowels, e-row + `イ`, and o-row + `ウ` count as long vowels (`エーエン`, `トーキョー`), excluding verb-final `ウ` (`思う`) while keeping volitional forms (`言おう`). Reconciled line-by-line against UniDic `pron` (via fugashi) over 8,443 lines: across 7,591 mutually readable lines, 7,345 match identically in morae and 7,464 match in vowel sequence, with each vowel's share differing by < 0.1 percentage points. Rhymes compare the last *k* morae's vowels (*k* = 1–5; long vowels inherit the preceding vowel; `ン`/`ッ` optional), excluding identical repeated lines, and report the baseline rhyme rate of **any two distinct lines in the same song** (ratio > 1 indicates intentional rhyming) while separating same-word endings.

**CQL search.** Subset of Sketch Engine / CQP: `[word|lemma|pos|tag|ctype|cform|reading|norm="regex"]` with `&`, `|`, `!`; `[]` for any token; quantifiers `?`, `*`, `+`, `{m,n}`; within-line, longest non-overlapping match.

**Counting unit & dispersion.** Identical lines within one song form a repeat group, allowing all-token vs. deduplicated counts. Dispersion treats each song as a corpus part weighted by song length:

| Measure | Definition | Source |
| --- | --- | --- |
| DP | ½ Σ \|vᵢ/f − sᵢ\| (0 = even, 1 = concentrated); DPnorm divides by 1 − min sᵢ | Gries 2008; Lijffijt & Gries 2012 |
| Juilland's D | 1 − CV / √(n − 1) | Juilland & Chang-Rodríguez 1964 |
| ARF | Circular token stream capping gaps above N/f | Savický & Hlaváčová 2002 |

**Collocations & network.** Co-occurrences within ±*n* words use actual window positions for expected counts; the network keeps the top 20 collocates and each node's 3 strongest logDice links:

| Measure | Formula | Source |
| --- | --- | --- |
| MI | log₂(O / E) | Church & Hanks 1990 |
| t-score | (O − E) / √O | Church et al. 1991 |
| logDice | 14 + log₂(2·O / (f₁ + f₂)) | Rychlý 2008 |
| Log-likelihood G² | 2×2 contingency table | Dunning 1993 |
| MI3 | log₂(O³ / E) | Daille 1994 |
| z-score | (O − E) / √E | Berry-Rogghe 1973 |
| ΔP | P(collocate \| node window) − P(collocate \| elsewhere), both directions | Gries 2013 |

**Lexical richness, N-grams, keyness & reproducibility.** Beyond TTR / STTR (Scott), includes length-resistant MATTR (window 50, Covington & McFall 2010), MTLD (threshold 0.72 bidirectional mean, McCarthy & Jarvis 2010), and Yule's K; within-line, punctuation-bounded N-grams (Biber et al.); sub-corpus comparison separates significance (signed log-likelihood G², Rayson & Garside 2000; chi-squared p-value with optional Bonferroni correction) from effect size (Log Ratio, Hardie 2014; BIC, Wilson 2013; %DIFF, Gabrielatos & Marchi 2012). Archived analyses store library fingerprints, rule versions, and parameters for exact re-runs and diff attribution.

**References:**

- Berry-Rogghe, G. L. M. (1973). The computation of collocations and their relevance in lexical studies. *The Computer and Literary Studies*, 103–112.
- Biber, D., Johansson, S., Leech, G., Conrad, S., & Finegan, E. (1999). *Longman Grammar of Spoken and Written English*. Longman.
- Church, K. W., & Hanks, P. (1990). Word association norms, mutual information, and lexicography. *Computational Linguistics*, 16(1), 22–29.
- Church, K. W., Gale, W., Hanks, P., & Hindle, D. (1991). Using statistics in lexical analysis. *Lexical Acquisition*, 115–164.
- Covington, M. A., & McFall, J. D. (2010). Cutting the Gordian knot: The moving-average type–token ratio (MATTR). *Journal of Quantitative Linguistics*, 17(2), 94–100.
- Daille, B. (1994). *Approche mixte pour l'extraction automatique de terminologie*. PhD thesis, Université Paris 7.
- Dunning, T. (1993). Accurate methods for the statistics of surprise and coincidence. *Computational Linguistics*, 19(1), 61–74.
- Gabrielatos, C., & Marchi, A. (2012). Keyness: Appropriate metrics and practical issues. CADS International Conference.
- Gries, S. Th. (2008). Dispersions and adjusted frequencies in corpora. *International Journal of Corpus Linguistics*, 13(4), 403–437.
- Gries, S. Th. (2013). 50-something years of work on collocations. *International Journal of Corpus Linguistics*, 18(1), 137–165.
- Hardie, A. (2014). Log Ratio: An informal introduction. ESRC CASS.
- Juilland, A., & Chang-Rodríguez, E. (1964). *Frequency Dictionary of Spanish Words*. Mouton.
- Lijffijt, J., & Gries, S. Th. (2012). Correction to Stefan Th. Gries' "Dispersions and adjusted frequencies in corpora". *International Journal of Corpus Linguistics*, 17(1), 147–149.
- McCarthy, P. M., & Jarvis, S. (2010). MTLD, vocd-D, and HD-D. *Behavior Research Methods*, 42(2), 381–392.
- Rayson, P., & Garside, R. (2000). Comparing corpora using frequency profiling. *Workshop on Comparing Corpora*, 1–6.
- Rychlý, P. (2008). A lexicographer-friendly association score. *RASLAN 2008*, 6–9.
- Savický, P., & Hlaváčová, J. (2002). Measures of word commonness. *Journal of Quantitative Linguistics*, 9(3), 215–231.
- Scott, M. WordSmith Tools documentation: Standardised type/token ratio.
- Sinclair, J. (1991). *Corpus, Concordance, Collocation*. Oxford University Press.
- Wilson, A. (2013). Embracing Bayes factors for key item analysis in corpus linguistics. *New Approaches to the Study of Linguistic Variability*, 3–11.

</details>

---

## Attribution, Libraries & License

Key libraries and credits (see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for full notices):

- **Core stack**: [Tauri 2](https://tauri.app/) · [React 19](https://react.dev/) · [sudachi.rs](https://github.com/WorksApplications/sudachi.rs) · [rusqlite](https://github.com/rusqlite/rusqlite) · [rodio](https://github.com/RustAudio/rodio) & [rodio-wsola](https://crates.io/crates/rodio-wsola) · [Symphonia](https://github.com/pdeljanov/Symphonia) · [lofty](https://github.com/Serial-ATA/lofty-rs) · [ureq](https://github.com/algesten/ureq) · [serde](https://serde.rs/)
- **Attribution & bundled components**: [Yomitan](https://github.com/yomidevs/yomitan) (lookup & structured glossaries, GPL-3.0-or-later) · [Lapis](https://github.com/donkuri/lapis) (Lyrics note type basis, GPL-3.0) · [hoshidicts](https://github.com/Manhhao/hoshidicts) (dictionary storage design reference) · [LDDC](https://github.com/chenmozhijin/LDDC) & [AMLL TTML DB](https://github.com/amll-dev/amll-ttml-db) · [Klee One](https://fonts.google.com/specimen/Klee+One) & [LXGW WenKai](https://github.com/lxgw/LxgwWenKai) (SIL OFL 1.1) · [Fluent UI System Icons](https://github.com/microsoft/fluentui-system-icons) (MIT) · [Rubber Band Library](https://breakfastquay.com/rubberband/) (GPL-2.0-or-later) · [LAME](https://lame.sourceforge.io/) (LGPL-2.0-or-later)

**Copyright boundaries**: do not commit or redistribute commercial audio, unauthorized lyrics, `corpus.db` or Anki decks containing real lyrics, third-party Yomitan dictionaries without redistribution permission, or personal settings/paths. This tool processes material you legally provide locally.

**License**: [GNU General Public License v3.0 or later](LICENSE) (GPL-3.0-or-later). Copyright (C) 2026 Yisoragoto and JPOP Corpus contributors.

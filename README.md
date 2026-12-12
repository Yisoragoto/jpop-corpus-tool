<div align="center">

# JPOP Corpus Tool

[![license](https://img.shields.io/badge/license-GPL--3.0--or--later-blue)](LICENSE)
[![platform](https://img.shields.io/badge/platform-Windows%2010%2F11%20%C2%B7%20macOS%2014%2B-lightgrey)](https://github.com/Yisoragoto/jpop-corpus-tool/releases)
[![built with](https://img.shields.io/badge/built%20with-Tauri%202%20%C2%B7%20React%2019%20%C2%B7%20Rust%20%C2%B7%20SwiftUI-orange)](#从源码运行)

本地日语音乐语料库。导入自己的歌曲与歌词，跟听逐字高亮与振假名、Yomitan 式点词查释义、全库语境检索与原声试听、做语料库语言学分析，再把真实唱句一键做成带音频的 Anki 卡片。

**简体中文** · [English](README.en.md)

[下载](#下载) · [核心功能](#核心功能) · [快速上手](#快速上手) · [从源码运行](#从源码运行) · [方法与出处](#方法基于语料库语言学)

<br>

<p align="center">
  <img src="docs/screenshots/macos-home.webp" alt="macOS 首页与流动封面背景" width="32%">&nbsp;
  <img src="docs/screenshots/macos-lyrics-lookup.webp" alt="macOS 全屏歌词点词查词" width="32%">&nbsp;
  <img src="docs/screenshots/macos-karaoke.webp" alt="macOS 卡拉 OK 字幕样式" width="32%">
</p>
<p align="center">
  <img src="docs/screenshots/macos-wordcloud.webp" alt="macOS 词云与点词起播" width="32%">&nbsp;
  <img src="docs/screenshots/macos-search-breakdown.webp" alt="macOS 检索频率按年份分解" width="32%">&nbsp;
  <img src="docs/screenshots/lyrics-lookup.webp" alt="Windows 全屏歌词与查词" width="32%">
</p>
<p align="center">
  <img src="docs/screenshots/karaoke.webp" alt="Windows 卡拉 OK" width="32%">&nbsp;
  <img src="docs/screenshots/artist.webp" alt="Windows 音乐人档案" width="32%">&nbsp;
  <img src="docs/screenshots/anki-lyrics-card.webp" alt="Anki Lyrics 卡片背面" width="32%">
</p>

</div>

> 本仓库只提供程序源码与构建工具，不包含任何商业歌曲、歌词、第三方词典、Anki 牌组或预生成语料数据库。

---

## 下载

前往 [Releases](https://github.com/Yisoragoto/jpop-corpus-tool/releases) 获取最新版本：

| 平台 | 安装包 | 说明 |
| --- | --- | --- |
| **Windows 10/11** | `JPOP.Corpus.Tool_x.y.z_x64-setup.exe`（推荐）或 `.msi` | 基于 WebView2，系统一般已内置，缺失时安装程序会按需引导 |
| **macOS 14+**（Apple Silicon / Intel） | `JPOP.Corpus.Tool_x.y.z_macOS_universal.dmg` | 通用安装包，打开后将 `JPOP Corpus` 拖入「应用程序」 |

- **macOS 首次打开**：安装包未经过 Apple 公证，首次打开若被拦截，请到「系统设置 → 隐私与安全性」点「仍要打开」，或在终端执行一次：
  ```bash
  xattr -dr com.apple.quarantine "/Applications/JPOP Corpus.app"
  ```
- **双端数据互通**：Windows 与 macOS 共用同一个 Rust 核心和数据库格式，整个语料库目录互相拷贝即可直接打开。界面内置**简体中文 / 英文**与**浅色 / 深色 / 跟随系统**外观，可随时切换。
- **更新轨道**：默认跟随正式版（`stable`），也可在设置里切到 `debug` 预发布轨道跟进 `main` 最新提交；Windows 支持校验 SHA-256 后应用内覆盖安装，macOS 提示后下载新版 `.dmg` 覆盖即可。

---

## 核心功能

### 1. 曲库、首页与音乐人
- **精简导航与流动封面**：主导航收拢为 7 项（首页、检索、曲库、分析、Anki、词典 + 设置）；首页提供「继续听」、今日听歌与语料覆盖统计，并支持开屏 / 首页 / 词云的流动封面背景。
- **音乐人档案、时间轴与关系网**：按歌曲、专辑、音乐人、幕后浏览；档案页汇总全部作品、乐队成员与常合作者；时间轴支持横/竖排展示发行历程；Obsidian 式关系网可拖拽缩放、按角色和合作曲数筛选。
- **导入、整理与来源文件夹**：都在「曲库」顶栏完成——支持窗口直接拖入音频/文件夹、按来源文件夹扫描对账、补齐元数据/封面/歌手照片/乐队成员，且**只读不修改本地音频文件**。解码支持 FLAC、MP3、M4A、ALAC、AIFF、ADPCM、WAV、OGG 等常见格式。

### 2. 逐字歌词、卡拉 OK 与精听循环
- **全格式富歌词支持**：自动识别音频旁同名文件（`.ttml` > `.qrc`/`.yrc`/`.krc`/`.lys` > `.lrc`/`.eslrc`/`.elrc` > `.srt` > `.txt`）及内嵌歌词（M4A `QRC`/`YRC`/`ESLRC`/`Lyrics A2`/`TTML`/`KRC`/`LYS`、MP3 ID3 `SYLT` 等），不伪造逐字时间；保留 `[kana:…]` 与 TTML 振假名，自动挂接译文与 Apple Music 翻译。
- **自定义读音（单曲 / 全库）**：在歌词上右键或弹窗修改当て字 / 義訓读音（如「他人 → ひと」），即时覆盖显示与音系统计，且可随时恢复自动注音。
- **精听循环与剪辑滑轨**：单句循环终点精准对齐最后一个唱完的字；双端均提供循环调整栏与**双手柄剪辑滑轨**（支持拖动预览、±0.1 / ±0.5 秒微调、往前/往后扩展整行与快捷键），调过的起止按行记住并同步用于试听和制卡音频切片。
- **卡拉 OK、打轴与变速变调**：KTV 式双行交替与可定制字幕预设（经典蓝 / 粉色像素风 / 简洁）；内置波形打轴器自制逐字歌词；支持 WSOLA 变速不变调与 Rubber Band 变调缓存。
- **在线多源补歌词**：支持 QQ 音乐、酷狗、AMLL TTML DB、LRCLIB、网易云（可逐个开关，按时长与 ≥97% 文本一致性校验，不覆盖手动编辑/打轴版本；详见 [docs/word-lyrics.md](docs/word-lyrics.md) 与 [docs/karaoke.md](docs/karaoke.md)）。

### 3. 查词（Yomitan 词典）与 Anki 制卡
- **原生移植 Yomitan 查词**：直接导入 Yomitan 格式 zip（释义 / 词频 / 音高分类管理、拖拽排序；仓库不含词典，可在 [MarvNC/yomitan-dictionaries](https://github.com/MarvNC/yomitan-dictionaries) 自行获取）。支持活用还原、片假名/罗马字查询与最长匹配。
- **单/双栏词典布局与语料联动**：查词结果支持**单栏 / 双栏**卡片切换（窄栏自动回退单栏）；在歌词里点词同时显示该词在全库出现的次数、歌手、年份与可原地 `▶` 试听的真实歌词例句。
- **一键 Anki 制卡**：通过本机 [AnkiConnect](https://ankiweb.net/shared/info/2055492159)（仅连 `127.0.0.1:8765`，只追加不覆盖）把词条、释义、音高、词频、多句真实歌词和**自动切割的原声片段**写入自带的 Lapis 风格 `Lyrics` 笔记类型；Anki 页支持批量导出与按 JLPT 分级的挖词报告。

### 4. 检索、词云与语料库分析
- **KWIC / CQL 检索与原声试听**：支持表层、辞书形、读音、正规化表记、多词序列（`て+しまう`）、共现筛选与 **CQL 语法检索**（如 `[pos="VERB" & cform="命令形.*"]`）；每条命中可直接 `▶` 试听该句或 `⟲` 连前后文试听，并支持分布图、按年份/歌手频率分解与搭配网络。
- **可交互词云**：自动归并同词异写、过滤虚词、可按词性上色、隐藏词与导出 PNG；点词列出出处（句首优先），**点击歌曲直接从该词被唱出来的那一刻起播**。
- **专业语料分析（副歌去重双口径）**：所有统计支持「全部词次」与「同曲重复行只算一次」双口径，涵盖词频与离散度（DP、Juilland's D、ARF）、7 种搭配指标、N-gram、活用与写法、**音系（拍 / 元音分布 / 单元音词）与押韵分析**、子语料对比、词汇丰富度（MATTR、MTLD、Yule's K）、歌曲画像及**可复现分析存档对比**。

### 5. 语料质量、来源追踪与备份安全
- **多版本歌词与修订历史**：换歌词、逐行编辑与打轴均新增版本留档，旧版随时恢复，分词校正自动按原文套回；自动校验漏行、截断、乱码、时间倒退等问题。
- **字段来源、内容身份与自动备份**：记录每个元数据字段的出处与音频指纹（ISRC / MBID / 内容指纹），手动改动永不被刮削覆盖；数据库结构升级前自动在 `backups/` 保留整库备份（最近 3 份）。

### 6. 双端原生体验与命令行
- **同一 Rust 核心**：Windows（Tauri 2 + React 19 Fluent 2）与 macOS（原生 SwiftUI + AVFoundation）通过共享 `jp-api` / `jp-ffi` 保持能力对齐（状态见 [docs/macos-status.md](docs/macos-status.md)），支持自定义界面字体、界面缩放、以及导入旧库与诊断包导出。
- **命令行 `jp`**：提供扫描、导入、补分词、刮削、Anki 导出、指纹重算等批处理入口（见 [docs/cli.md](docs/cli.md)）。

---

## 快速上手

1. 在首页或「曲库」顶栏点 **+ 添加音乐**（或直接把音频/文件夹拖进窗口），查看扫描计划后导入；同目录同名歌词与内嵌歌词会自动识别。
2. 按顶部横幅或「设置 → 语料处理」一键下载 **Sudachi 分词词典**（约 43 MB `.xz`，SHA-256 校验，支持断点续传与本地导入；装好后自动为已有歌曲补齐分词与振假名）。
3. 缺封面、歌手信息或逐字歌词的歌曲，可在「曲库 → 整理」按需一键补齐。
4. 前往「词典」页导入 Yomitan 格式 zip 即可在歌词和词典页点词查释义；启动 Anki + AnkiConnect（插件号 `2055492159`）即可一键制卡。

<details>
<summary>数据目录查找顺序（卸载不删库）</summary>

`corpus.db`、`raw/`、`dictionaries.db`、`sudachi/`、`backups/` 按以下顺序查找：

1. 环境变量 `JPOP_CORPUS_HOME`（需包含已建表的 `corpus.db`）；
2. 设置页中手动选择的目录（记录于 `%LOCALAPPDATA%\JPOP Corpus Tool\settings.json`）；
3. 从可执行文件向上查找第一个已建表的语料库；
4. 当前工作目录；
5. 默认数据目录：Windows 为 `%LOCALAPPDATA%\JPOP Corpus Tool`，macOS 为 `~/Library/Application Support/JPOP Corpus Tool`（不存在则新建空库）。

数据目录独立于程序安装路径，卸载不会删除语料库；已有旧库可在设置里「切换目录…」或「语料处理 → 迁移」接入。旧版 PyQt6 代码保留于 `legacy/`，数据库兼容。

</details>

---

## 从源码运行

**环境要求**：Node.js 20+、Rust stable（Windows 需 MSVC C++ 生成工具）、Windows 10/11（WebView2）；构建 macOS 客户端另需 macOS 14+ 与 Xcode 15.3+（Swift 5.10）。

```powershell
# Windows 客户端
git clone https://github.com/Yisoragoto/jpop-corpus-tool.git
cd jpop-corpus-tool\app
npm install
npm run app:dev      # 开发模式
npm run app:build    # 打包（产物在 rust/target/release/bundle/）
```

```bash
# macOS 客户端
./macos/scripts/build-rust.sh      # 加 universal 输出 arm64 + x86_64 通用静态库
cd macos && swift run JPCorpus     # 直接运行；./scripts/bundle.sh 生成 .app
swift test                         # 经真静态库验证跨语言接口与端到端链路
```

```powershell
# 运行全套检查
cd app && npm run typecheck && npm test
cd ..\rust && cargo test --workspace && cargo clippy --workspace --all-targets
```

<details>
<summary>展开：目录结构与设计文档索引</summary>

```text
app/                Windows 客户端前端（React 19 + TypeScript strict + Vite）
macos/              原生 macOS 客户端（SwiftUI + AVFoundation），复用同一 Rust 核心
rust/crates/
  jp-api/           Windows 与 macOS 共用的命令表与 TS 类型生成
  jp-app/           Tauri 壳：命令分发、状态与路径授权
  jp-ffi/           给 macOS 客户端的 C ABI（JSON 进出）
  jp-cli/           命令行工具 jp
  jp-corpus/        SQLite 数据层：检索、分析、音系、子语料、来源追踪、迁移与备份
  jp-library/       双端共用的曲库管理、事务与文件维护
  jp-lyric-format/  统一富格式歌词解析（TTML / QRC / YRC / KRC / LYS / ESLRC / LRC / SRT）
  jp-lyrics/        歌词编辑、版本、时间轴与在线获取
  jp-tokenizer/     Sudachi 分词、UPOS 映射与振假名
  jp-setup/         Sudachi 词典定位、下载、校验与断点续传
  jp-audio/         音频引擎：WSOLA 变速、Rubber Band 变调、频谱、循环与波形
  jp-dict/          Yomitan 式查词与词典导入
  jp-anki/          Anki 制卡与挖词报告
  jp-scraper/       曲目识别、封面、歌手照片、乐队成员与在线歌词来源
  jp-scrape/        刮削结果入库（双端共用）
  jp-import/        音频扫描、计划与入库
  jp-normalize/     曲名 / 歌手名归一化
  jp-fonts/         本机字体与导入字体管理
  jp-update/        stable / debug 更新检查与下载校验
  jp-diagnostics/   诊断信息打包导出
docs/               各子系统设计文档与对账记录
scripts/            发版策略守卫与自检脚本
assets/fonts/       随软件分发的 OFL 字体及许可证
examples/           无版权内容的数据格式示例
legacy/             0.1.x PyQt 版参考实现
```

| 文档 | 内容 |
| --- | --- |
| [clients.md](docs/clients.md) · [macos-status.md](docs/macos-status.md) · [macos-player.md](docs/macos-player.md) | 统一 Rust 核心与双端分工；macOS 能力矩阵与播放器 |
| [word-lyrics.md](docs/word-lyrics.md) · [karaoke.md](docs/karaoke.md) | 逐字歌词来源与校验；卡拉 OK 与打轴 |
| [provenance.md](docs/provenance.md) · [content-identity.md](docs/content-identity.md) | 歌词版本、字段来源、可复现分析；ISRC / MBID 与音频指纹 |
| [import.md](docs/import.md) · [tokenizer.md](docs/tokenizer.md) · [token-corrections.md](docs/token-corrections.md) | 导入计划；Sudachi 分词、词性映射与分词校正 |
| [dictionary.md](docs/dictionary.md) · [anki.md](docs/anki.md) · [scraper.md](docs/scraper.md) · [scraper-rust.md](docs/scraper-rust.md) | Yomitan 查词移植；Anki 制卡；刮削与置信度 |
| [updates.md](docs/updates.md) · [cli.md](docs/cli.md) · [testing.md](docs/testing.md) · [BUGS.md](docs/BUGS.md) · [rust-core.md](docs/rust-core.md) · [tauri-shell.md](docs/tauri-shell.md) | 发布轨道、命令行、测试与架构说明 |

</details>

---

## 方法：基于语料库语言学

本工具是一个面向歌词的专门语料库：采用 **Sudachi（C 模式）** 分词与 UniDic → Universal Dependencies UPOS 映射，记录完整日语形态信息与读音；所有统计均提供**全部词次 / 副歌行去重**双口径，覆盖离散度、7 种搭配关联度、关键词显著性与效应量、CQL、音系拍与押韵基线，以及带库指纹的可复现分析存档。

<details>
<summary>展开：完整计算方法、音系规则与 20 篇参考文献</summary>

**语料与标注。** 每首歌的歌词按行入库，用 [sudachi.rs](https://github.com/WorksApplications/sudachi.rs) 0.6.11 + [SudachiDict](https://github.com/WorksApplications/SudachiDict) core 版分词（C 模式），UniDic 词性映射到 [Universal Dependencies 的 UPOS](https://universaldependencies.org/u/pos/)，词元取辞书形。每个词另存细分词性、活用型、活用形、读音和正规化表记（キミ → 君、逢う → 会う）；手动分词校正独立保存并在重分词后按原文套回。词性桥接表基于 8,443 行歌词实测推导，详见 [docs/tokenizer.md](docs/tokenizer.md)。

**读音从哪来。** 每个词的读音取自 Sudachi 词典（按写法记：助词「は」记ハ、「東京」记トウキョウ）。振假名与按读音检索直接使用它；用户在歌词中修改的读音按写法覆盖它，振假名与音系统计同步联动。未标注读音的外来词/英文词不计入音系统计，并在分析页标明数量与词表。

**音系与押韵。** 读音先转为实际唱音再拆拍（モーラ）：拗音合为一拍（キャ、ティ），ッ、ン、ー 各一拍；助词は/へ/を 读ワ/エ/オ，ヅ/ヂ 同ズ/ジ，「いう」读ユー；同元音连读、エ段+イ、オ段+ウ 计长音（エーエン、トーキョー），动词词尾ウ（思う）除外、意志形（言おう）计入。在 8,443 行歌词上与 UniDic `pron`（fugashi）逐行对账：双方可读的 7,591 行中 7,345 行一拍不差、7,464 行元音序列完全一致，五元音占比差异小于 0.1 个百分点。押韵按每拍元音匹配（长音继承前一拍元音，ン/ッ 默认跳过可选开启），相邻行尾 *k* 个元音相同（*k* = 1~5，排除重复整行）计押韵，并给出**同曲任意两行押韵率**作为基线（倍数 > 1 说明有意押韵），同时单独区分同词收尾的重复。

**CQL 检索。** 支持 Sketch Engine / CQP 子集：`[word|lemma|pos|tag|ctype|cform|reading|norm="regex"]`（支持 `&` `|` `!`），`[]` 匹配任意词，`?` `*` `+` `{m,n}` 指定重复，不跨行、每起点取最长非重叠匹配。

**计数口径与频率离散度。** 同曲完全相同的歌词行归为重复组，支持全部词次与每组计一次双口径对比。频率给出绝对频次与每万词频次，并以单曲为子部分、按曲长加权计算离散度：

| 指标 | 定义 | 出处 |
| --- | --- | --- |
| DP | ½ Σ \|vᵢ/f − sᵢ\|（0 = 均匀，1 = 集中）；DPnorm 除以 1 − min sᵢ | Gries 2008；Lijffijt & Gries 2012 |
| Juilland D | 1 − CV / √(n − 1) | Juilland & Chang-Rodríguez 1964 |
| ARF | 首尾相接成环，截断超过 N/f 的间隔 | Savický & Hlaváčová 2002 |

**搭配与搭配网络。** 在节点词左右 *n* 词窗口内按实际窗口位置计算期望频次；搭配网络取前 20 搭配词并按 logDice 保留彼此最强的三条边：

| 指标 | 公式 | 出处 |
| --- | --- | --- |
| MI | log₂(O / E) | Church & Hanks 1990 |
| t 值 | (O − E) / √O | Church et al. 1991 |
| logDice | 14 + log₂(2·O / (f₁ + f₂)) | Rychlý 2008 |
| 对数似然 G² | 2×2 列联表 | Dunning 1993 |
| MI3 | log₂(O³ / E) | Daille 1994 |
| z 值 | (O − E) / √E | Berry-Rogghe 1973 |
| ΔP | P(搭配词 \| 节点窗口) − P(搭配词 \| 窗口外)，双向 | Gries 2013 |

**词汇丰富度、N-gram、关键词与可复现性。** 除 TTR / STTR（Scott）外提供不受长度影响的 MATTR（窗口 50，Covington & McFall 2010）、MTLD（阈值 0.72 双向均值，McCarthy & Jarvis 2010）与 Yule's K；N-gram 不跨行不跨标点（Biber et al.）；子语料对比区分显著性（带符号对数似然 G²，Rayson & Garside 2000，卡方 p 值与可选 Bonferroni 校正）与效应量（Log Ratio，Hardie 2014；BIC，Wilson 2013；%DIFF，Gabrielatos & Marchi 2012）。每次分析均记录库指纹、规则版本与参数以支持原样重跑与差异归因。

**参考文献：**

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

## 致谢、依赖与许可证

主要开源依赖与致谢（完整声明见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)）：

- **核心框架与库**：[Tauri 2](https://tauri.app/) · [React 19](https://react.dev/) · [sudachi.rs](https://github.com/WorksApplications/sudachi.rs) · [rusqlite](https://github.com/rusqlite/rusqlite) · [rodio](https://github.com/RustAudio/rodio) & [rodio-wsola](https://crates.io/crates/rodio-wsola) · [Symphonia](https://github.com/pdeljanov/Symphonia) · [lofty](https://github.com/Serial-ATA/lofty-rs) · [ureq](https://github.com/algesten/ureq) · [serde](https://serde.rs/)
- **致谢与嵌入组件**：[Yomitan](https://github.com/yomidevs/yomitan)（查词与结构化释义，GPL-3.0-or-later）· [Lapis](https://github.com/donkuri/lapis)（Lyrics 笔记底本，GPL-3.0）· [hoshidicts](https://github.com/Manhhao/hoshidicts)（词典存储设计参考）· [LDDC](https://github.com/chenmozhijin/LDDC) & [AMLL TTML DB](https://github.com/amll-dev/amll-ttml-db) · [Klee One](https://fonts.google.com/specimen/Klee+One) & [霞鹜文楷](https://github.com/lxgw/LxgwWenKai)（SIL OFL 1.1）· [Fluent UI System Icons](https://github.com/microsoft/fluentui-system-icons)（MIT）· [Rubber Band Library](https://breakfastquay.com/rubberband/)（GPL-2.0-or-later）· [LAME](https://lame.sourceforge.io/)（LGPL-2.0-or-later）

**版权边界**：请勿在本仓库提交或再分发商业音频、未经授权的歌词、包含真实歌词的 `corpus.db` / Anki 牌组、无再分发许可的 Yomitan 词典或本机用户数据。本工具仅处理你合法拥有并自行提供的本地资料。

**许可证**：[GNU General Public License v3.0 or later](LICENSE) (GPL-3.0-or-later). Copyright (C) 2026 Yisoragoto and JPOP Corpus contributors.

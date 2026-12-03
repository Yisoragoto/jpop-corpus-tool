//! 分词词典（Sudachi）放在哪、怎么补上。
//!
//! 原来在 `jp-app/src/tokenizer.rs`；和 Tauri 无关，挪到这里给 macOS 客户端（`jp-ffi`）共用。
//! `jp-app` 里还叫 `crate::tokenizer`（`pub use jp_setup::sudachi as tokenizer`）。
//!
//! 振假名、导入时的分词、实时分词都要 `system.dic`（207MB）。0.1.x 的那一份躺在
//! 项目目录的 `venv/Lib/site-packages` 里，所以在开发树上一直都有；新装的程序把库
//! 建在 `%LOCALAPPDATA%\JPOP Corpus Tool`，那里没有 venv——**迁移完数据还是没有
//! 振假名**，就是这个原因。
//!
//! **要用振假名的时候程序自己去下**（`download`）：从本仓库的发布里取
//! `system.dic.xz`（43MB，解开 207MB），校验、解压进语料库目录的 `sudachi/`。
//!
//! 为什么不打进安装包：词典和版本无关，打进去的话安装包从 6.8MB 变 52MB，而且**每次
//! 更新都要重下这 52MB**；单独下的话一辈子只下一次，以后更新还是 6.8MB。
//!
//! 为什么只下一个文件：另外那四个配置文件一共 15KB，直接编进了程序
//! （`jp_tokenizer::EMBEDDED_RESOURCES`），所以不需要任何打包格式。
//!
//! 还有两件事：照实说现在用的是哪一份（`status`），以及把别处的那一份**复制**进当前
//! 语料库目录（`install`，给手上已经有 0.1.x venv 的人省掉这 43MB）。
//! 复制而不是记路径：记路径的话，源目录一删一移，振假名第二天就没了，
//! 而用户不会想到是这个原因。

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Serialize;

/// 当前语料库目录里分词词典的状态。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenizerStatus {
    /// 词典在不在（在 = 振假名、实时分词可用）
    pub ready: bool,
    /// 用的是哪一份：`system.dic` 的完整路径；没有时为 `None`
    pub dict_path: Option<String>,
    /// 这一份有多大，字节
    pub dict_bytes: u64,
    /// 哪儿来的：`app` 随程序自带、`library` 语料库目录里的 `sudachi/`、`venv` 0.1.x 的那份
    pub source: &'static str,
    /// 导入进来的那一份会放在哪，给界面说明用
    pub bundled_dir: String,
}

pub fn status(root: &Path) -> TokenizerStatus {
    let bundled_dir = root.join(jp_tokenizer::BUNDLED_DIR);
    let in_library = jp_tokenizer::locate_in_library(root);
    let source = if in_library.is_none() {
        "app"
    } else if in_library
        .as_ref()
        .is_some_and(|(_, dict)| dict.starts_with(&bundled_dir))
    {
        "library"
    } else {
        "venv"
    };
    match in_library.or_else(jp_tokenizer::bundled_with_app) {
        Some((_, dict)) => TokenizerStatus {
            ready: true,
            dict_bytes: std::fs::metadata(&dict).map(|m| m.len()).unwrap_or(0),
            source,
            dict_path: Some(dict.display().to_string()),
            bundled_dir: bundled_dir.display().to_string(),
        },
        None => TokenizerStatus {
            ready: false,
            dict_path: None,
            dict_bytes: 0,
            source: "none",
            bundled_dir: bundled_dir.display().to_string(),
        },
    }
}

/// 词典发在哪。
///
/// 单独一个 tag，和应用版本解耦：换了应用版本这个地址不变，已经下好的那一份照用。
/// 「没有词典」这件事在界面上说的那半句话。
///
/// **界面靠它分支**：`App.tsx` 用 `notice.includes(NO_DICTIONARY)` 决定把红条
/// 换成「下载词典」那条横幅。所以这半句话是个**契约**，不是随手写的文案——
/// 改一个字，横幅就静默消失，没有任何东西会报错。
///
/// 前端那一份在 `app/src/api.ts` 的 `NO_DICTIONARY`。两边对不上时，
/// `jp-app/tests/fixture_commands.rs` 里的
/// `the_no_dictionary_wording_is_the_same_on_both_sides` 会红。
pub const NO_DICTIONARY: &str = "找不到 Sudachi 词典";

/// 没有词典时给用户的完整一句话：是什么问题 + 去哪儿解决。
pub fn no_dictionary(what: &str) -> String {
    format!("{what}不可用：{NO_DICTIONARY}。设置 → 歌词 → 分词词典里可以导入一份")
}

pub const DICT_URL: &str = concat!(
    "https://github.com/Yisoragoto/jpop-corpus-tool/releases/download/",
    "sudachi-dict-core/system.dic.xz"
);
/// 压缩包多大（字节），界面上要先告诉用户「这要下 43MB」
pub const DICT_DOWNLOAD_BYTES: u64 = 45_128_544;
/// 压缩包的 SHA-256
pub const DICT_XZ_SHA256: &str = "5ba334f1ac976ae6f77f8f92d26cef9bc44a9c2cf0d723545432fcd43df2db5b";
/// **解压之后**那个 `system.dic` 的 SHA-256。
///
/// 两个都校验：压缩包那个是省事（下错了早点说），这一个才是要紧的——
/// 分词结果和 Python 侧逐 token 对过账，用的就是这一份字节。
pub const DICT_SHA256: &str = "a4c0cfea5674e1e9cfcbd3cf05bb45576b533c3944e60b7dbbea022423a1866a";
/// 解开有多大
pub const DICT_BYTES: u64 = 217_203_456;

/// 下载进度。`stage` 是 `downloading` / `extracting` / `done`。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgress {
    pub received: u64,
    pub total: u64,
    pub stage: &'static str,
}

/// 同一个进程里只下一份：设置里点一次、歌词那条横幅上再点一次，不能下两遍。
static DOWNLOADING: std::sync::Mutex<()> = std::sync::Mutex::new(());

use crate::sha256_of;

/// 把词典下到当前语料库目录的 `sudachi/`。
///
/// 下 → 校验压缩包 → 解压 → 校验解开的 `system.dic` → 写那四个配置文件 → 改名就位。
/// 每一步都写在 `.part` 上，中途断了留下的是半截的临时文件，而不是一个
/// 「看起来齐了、加载时才炸」的词典。
pub fn download(root: &Path, mut on_progress: impl FnMut(DownloadProgress)) -> Result<Installed> {
    let _queued = DOWNLOADING.lock().unwrap_or_else(|err| err.into_inner());

    let dest = root.join(jp_tokenizer::BUNDLED_DIR);
    std::fs::create_dir_all(&dest).with_context(|| format!("建不了 {}", dest.display()))?;
    let dic = dest.join("system.dic");
    // 已经下好过就别再下（两条路同时点，第二条走这儿）
    if dic.is_file() && sha256_of(&dic).ok().as_deref() == Some(DICT_SHA256) {
        jp_tokenizer::write_embedded_resources(&dest)?;
        return Ok(Installed {
            bytes: DICT_BYTES,
            dir: dest.display().to_string(),
        });
    }

    let xz = dest.join("system.dic.xz.part");
    // 与更新模块相同的发布附件镜像。所有来源都必须匹配内置校验值。
    let urls = std::iter::once(DICT_URL.to_string())
        .chain(
            [
                "https://ghfast.top/",
                "https://gh-proxy.com/",
                "https://ghproxy.net/",
            ]
            .into_iter()
            .map(|mirror| format!("{mirror}{DICT_URL}")),
        )
        .collect::<Vec<_>>();
    crate::net::download_verified(
        &urls,
        &xz,
        DICT_DOWNLOAD_BYTES,
        DICT_XZ_SHA256,
        &mut |received, total| {
            on_progress(DownloadProgress {
                received,
                total,
                stage: "downloading",
            })
        },
    )
    .with_context(|| {
        format!("词典下载失败。也可用浏览器下载 {DICT_URL}，然后在应用里导入 system.dic.xz")
    })?;

    on_progress(DownloadProgress {
        received: 0,
        total: DICT_BYTES,
        stage: "extracting",
    });
    let installed = install_locked(root, &xz, true)?;
    let _ = std::fs::remove_file(&xz);

    on_progress(DownloadProgress {
        received: DICT_BYTES,
        total: DICT_BYTES,
        stage: "done",
    });
    Ok(installed)
}

/// 复制结果。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Installed {
    /// 复制了多少字节（主要是 system.dic）
    pub bytes: u64,
    /// 落在哪
    pub dir: String,
}

/// 导入完整的旧版目录、单独的 .dic，或发布页上的 system.dic.xz。
/// 在独立暂存目录里解压、补齐配置并实际加载，成功前不改当前词典。
pub fn install(root: &Path, from: &Path) -> Result<Installed> {
    let _queued = DOWNLOADING.lock().unwrap_or_else(|err| err.into_inner());
    install_locked(root, from, false)
}

fn install_locked(root: &Path, from: &Path, downloaded_xz: bool) -> Result<Installed> {
    let (resources, dict) = if from.is_file() {
        (None, from.to_path_buf())
    } else if let Some((resources, dict)) = jp_tokenizer::find_sudachipy_source(from) {
        (Some(resources), dict)
    } else {
        let dict = ["system.dic", "system.dic.xz", "resources/system.dic",
                    "resources/system.dic.xz", "sudachi/system.dic", "sudachi/system.dic.xz"]
            .iter().map(|name| from.join(name)).find(|p| p.is_file())
            .with_context(|| format!("{} 里没有 Sudachi 词典。请选择 system.dic.xz、解压后的 system.dic 或包含它的目录；无需另找 sudachi.json", from.display()))?;
        (None, dict)
    };
    let compressed = downloaded_xz
        || dict
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("xz"));
    anyhow::ensure!(
        compressed
            || dict
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("dic")),
        "请选择 Sudachi 的 system.dic.xz 或 .dic 文件；查词用的 Yomitan ZIP 不能作为分词词典"
    );
    if compressed {
        anyhow::ensure!(
            sha256_of(&dict)? == DICT_XZ_SHA256,
            "压缩包校验失败：请下载完整的 system.dic.xz（{DICT_DOWNLOAD_BYTES} 字节）"
        );
    }
    std::fs::create_dir_all(root)?;
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let stage = root.join(format!(".sudachi-install-{}-{id}", std::process::id()));
    std::fs::create_dir(&stage).context("创建词典暂存目录失败")?;
    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(stage.clone());
    jp_tokenizer::write_embedded_resources(&stage)?;
    if let Some(resources) = resources {
        for name in jp_tokenizer::RESOURCE_FILES {
            let src = resources.join(name);
            if src.is_file() {
                std::fs::copy(&src, stage.join(name))?;
            }
        }
    }
    let staged_dict = stage.join("system.dic");
    if compressed {
        let mut input = std::io::BufReader::new(std::fs::File::open(&dict)?);
        let mut output = std::io::BufWriter::new(std::fs::File::create(&staged_dict)?);
        lzma_rs::xz_decompress(&mut input, &mut output)
            .map_err(|err| anyhow::anyhow!("解压失败：{err}"))?;
        use std::io::Write;
        output.flush().context("写入解压后的词典失败")?;
        drop(output);
        anyhow::ensure!(
            sha256_of(&staged_dict)? == DICT_SHA256,
            "解压后的词典校验失败"
        );
    } else {
        std::fs::copy(&dict, &staged_dict)
            .with_context(|| format!("复制 {} 失败", dict.display()))?;
    }
    // 引擎会直接切片读取 272 字节的头；短文件不能交给它。
    anyhow::ensure!(
        std::fs::metadata(&staged_dict)?.len() >= 272,
        "词典文件不完整，原有词典已保留"
    );
    // 验证加载和分词；丢弃 analyzer 后才移动文件，避免 Windows 文件映射锁。
    std::panic::catch_unwind(|| -> Result<()> {
        let analyzer = jp_tokenizer::Analyzer::from_sudachipy(&stage, &staged_dict)
            .context("词典加载失败，原有词典已保留")?;
        analyzer.analyze("こんにちは").context("词典分词验证失败")?;
        Ok(())
    })
    .map_err(|_| anyhow::anyhow!("词典格式损坏或不兼容，原有词典已保留"))??;
    let bytes = std::fs::metadata(&staged_dict)?.len();
    let dest = root.join(jp_tokenizer::BUNDLED_DIR);
    let backup = root.join(format!(".sudachi-previous-{}-{id}", std::process::id()));
    let had_previous = dest.exists();
    if had_previous {
        std::fs::rename(&dest, &backup).context("无法替换正在使用的词典，原有词典已保留")?;
    }
    if let Err(err) = std::fs::rename(&stage, &dest) {
        if had_previous {
            std::fs::rename(&backup, &dest)
                .with_context(|| format!("安装失败：{err}；旧词典保存在 {}", backup.display()))?;
        }
        return Err(err).context("安装词典失败");
    }
    if had_previous {
        let _ = std::fs::remove_dir_all(&backup);
    }
    Ok(Installed {
        bytes,
        dir: dest.display().to_string(),
    })
}

/// 迁移时顺带把源库的那一份搬过来。
///
/// 当前库已经有了就不动（返回 `Ok(None)`）——和「词典库已经有了就不覆盖」一个道理。
pub fn copy_from_library(source_root: &Path, target_root: &Path) -> Result<Option<Installed>> {
    // 已经有能用的词典（库里的，或者随程序自带的那一份）就别搬了——
    // 平白多占 207MB，而且用户看不出区别
    if jp_tokenizer::locate_sudachipy(target_root).is_some() {
        return Ok(None);
    }
    let Some((resources, _)) = jp_tokenizer::locate_in_library(source_root) else {
        return Ok(None);
    };
    install(target_root, &resources_parent(&resources)).map(Some)
}

/// `install` 认得资源目录本身，但 0.1.x 的资源目录和 system.dic 不在一起
/// （`sudachipy/resources` vs `sudachidict_core/resources`），要从 site-packages 那一层给它。
fn resources_parent(resources: &Path) -> PathBuf {
    // …/site-packages/sudachipy/resources → …/site-packages
    match resources.parent().and_then(|p| p.parent()) {
        Some(site) if site.join("sudachidict_core/resources/system.dic").is_file() => {
            site.to_path_buf()
        }
        _ => resources.to_path_buf(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "jp-tok-{}-{:?}-{tag}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn an_empty_library_reports_not_ready_and_says_where_it_would_go() {
        let root = dir("empty");
        let s = status(&root);
        // 开发树上跑测试时 exe 旁边没有 resources，所以这里是「什么都没有」
        if s.ready {
            assert_eq!(s.source, "app");
        } else {
            assert!(s.dict_path.is_none());
        }
        assert!(s.bundled_dir.ends_with("sudachi"));
    }

    #[test]
    fn a_directory_without_a_dictionary_is_refused_by_name() {
        let root = dir("refuse-root");
        let from = dir("refuse-from");
        let err = install(&root, &from).unwrap_err().to_string();
        assert!(err.contains("没有 Sudachi 词典"), "{err}");
        // 失败不留垃圾目录
        assert!(!root.join("sudachi").exists());
    }

    /// 真词典在开发树里；没有就跳过（CI 上没有 venv）
    #[test]
    fn a_bad_import_preserves_the_installed_dictionary() {
        let root = dir("preserve");
        let dest = root.join("sudachi");
        std::fs::create_dir(&dest).unwrap();
        std::fs::write(dest.join("system.dic"), b"existing dictionary").unwrap();
        let bad = root.join("bad.dic");
        std::fs::write(&bad, b"not a dictionary").unwrap();
        assert!(install(&root, &bad).is_err());
        assert_eq!(
            std::fs::read(dest.join("system.dic")).unwrap(),
            b"existing dictionary"
        );
        let bad_xz = root.join("system.dic.xz");
        std::fs::write(&bad_xz, b"incomplete download").unwrap();
        assert!(
            install(&root, &bad_xz)
                .unwrap_err()
                .to_string()
                .contains("校验失败")
        );
        assert_eq!(
            std::fs::read(dest.join("system.dic")).unwrap(),
            b"existing dictionary"
        );
        assert!(!std::fs::read_dir(&root).unwrap().any(|p| {
            p.unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".sudachi-")
        }));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_standalone_dictionary_needs_no_external_config() {
        let Some((_, dict)) = jp_tokenizer::locate_in_library(Path::new(r"D:\jp_corpus")) else {
            return;
        };
        let root = dir("bare-file");
        install(&root, &dict).unwrap();
        assert!(status(&root).ready);
        // 再从只含 system.dic 的目录导入，覆盖已有词典。
        let bare = dir("bare-folder");
        std::fs::copy(&dict, bare.join("system.dic")).unwrap();
        install(&root, &bare).unwrap();
        let dest = root.join("sudachi");
        for name in jp_tokenizer::RESOURCE_FILES {
            assert!(dest.join(name).is_file());
        }
        let analyzer =
            jp_tokenizer::Analyzer::from_sudachipy(&dest, &dest.join("system.dic")).unwrap();
        assert!(!analyzer.analyze("夜行列車").unwrap().is_empty());
        drop(analyzer);
        std::fs::remove_dir_all(root).unwrap();
        std::fs::remove_dir_all(bare).unwrap();
    }

    /// 真词典在开发树里；没有就跳过（CI 上没有 venv）
    #[test]
    fn installing_the_real_dictionary_makes_the_library_ready() {
        let source = Path::new(r"D:\jp_corpus");
        if jp_tokenizer::locate_sudachipy(source).is_none() {
            eprintln!("跳过：本机没有 0.1.x 的 venv");
            return;
        }
        let root = dir("install-real");
        let installed = install(&root, source).unwrap();
        assert!(
            installed.bytes > 100_000_000,
            "{} 字节太小",
            installed.bytes
        );

        let s = status(&root);
        assert!(s.ready && s.source == "library");
        // 装完真的能分词
        let (res, dict) = jp_tokenizer::locate_sudachipy(&root).unwrap();
        let analyzer = jp_tokenizer::Analyzer::from_sudachipy(&res, &dict).unwrap();
        let tokens = analyzer.analyze("夜行列車").unwrap();
        assert!(!tokens.is_empty());

        // 已经有了就不重复搬
        assert!(copy_from_library(source, &root).unwrap().is_none());
        let _ = std::fs::remove_dir_all(&root);
    }
}

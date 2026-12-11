//! 检查更新。
//!
//! 版本就发在这个仓库的 Releases 里，所以更新也从那儿来：问一次 GitHub 的
//! Releases API，比版本号，需要的话把安装程序下回来、校验 SHA-256、再拉起来。
//!
//! ## 几条守得住的线
//!
//! * **下什么、装什么都由后端定**（[`UpdateMemory`]）。前端只说「下载 0.2.9」「安装」：
//!   地址、文件名、期望的哈希都取自后端自己那次 `update_check` 拿到的发布；
//!   安装只启动这一轮亲手下好、校验过的那个文件。
//! * **只往前升**。要下的版本必须比正在跑的新（[`is_newer`]），旧版本的安装包一律不下，
//!   免得被降级回有问题的旧版。
//! * **只认自己仓库的下载地址**（[`is_official_download_url`]），文件名只许
//!   `[A-Za-z0-9._-]` 且以 `-setup.exe` 结尾（[`check_asset_name`]）——它要拼进缓存目录。
//! * **校验哈希**。GitHub 的资产带 `digest: "sha256:…"`，下完当场算一遍，对不上就删掉。
//!   **它防的是传输损坏、断点续传拼错、缓存里的文件被换掉**，不是来源伪造：
//!   哈希和安装包来自同一个 GitHub 发布，能改发布的人两个都能改。
//!   **信任根是 GitHub 账号（发布权限）加 HTTPS**；安装包没有代码签名，这里也不验签。
//! * **解析不出版本号就当没有新版**。宁可不提示，也不要因为一个奇怪的 tag 名天天弹窗。
//! * 装不装由用户点。「下载后自动安装」默认关着，开了也会把每一步报出来。
//!
//! 没用 `tauri-plugin-updater`：那套要自己签名、再维护一份 `latest.json`，
//! 而这个项目的发布流程就是 `gh release create` 挂两个安装包。用现成的 Releases API
//! 少一套要维护的东西。Windows 拉起 NSIS 安装包；macOS 下好 .dmg 之后，等应用退出，
//! 挂载、把新的 .app 换进原来的位置、再打开（[`launch_mac_installer`]）。

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::Serialize;
pub use jp_corpus::update_settings::{Channel, Preferences};
pub mod channels;
pub use channels::{Platform, Transport, check_on, check_with};

pub const CURRENT_VERSION: &str = env!("JPOP_APP_VERSION");

pub const BUILD_ID: &str = match option_env!("JPOP_BUILD_ID") { Some(id) => id, None => "local-unavailable" };

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreferenceView {
    pub channel: Channel,
    pub current: String,
    pub build_id: String,
    pub skipped_stable: String,
    pub skipped_debug: String,
}

pub fn preferences(current: &str) -> PreferenceView {
    let prefs = jp_corpus::update_settings::read();
    PreferenceView { channel: prefs.update_channel, current: current.into(), build_id: BUILD_ID.into(), skipped_stable: prefs.skipped_stable, skipped_debug: prefs.skipped_debug }
}

/// 版本发在哪
pub const REPO: &str = "Yisoragoto/jpop-corpus-tool";

/// 安装包必须从这个前缀下载，别的一律不碰
pub const DOWNLOAD_PREFIX: &str = "https://github.com/Yisoragoto/jpop-corpus-tool/releases/download/";

const API_BASE: &str = "https://api.github.com/repos/Yisoragoto/jpop-corpus-tool/releases";
pub(crate) const USER_AGENT: &str = "jpop-corpus-tool-updater";

/// 一次发布里能装的那个文件。
///
/// **只序列化、不反序列化**：它只从后端流向前端给人看。下载时前端只回传版本号，
/// 资产从 [`UpdateMemory`] 里取——以前前端把整条资产传回来，期望的哈希就成了
/// 调用方自己说了算，校验形同虚设。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetView {
    pub name: String,
    pub size: u64,
    pub url: String,
    /// GitHub 给的 `digest` 去掉 `sha256:` 前缀。没有就是 None——那种情况不自动装。
    pub sha256: Option<String>,
}

/// 一次发布。`notes` 是 Markdown 原文，前端自己决定怎么显示。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseView {
    pub build_id: Option<String>,
    /// 去掉 `v` 前缀的版本号
    pub version: String,
    pub tag: String,
    pub name: String,
    pub notes: String,
    pub published_at: String,
    pub url: String,
    pub prerelease: bool,
    /// 能直接装的安装包（NSIS）。只发了 msi 或者源码时是 None
    pub installer: Option<AssetView>,
}

/// 检查的结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatus {
    pub channel: Channel,
    pub build_id: String,
    pub skipped: bool,
    pub message: String,
    /// 正在跑的这一版
    pub current: String,
    /// 最新的那一次发布。接口挂了或者仓库一个 release 都没有时是 None
    pub latest: Option<ReleaseView>,
    /// 最新的比当前的新
    pub update_available: bool,
}

/// `candidate` 比 `current` 新吗。
///
/// 两边都按 semver 解析，`v` 前缀去掉。**解析不出来就返回 false**：
/// 宁可不提示，也不要因为一个奇怪的 tag 名天天弹「有新版本」。
pub fn is_newer(current: &str, candidate: &str) -> bool {
    let parse = |s: &str| semver::Version::parse(s.trim().trim_start_matches(['v', 'V']));
    match (parse(current), parse(candidate)) {
        (Ok(now), Ok(next)) => next > now,
        _ => false,
    }
}

/// Windows 上挑 NSIS 安装包；macOS 优先挑通用包，其次是适合当前架构的包。
pub fn pick_installer(assets: &[AssetView]) -> Option<AssetView> {
    pick_installer_for(assets, Platform::CURRENT)
}

/// 同 [`pick_installer`]，平台显式给出
pub fn pick_installer_for(assets: &[AssetView], platform: Platform) -> Option<AssetView> {
    if platform == Platform::Windows {
        return assets.iter().find(|a| a.name.to_ascii_lowercase().ends_with("-setup.exe")).cloned();
    }
    platform.mac_architectures().iter().find_map(|arch| {
        assets.iter().find(|a| mac_asset_version(&a.name, "", arch).is_some()).cloned()
    })
}

fn mac_asset_version<'a>(name: &'a str, channel_suffix: &str, arch: &str) -> Option<&'a str> {
    let (version, target) = name.strip_prefix("JPOP.Corpus.Tool_")?
        .strip_suffix(".dmg")?.rsplit_once("_macOS_")?;
    if target != arch {
        return None;
    }
    let version = version.strip_suffix(channel_suffix)?;
    let parsed = semver::Version::parse(version).ok()?;
    // 带 -debug 的包不能被正式更新选中。
    if channel_suffix.is_empty() && !parsed.pre.is_empty() {
        return None;
    }
    Some(version)
}

/// 这个地址是不是自己仓库的发布下载。
///
/// 要执行的是一个 exe，所以地址只认这一个前缀；接口被改、被劫持、或者哪天
/// 返回里混进别的域名，都在这里拦住。
pub fn is_official_download_url(url: &str) -> bool {
    url.starts_with(DOWNLOAD_PREFIX) && !url.contains("..")
}

/// 安装包的文件名能不能用。
///
/// 它会拼进缓存目录（`dir.join(name)`），所以带路径分隔符、`..`、盘符的一律不要——
/// 否则能写到缓存目录外面去。debug 和 macOS 的包额外只认固定产品名和合法版本。
pub fn check_asset_name(name: &str) -> Result<()> {
    let allowed = name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    let stem_ok = name
        .to_ascii_lowercase()
        .strip_suffix("-setup.exe")
        .is_some_and(|stem| !stem.is_empty())
        || debug_asset_version(name).is_some()
        || [Platform::MacOS, Platform::MacOSIntel].into_iter().any(|platform| {
            channels::debug_asset_version_for(name, platform).is_some()
                || platform.mac_architectures().iter().any(|arch| mac_asset_version(name, "", arch).is_some())
        });
    if !allowed || !stem_ok || name.contains("..") {
        bail!("安装包文件名不合规，已拒绝：{name:?}（只允许字母数字和 . _ -，仅接受正式或 debug 安装包）");
    }
    Ok(())
}

/// 解析 Releases API 的一条。草稿和解析不出版本号的跳过（返回 None）。
pub fn parse_release(value: &serde_json::Value) -> Option<ReleaseView> {
    parse_release_for(value, Platform::CURRENT)
}

fn parse_release_for(value: &serde_json::Value, platform: Platform) -> Option<ReleaseView> {
    if value.get("draft").and_then(|v| v.as_bool()).unwrap_or(false) {
        return None;
    }
    let tag = value.get("tag_name")?.as_str()?.to_string();
    let version = tag.trim_start_matches(['v', 'V']).to_string();
    if semver::Version::parse(&version).is_err() {
        return None;
    }
    let assets: Vec<AssetView> = value
        .get("assets")
        .and_then(|v| v.as_array())
        .map(|list| {
            list.iter()
                .filter_map(|a| {
                    let url = a.get("browser_download_url")?.as_str()?.to_string();
                    if !is_official_download_url(&url) {
                        return None;
                    }
                    Some(AssetView {
                        name: a.get("name")?.as_str()?.to_string(),
                        size: a.get("size").and_then(|v| v.as_u64()).unwrap_or(0),
                        url,
                        sha256: a
                            .get("digest")
                            .and_then(|v| v.as_str())
                            .and_then(|d| d.strip_prefix("sha256:"))
                            .map(|d| d.to_ascii_lowercase()),
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    Some(ReleaseView {
        build_id: None,
        installer: pick_installer_for(&assets, platform),
        version,
        name: value
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or(&tag)
            .to_string(),
        notes: value
            .get("body")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        published_at: value
            .get("published_at")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        url: value
            .get("html_url")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        prerelease: value
            .get("prerelease")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        tag,
    })
}

/// 解析一整个列表，按版本从新到旧排。
pub fn parse_releases(body: &[u8]) -> Result<Vec<ReleaseView>> {
    let value: serde_json::Value = serde_json::from_slice(body).context("更新接口返回的不是 JSON")?;
    let list = value.as_array().context("更新接口返回的不是列表")?;
    let mut releases: Vec<ReleaseView> = list.iter().filter_map(parse_release).collect();
    releases.sort_by(|a, b| {
        let parse = |s: &str| semver::Version::parse(s).ok();
        match (parse(&b.version), parse(&a.version)) {
            (Some(x), Some(y)) => x.cmp(&y),
            _ => std::cmp::Ordering::Equal,
        }
    });
    Ok(releases)
}

/// 发一个 GET，拿回整个响应体。
fn get(url: &str) -> Result<Vec<u8>> {
    get_optional(url)?.context("发布不存在，请稍后重试")
}

/// GitHub 发布资产（`github.com/.../releases/download/...`）的公共镜像，直连失败才用。
///
/// 资产下载会 302 到 `release-assets.githubusercontent.com`，国内这一跳时断时续：
/// 实测连拿 15 次 `latest.json`，直连断了 3 次（`unexpected end of file` 或连接超时），
/// `api.github.com` 偶尔也断（都是卡满 5 秒后断开）——所以直连失败先重试一次。
/// 镜像只代理下载路径，对 `api.github.com` 一律 403（Fushi BUG-292 实测），所以 API 只直连。
/// **镜像给的内容不可信**：`channels::debug` 用 API 返回的 sha256 逐字节核对。
const GITHUB_MIRRORS: [&str; 3] = ["https://ghfast.top/", "https://gh-proxy.com/", "https://ghproxy.net/"];

/// 先直连，是发布资产再接上各个镜像
fn candidates(url: &str) -> Vec<String> {
    let mut list = vec![url.to_string()];
    if url.starts_with(DOWNLOAD_PREFIX) {
        list.extend(GITHUB_MIRRORS.iter().map(|mirror| format!("{mirror}{url}")));
    }
    list
}

/// 连接这一层坏了（断开、超时、握手失败）：重试或换镜像可能就好。
/// 服务器已经答复的（404、403、内容太大）换一个也是同样的答复，不算
fn is_transport_failure(err: &ureq::Error) -> bool {
    matches!(
        err,
        ureq::Error::Io(_)
            | ureq::Error::Timeout(_)
            | ureq::Error::HostNotFound
            | ureq::Error::ConnectionFailed
            | ureq::Error::Protocol(_)
            | ureq::Error::Tls(_)
            | ureq::Error::BodyStalled
            | ureq::Error::RedirectFailed
            | ureq::Error::ConnectProxyFailed(_)
    )
}

fn fetch_once(url: &str, connect_secs: u64) -> std::result::Result<Option<Vec<u8>>, ureq::Error> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(std::time::Duration::from_secs(connect_secs)))
        .timeout_global(Some(std::time::Duration::from_secs(20)))
        .build()
        .into();
    let response = agent
        .get(url)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "application/vnd.github+json")
        .call();
    let mut response = match response {
        Ok(response) => response,
        Err(ureq::Error::StatusCode(404)) => return Ok(None),
        Err(err) => return Err(err),
    };
    response.body_mut().with_config().limit(4 * 1024 * 1024).read_to_vec().map(Some)
}

fn get_optional(url: &str) -> Result<Option<Vec<u8>>> {
    let mut last: Option<ureq::Error> = None;
    for (index, candidate) in candidates(url).iter().enumerate() {
        let mirror = index > 0;
        // 直连断一次常见，紧接着再试一次多半就通；镜像只给一次机会
        for attempt in 0..if mirror { 1 } else { 2 } {
            if attempt > 0 {
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
            match fetch_once(candidate, if mirror { 6 } else { 10 }) {
                Ok(Some(body)) => return Ok(Some(body)),
                // 直连说没有就是没有；镜像的 404 不作数
                Ok(None) if !mirror => return Ok(None),
                Ok(None) => break,
                Err(err) if is_transport_failure(&err) => last = Some(err),
                Err(err) if mirror => {
                    last = Some(err);
                    break;
                }
                Err(err) => return Err(err).with_context(|| format!("连不上 {url}")),
            }
        }
    }
    match last {
        Some(err) => Err(err).with_context(|| format!("连不上 {url}")),
        None => Ok(None),
    }
}

/// 最近几次发布。「查看更新日志」用。
pub fn changelog(limit: usize) -> Result<Vec<ReleaseView>> {
    let body = get(&format!("{API_BASE}?per_page={}", limit.clamp(1, 30)))?;
    parse_releases(&body)
}

/// 查一次有没有新版。
pub fn check(current: &str) -> Result<UpdateStatus> {
    let prefs = jp_corpus::update_settings::read();
    let mut status = check_with(current, BUILD_ID, prefs.update_channel, &channels::OfficialTransport)?;
    anyhow::ensure!(jp_corpus::update_settings::read().update_channel == prefs.update_channel, "更新轨道已切换，请重新检查更新");
    status.skipped = status.latest.as_ref().is_some_and(|r| prefs.skipped(status.channel, r.build_id.as_deref().unwrap_or(&r.version)));
    Ok(status)
}

fn debug_asset_version(name: &str) -> Option<&str> {
    let version = name.strip_prefix("JPOP.Corpus.Tool_")?.strip_suffix("-debug.exe")?;
    semver::Version::parse(version).ok()?;
    Some(version)
}

fn check_download_size(path: &Path, asset: &AssetView) -> Result<()> {
    let debug = [Platform::Windows, Platform::MacOS, Platform::MacOSIntel].into_iter()
        .any(|platform| channels::debug_asset_version_for(&asset.name, platform).is_some());
    if debug && std::fs::metadata(path)?.len() != asset.size {
        let _ = std::fs::remove_file(path);
        bail!("debug 安装包大小与 latest.json 不一致，已丢弃，请重新检查更新");
    }
    Ok(())
}

/// 下载进度。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgress {
    pub received: u64,
    pub total: u64,
    /// downloading / verifying / done / failed
    pub stage: String,
    pub message: String,
}

/// 同一个进程里只允许一个下载在跑。
///
/// 下载有**两条路**：启动时的自动更新（App.tsx）和设置里的按钮。两条一起跑的话，
/// 以前共用同一个 `.part`：两边各写各的、内容交错，而各自的哈希只算自己收到的字节——
/// **校验会「通过」，落盘的却是一团乱**；先改完名的那个还会把另一个的文件抽走，
/// 另一个于是报「改名失败」。锁 + 各用各的临时文件，两个问题一起没了。
static DOWNLOADING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// 安装程序这个进程里只拉起一次。两条路都走到「装」的时候，
/// 同时跑两个 NSIS 会互相抢文件。
static INSTALL_LAUNCHED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// 这个文件是不是已经下好而且校验得过。半截的、损坏的都返回 false。
fn verified(path: &Path, expected: &str) -> bool {
    sha256_of(path).is_ok_and(|got| got.eq_ignore_ascii_case(expected))
}

/// 整个文件的 SHA-256。流式读，6MB 的安装包和 207MB 的词典都用它。
pub(crate) use jp_setup::sha256_of;

/// 把安装包下到 `dir`，校验 SHA-256，返回落盘路径。
///
/// `on_progress` 每收到一块调一次——6 MB 的文件在慢网上要好几分钟，
/// 没有进度的话用户只会看到一个不动的按钮。
///
/// 已经下好过、而且校验得过的那一份直接用，不重下。
pub fn download_installer(
    asset: &AssetView,
    dir: &Path,
    mut on_progress: impl FnMut(u64, u64),
) -> Result<PathBuf> {
    check_asset_name(&asset.name)?;
    if !is_official_download_url(&asset.url) {
        bail!("下载地址不是本仓库的发布地址，已拒绝：{}", asset.url);
    }
    let Some(expected) = asset.sha256.clone() else {
        bail!("这次发布没有给出校验值，不能自动安装；请到发布页手动下载");
    };
    std::fs::create_dir_all(dir).with_context(|| format!("建不出 {}", dir.display()))?;
    let dest = dir.join(&asset.name);

    // 排队：另一条路正在下同一个文件时，这里等它下完，然后走下面那条「已经有了」
    let _queued = DOWNLOADING.lock().unwrap_or_else(|err| err.into_inner());

    if verified(&dest, &expected) {
        check_download_size(&dest, asset)?;
        on_progress(asset.size, asset.size);
        return Ok(dest);
    }

    // 断点就是这个 `.part`，所以名字是固定的：换一次名字等于把上次下到的扔了。
    // 同时下两个由上面那把锁挡着，跨进程撞车由最后的 SHA-256 兜底。
    let part = dir.join(format!("{}.part", asset.name));

    jp_setup::net::download_resumable(&asset.url, &part, asset.size, &mut on_progress)?;

    // 校验在改名之前：对不上的那一份连文件名都不该出现。
    // 续传拼出来的东西对不对，就看这一步——所以这里算的是**盘上的字节**，
    // 不是下载时顺手攒的哈希（那只算了这一轮收到的那段）。
    let got = sha256_of(&part)?;
    if !got.eq_ignore_ascii_case(&expected) {
        let _ = std::fs::remove_file(&part);
        bail!("下载的文件校验不过（期望 {expected}，实际 {got}），已删掉；再点一次会重新下");
    }

    check_download_size(&part, asset)?;
    jp_setup::net::finish(&part, &dest)?;
    Ok(dest)
}

/// 更新器在这个进程里记住的东西。放在 `AppState` 里。
///
/// **为什么要记**：安装程序是一个要执行的 exe。如果「装哪个文件」由前端传进来，
/// 那么前端（或者任何能往 webview 里注入脚本的东西）就能让程序执行任意路径。
/// 所以只启动 `update_download` 这一轮亲手下好、校验过的那一个文件。
#[derive(Debug, Default)]
pub struct UpdateMemory {
    /// 最近一次 `update_check` 拿到的最新发布
    checked: std::sync::Mutex<Option<ReleaseView>>,
    downloaded: std::sync::Mutex<Option<Downloaded>>,
}

/// 下好并校验通过的安装包：路径 + 当时校验用的哈希。
#[derive(Debug, Clone)]
struct Downloaded {
    path: PathBuf,
    sha256: String,
}

impl UpdateMemory {
    pub fn clear(&self) {
        *self.checked.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *self.downloaded.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
    /// 记下这次检查拿到的最新发布。下载只从这里取资产。
    pub fn remember_check(&self, status: &UpdateStatus) {
        *self.checked.lock().unwrap_or_else(|e| e.into_inner()) = status.latest.clone();
    }

    /// 要下载的那个安装包：必须是刚才检查到的那一次发布，而且比 `current` 新。
    ///
    /// 前端只给一个版本号——用来确认用户点的就是界面上显示的那一版，
    /// 不是用来决定下什么。
    pub fn installer_for(&self, current: &str, version: &str) -> Result<AssetView> {
        let Some(release) = self.checked.lock().unwrap_or_else(|e| e.into_inner()).clone() else {
            bail!("还没有检查过更新：先检查更新，再下载");
        };
        let wanted = if release.build_id.is_some() { version.trim() } else { version.trim().trim_start_matches(['v', 'V']) };
        let identity = release.build_id.as_deref().unwrap_or(&release.version);
        if wanted != identity {
            bail!(
                "要下载的版本 {version} 不是刚才检查到的 {}；请重新检查更新",
                identity
            );
        }
        let allowed = if let Some(build_id) = &release.build_id {
            build_id != BUILD_ID && channels::not_older(current, &release.version)
        } else { is_newer(current, &release.version) };
        if !allowed {
            bail!(
                "{} 不比正在用的 {current} 新，拒绝降级或重装",
                release.version
            );
        }
        let Some(asset) = release.installer else {
            bail!("这次发布没有可直接安装的安装包，请到发布页手动下载");
        };
        // 地址还要落在这一版自己的 tag 下面：防的是接口返回里混进别的版本的文件
        let own_prefix = format!("{DOWNLOAD_PREFIX}{}/", release.tag);
        if !asset.url.starts_with(&own_prefix) {
            bail!("安装包地址不在 {} 这一版下面，已拒绝：{}", release.tag, asset.url);
        }
        Ok(asset)
    }

    /// 记下一个刚刚落盘、而且校验通过的安装包。
    pub fn remember_download(&self, path: PathBuf, sha256: String) {
        *self.downloaded.lock().unwrap_or_else(|e| e.into_inner()) = Some(Downloaded { path, sha256 });
    }

    /// 要拉起的那个安装包。没下载过就报错。
    ///
    /// **启动前再算一遍哈希**：缓存目录谁都能写，从下完到点「安装」之间
    /// 文件被换掉的话，这里拦住。
    pub fn installer_to_launch(&self) -> Result<PathBuf> {
        let Some(found) = self.downloaded.lock().unwrap_or_else(|e| e.into_inner()).clone() else {
            bail!("还没有下载好安装包：先检查更新、下载，校验通过之后才能安装");
        };
        if !verified(&found.path, &found.sha256) {
            bail!(
                "安装包下好之后被改动过（或者已经不在了），已拒绝启动：{}；请重新下载",
                found.path.display()
            );
        }
        Ok(found.path)
    }
}

/// 拉起安装程序时带的参数，见 [`launch_installer`]
pub const INSTALLER_ARGS: [&str; 3] = ["/P", "/UPDATE", "/R"];

/// 拉起安装程序。调用方随后退出应用——NSIS 要替换正在运行的 exe。
pub fn launch_installer(path: &Path) -> Result<()> {
    anyhow::ensure!(path.is_file(), "找不到安装包：{}", path.display());
    // 两条路（启动时自动更新、设置里的按钮）可能都走到这儿。拉起两个 NSIS 会互相抢文件，
    // 所以第二次就什么都不做——反正第一个已经在装了，应用马上要退出。
    if INSTALL_LAUNCHED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return Ok(());
    }
    // 带上 Tauri 安装程序（NSIS）的更新参数，和官方 updater 插件一样：
    // - `/P` 被动模式：只显示一个进度条，不问任何问题、跳过所有页面；
    // - `/UPDATE` 覆盖安装：不先卸载旧版（不弹「先卸载旧版本？」），快捷方式、开机自启保持原样；
    // - `/R` 装完自动重新打开应用。
    // 安装位置沿用上次的（安装程序自己从注册表读）。
    std::process::Command::new(path)
        .args(INSTALLER_ARGS)
        .spawn()
        .with_context(|| format!("启动安装程序失败：{}", path.display()))?;
    Ok(())
}

/// macOS：等应用（`pid`）退出，挂载 dmg，把里面的 .app 换到 `$3` 原来的位置，再打开。
///
/// * 先完整拷到旁边的 `.updating`，再两次 `mv` 换位：拷到一半失败时旧版原封不动；
///   第二次 `mv` 失败就把旧版挪回来。
/// * 下载是程序自己用 HTTPS 拿的，没有隔离属性；仍然顺手清一遍，免得旧的属性跟着被拷进来。
/// * 路径都走位置参数（`$1` `$2` `$3`），不拼进脚本文本：路径里有空格、引号也不会被当成命令。
/// * 过程写到 `~/Library/Logs/JPOP Corpus/update.log`，装失败时能看出卡在哪一步。
pub const MAC_INSTALL_SCRIPT: &str = r#"set -u
pid="$1"; dmg="$2"; app="$3"
log_dir="$HOME/Library/Logs/JPOP Corpus"; mkdir -p "$log_dir"
exec >>"$log_dir/update.log" 2>&1
echo "== $(date) update $app <- $dmg"
i=0; while kill -0 "$pid" 2>/dev/null; do i=$((i+1)); [ "$i" -gt 600 ] && { echo "app did not quit within 2 minutes, giving up"; exit 1; }; sleep 0.2; done
mnt=$(mktemp -d "${TMPDIR:-/tmp}/jpop-update.XXXXXX") || exit 1
if ! hdiutil attach -nobrowse -noautoopen -readonly -mountpoint "$mnt" "$dmg"; then echo "mount failed"; open "$app"; exit 1; fi
src=""; for candidate in "$mnt"/*.app; do [ -d "$candidate" ] && { src="$candidate"; break; }; done
staged="$app.updating"; old="$app.old"
arch=$(/usr/bin/uname -m)
ok=0
if [ -n "$src" ] && rm -rf "$staged" && ditto "$src" "$staged"; then
  # macOS ships file. Running lipo on a user machine can require developer tools.
  if /usr/bin/file -b "$staged/Contents/MacOS/JPCorpus" |
    /usr/bin/grep -Eq "Mach-O .*executable[[:space:]]+$arch([^[:alnum:]_]|$)"; then
    rm -rf "$old"
    if mv "$app" "$old"; then
      if mv "$staged" "$app"; then ok=1; rm -rf "$old"; else mv "$old" "$app"; fi
    fi
  else
    echo "package does not support $arch; reopening the current app"
  fi
fi
hdiutil detach -quiet "$mnt" || hdiutil detach -force -quiet "$mnt"
rmdir "$mnt" 2>/dev/null
rm -rf "$staged"
if [ "$ok" = 1 ]; then xattr -dr com.apple.quarantine "$app" 2>/dev/null; echo "replaced"; else echo "replace failed, kept the old app"; fi
open "$app"
"#;

/// 拉起 macOS 的替换脚本（见 [`MAC_INSTALL_SCRIPT`]）。调用方随后退出应用。
///
/// 退出之前先确认 .app 所在的目录写得进去：不然应用退了、脚本才发现换不了，
/// 用户只会看到程序「自己关掉又打开」。从 dmg 里直接运行、被系统随机挪到只读位置
/// （App Translocation）的都在这里拦住。
pub fn launch_mac_installer(dmg: &Path, app: &Path, pid: u32) -> Result<()> {
    anyhow::ensure!(cfg!(target_os = "macos"), "只有 macOS 客户端能这样安装");
    anyhow::ensure!(dmg.is_file(), "找不到安装包：{}", dmg.display());
    anyhow::ensure!(
        app.extension().is_some_and(|e| e == "app") && app.is_dir(),
        "当前程序不是一个 .app，不能自动替换：{}",
        app.display()
    );
    let app_text = app.to_string_lossy();
    anyhow::ensure!(
        !app_text.contains("/AppTranslocation/") && !app_text.starts_with("/Volumes/"),
        "程序是直接从下载位置或安装盘里运行的，换不了。请先把「JPOP Corpus」拖进「应用程序」文件夹，从那里打开后再更新"
    );
    let parent = app.parent().context("程序路径没有上级目录")?;
    let probe = parent.join(format!(".jpop-update-probe-{pid}"));
    std::fs::write(&probe, b"").with_context(|| {
        format!("{} 写不进去，没法替换程序；请确认当前用户有权限修改这个文件夹，或到发布页手动下载", parent.display())
    })?;
    let _ = std::fs::remove_file(&probe);
    if INSTALL_LAUNCHED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return Ok(());
    }
    let spawned = std::process::Command::new("/bin/sh")
        .args(["-c", MAC_INSTALL_SCRIPT, "jpop-update"])
        .arg(pid.to_string())
        .arg(dmg)
        .arg(app)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    if let Err(err) = spawned {
        INSTALL_LAUNCHED.store(false, std::sync::atomic::Ordering::SeqCst);
        return Err(err).context("启动替换脚本失败");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_release_downloads_fall_back_to_mirrors() {
        let api = format!("{API_BASE}/tags/debug");
        assert_eq!(candidates(&api), vec![api.clone()], "镜像对 API 一律 403，API 只直连");
        let asset = format!("{DOWNLOAD_PREFIX}debug/latest.json");
        let list = candidates(&asset);
        assert_eq!(list[0], asset, "直连永远排第一");
        assert_eq!(list.len(), 1 + GITHUB_MIRRORS.len());
        assert!(list[1..].iter().all(|url| url.ends_with(&asset)));
        assert!(!is_transport_failure(&ureq::Error::StatusCode(403)), "已经答复的不重试");
        assert!(is_transport_failure(&ureq::Error::ConnectionFailed));
    }
    use sha2::{Digest, Sha256};

    #[test]
    fn the_mac_dmg_is_picked_and_its_name_is_accepted() {
        let asset = |name: &str| AssetView { name: name.into(), size: 1, url: format!("{DOWNLOAD_PREFIX}v0.3.4/{name}"), sha256: None };
        let exe = asset("JPOP.Corpus.Tool_0.3.4_x64-setup.exe");
        let dmg = asset("JPOP.Corpus.Tool_0.3.4_macOS_arm64.dmg");
        let both = [exe.clone(), dmg.clone()];
        assert_eq!(pick_installer_for(&both, Platform::Windows), Some(exe));
        assert_eq!(pick_installer_for(&both, Platform::MacOS), Some(dmg));
        assert_eq!(pick_installer_for(&[asset("JPOP.Corpus.Tool_x_macOS_arm64.dmg")], Platform::MacOS), None);
        check_asset_name("JPOP.Corpus.Tool_0.3.4_macOS_arm64.dmg").unwrap();
        check_asset_name("JPOP.Corpus.Tool_0.3.4-debug_macOS_arm64.dmg").unwrap();
        assert!(check_asset_name("other.dmg").is_err());
        assert!(check_asset_name("../JPOP.Corpus.Tool_0.3.4_macOS_arm64.dmg").is_err());
    }

    /// 脚本只靠位置参数拿路径，文本里不该出现任何具体路径；替换失败要把旧版挪回来
    #[test]
    fn the_mac_script_takes_paths_as_arguments_and_restores_on_failure() {
        assert!(MAC_INSTALL_SCRIPT.contains(r#"pid="$1"; dmg="$2"; app="$3""#));
        assert!(MAC_INSTALL_SCRIPT.contains(r#"mv "$old" "$app""#));
        assert!(MAC_INSTALL_SCRIPT.contains("ditto"));
        assert!(!MAC_INSTALL_SCRIPT.contains("/Applications"));
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn the_mac_installer_refuses_to_run_elsewhere() {
        assert!(launch_mac_installer(Path::new("x.dmg"), Path::new("x.app"), 1).is_err());
    }

    fn fixture() -> Vec<u8> {
        std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../jp-app/tests/data/github-releases.json"),
        )
        .expect("缺少 tests/data/github-releases.json")
    }

    #[test]
    fn the_installer_updates_in_place_without_asking() {
        // 不带 /UPDATE 时 NSIS 会先弹「要先卸载旧版本吗」；不带 /P 会走完整的安装向导
        for flag in ["/P", "/UPDATE", "/R"] {
            assert!(INSTALLER_ARGS.contains(&flag), "缺 {flag}");
        }
    }

    #[test]
    fn a_higher_version_is_newer_and_anything_unparseable_is_not() {
        assert!(is_newer("0.2.2", "0.2.3"));
        assert!(is_newer("0.2.2", "v0.3.0"));
        assert!(is_newer("0.9.9", "1.0.0"));
        assert!(!is_newer("0.2.2", "0.2.2"));
        assert!(!is_newer("0.2.2", "v0.2.2"));
        assert!(!is_newer("0.2.3", "0.2.2"));
        // 认不出来的一律当没有新版：宁可不提示，也不要天天弹窗
        assert!(!is_newer("0.2.2", "nightly"));
        assert!(!is_newer("0.2.2", ""));
        assert!(!is_newer("开发版", "0.3.0"));
    }

    #[test]
    fn the_nsis_setup_is_the_one_we_install() {
        let msi = AssetView {
            name: "JPOP.Corpus.Tool_0.2.2_x64_en-US.msi".into(),
            size: 1,
            url: format!("{DOWNLOAD_PREFIX}v0.2.2/x.msi"),
            sha256: None,
        };
        let exe = AssetView {
            name: "JPOP.Corpus.Tool_0.2.2_x64-setup.exe".into(),
            size: 2,
            url: format!("{DOWNLOAD_PREFIX}v0.2.2/x.exe"),
            sha256: None,
        };
        let windows = |assets: &[AssetView]| pick_installer_for(assets, Platform::Windows);
        assert_eq!(windows(&[msi.clone(), exe.clone()]), Some(exe));
        assert_eq!(windows(&[msi]), None);
        assert_eq!(windows(&[]), None);
    }

    /// 要跑的是一个 exe，地址只认自己仓库那一个前缀。
    #[test]
    fn only_this_repos_release_downloads_are_accepted() {
        assert!(is_official_download_url(&format!("{DOWNLOAD_PREFIX}v0.2.2/setup.exe")));
        assert!(!is_official_download_url("https://example.com/setup.exe"));
        assert!(!is_official_download_url("http://github.com/Yisoragoto/jpop-corpus-tool/releases/download/v1/x.exe"));
        assert!(!is_official_download_url("https://github.com/someone-else/repo/releases/download/v1/x.exe"));
        assert!(!is_official_download_url(&format!("{DOWNLOAD_PREFIX}../../../etc/x.exe")));
    }

    /// 拿真实的接口返回对账，不是手捏的 JSON
    #[test]
    fn the_real_api_response_parses_into_what_the_page_shows() {
        let releases = parse_releases(&fixture()).unwrap();
        assert_eq!(releases.len(), 3);
        assert_eq!(releases[0].version, "0.2.2");
        assert_eq!(releases[1].version, "0.2.1");
        assert_eq!(releases[2].version, "0.2.0");
        assert!(releases[0].name.contains("0.2.2"));
        assert!(releases[0].notes.len() > 200, "发布说明没解析出来");
        assert!(releases[0].published_at.starts_with("2026-"));
        assert!(!releases[0].prerelease);

        // 这份记录里只有 Windows 安装包：macOS 上编译时没有能装的
        if Platform::CURRENT != Platform::Windows {
            assert!(releases[0].installer.is_none());
            return;
        }
        let installer = releases[0].installer.as_ref().expect("该有 setup.exe");
        assert!(installer.name.ends_with("-setup.exe"));
        assert!(installer.size > 1_000_000);
        assert_eq!(installer.sha256.as_deref().map(str::len), Some(64));
        assert!(is_official_download_url(&installer.url));
    }

    #[test]
    fn a_draft_or_odd_tag_is_skipped() {
        let json = serde_json::json!([
            { "tag_name": "v9.9.9", "draft": true, "assets": [] },
            { "tag_name": "nightly-2026-10-02", "draft": false, "assets": [] },
            { "tag_name": "v0.2.2", "draft": false, "assets": [] },
        ]);
        let releases = parse_releases(json.to_string().as_bytes()).unwrap();
        assert_eq!(releases.len(), 1);
        assert_eq!(releases[0].version, "0.2.2");
    }

    /// 接口里混进别的域名时，那个资产直接不要——而不是「下下来再说」
    #[test]
    fn an_asset_from_another_host_is_dropped() {
        let json = serde_json::json!([{
            "tag_name": "v0.3.0",
            "draft": false,
            "assets": [{
                "name": "JPOP.Corpus.Tool_0.3.0_x64-setup.exe",
                "size": 123,
                "browser_download_url": "https://cdn.example.com/evil-setup.exe",
                "digest": "sha256:00"
            }],
        }]);
        let releases = parse_releases(json.to_string().as_bytes()).unwrap();
        assert_eq!(releases.len(), 1);
        assert!(releases[0].installer.is_none(), "别的域名的资产不该被采纳");
    }

    #[test]
    fn a_download_to_a_foreign_url_is_refused_before_any_network_call() {
        let asset = AssetView {
            name: "evil.exe".into(),
            size: 1,
            url: "https://cdn.example.com/evil.exe".into(),
            sha256: Some("00".into()),
        };
        let dir = std::env::temp_dir().join(format!("jp-update-test-{}", std::process::id()));
        let err = download_installer(&asset, &dir, |_, _| {}).unwrap_err();
        assert!(format!("{err}").contains("已拒绝"), "{err}");
        assert!(!dir.join("evil.exe").exists());
    }

    /// 下载那条路的核心不变量：已经下好、校验得过的那一份直接用，不重下、不改名。
    #[test]
    fn an_already_downloaded_and_verified_file_is_reused() {
        let dir = std::env::temp_dir().join(format!(
            "jp-update-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let body = b"pretend this is an installer";
        let sha = format!("{:x}", Sha256::digest(body));
        let name = "JPOP.Corpus.Tool_9.9.9_x64-setup.exe";
        std::fs::write(dir.join(name), body).unwrap();

        let asset = AssetView {
            name: name.to_string(),
            size: body.len() as u64,
            // 地址必须是本仓库的，否则第一道关就挡了
            url: format!("{DOWNLOAD_PREFIX}v9.9.9/{name}"),
            sha256: Some(sha.clone()),
        };
        // 没有网也该成功：走的是「已经有了」那条
        let got = download_installer(&asset, &dir, |_, _| {}).unwrap();
        assert_eq!(got, dir.join(name));

        // 内容被改坏之后就不能再当成「已经有了」。这里不真下载（会连网），
        // 只验校验函数本身的判断。
        std::fs::write(dir.join(name), b"corrupted").unwrap();
        assert!(!verified(&dir.join(name), &sha));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 没下载过就没有可装的；下好之后文件被换掉也不能装
    #[test]
    fn only_the_file_this_process_downloaded_and_verified_can_be_launched() {
        let memory = UpdateMemory::default();
        let err = memory.installer_to_launch().unwrap_err();
        assert!(format!("{err}").contains("还没有下载好"), "{err}");

        let dir = std::env::temp_dir().join(format!("jp-update-memory-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("JPOP.Corpus.Tool_9.9.9_x64-setup.exe");
        let body = b"pretend this is an installer";
        std::fs::write(&path, body).unwrap();
        memory.remember_download(path.clone(), format!("{:x}", Sha256::digest(body)));
        assert_eq!(memory.installer_to_launch().unwrap(), path);

        std::fs::write(&path, b"swapped after download").unwrap();
        let err = memory.installer_to_launch().unwrap_err();
        assert!(format!("{err}").contains("被改动过"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn release(version: &str, name: &str) -> ReleaseView {
        ReleaseView {
            build_id: None,
            version: version.into(),
            tag: format!("v{version}"),
            name: version.into(),
            notes: String::new(),
            published_at: String::new(),
            url: String::new(),
            prerelease: false,
            installer: Some(AssetView {
                name: name.into(),
                size: 10,
                url: format!("{DOWNLOAD_PREFIX}v{version}/{name}"),
                sha256: Some("ab".repeat(32)),
            }),
        }
    }

    fn checked(memory: &UpdateMemory, current: &str, latest: ReleaseView) {
        memory.remember_check(&UpdateStatus {
            channel: Channel::Stable, build_id: BUILD_ID.into(), skipped: false, message: String::new(),
            current: current.into(),
            update_available: is_newer(current, &latest.version),
            latest: Some(latest),
        });
    }

    /// 下载什么由后端自己检查到的那一次发布决定：没检查过就不下
    #[test]
    fn nothing_is_downloaded_before_a_check() {
        let memory = UpdateMemory::default();
        let err = memory.installer_for("0.2.8", "0.2.9").unwrap_err();
        assert!(format!("{err}").contains("先检查更新"), "{err}");
    }

    /// 期望的哈希、地址都是检查时从 GitHub 拿到的那一份，调用方给不了
    #[test]
    fn the_asset_comes_from_the_check_not_from_the_caller() {
        let memory = UpdateMemory::default();
        let latest = release("0.2.9", "JPOP.Corpus.Tool_0.2.9_x64-setup.exe");
        checked(&memory, "0.2.8", latest.clone());
        let asset = memory.installer_for("0.2.8", "0.2.9").unwrap();
        assert_eq!(Some(asset), latest.installer);
        // 版本号对不上检查到的那一次：拒绝，而不是去拼一个地址
        let err = memory.installer_for("0.2.8", "0.3.0").unwrap_err();
        assert!(format!("{err}").contains("不是刚才检查到的"), "{err}");
    }

    /// 旧版本（或同一版本）的安装包一律不下：不然可以被降级到有漏洞的旧版
    #[test]
    fn an_older_or_equal_version_is_refused() {
        let memory = UpdateMemory::default();
        checked(&memory, "0.2.8", release("0.2.7", "JPOP.Corpus.Tool_0.2.7_x64-setup.exe"));
        let err = memory.installer_for("0.2.8", "0.2.7").unwrap_err();
        assert!(format!("{err}").contains("降级"), "{err}");
        checked(&memory, "0.2.8", release("0.2.8", "JPOP.Corpus.Tool_0.2.8_x64-setup.exe"));
        assert!(memory.installer_for("0.2.8", "0.2.8").is_err());
    }

    #[test]
    fn a_new_debug_build_of_the_same_version_can_be_downloaded_but_not_a_downgrade() {
        let memory = UpdateMemory::default();
        let mut candidate = release("0.3.3", "JPOP.Corpus.Tool_0.3.3-debug.exe");
        candidate.build_id = Some("new-debug-build".into());
        candidate.tag = "debug".into(); candidate.prerelease = true;
        candidate.installer.as_mut().unwrap().url = format!("{DOWNLOAD_PREFIX}debug/JPOP.Corpus.Tool_0.3.3-debug.exe");
        checked(&memory, "0.3.3", candidate);
        assert!(memory.installer_for("0.3.3", "new-debug-build").is_ok());
        assert!(memory.installer_for("0.3.3", "old-debug-build").is_err());
        assert!(memory.installer_for("0.4.0", "new-debug-build").is_err());
    }

    #[test]
    fn debug_size_mismatch_discards_even_a_hash_verified_cached_file() {
        let dir = std::env::temp_dir().join(format!("jp-debug-size-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let name = "JPOP.Corpus.Tool_0.3.3-debug.exe";
        std::fs::write(dir.join(name), b"abc").unwrap();
        let asset = AssetView { name: name.into(), url: format!("{DOWNLOAD_PREFIX}debug/{name}"), size: 4, sha256: Some(format!("{:x}", Sha256::digest(b"abc"))) };
        assert!(download_installer(&asset, &dir, |_, _| {}).unwrap_err().to_string().contains("大小"));
        assert!(!dir.join(name).exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 文件名会拼进缓存目录：带路径的、绝对路径的、不是 setup.exe 的，在碰网络之前就拒绝
    #[test]
    fn an_asset_name_with_a_path_in_it_is_refused_before_any_network_call() {
        for name in [
            r"..\..\evil-setup.exe",
            "../evil-setup.exe",
            r"C:\Windows\evil-setup.exe",
            "/tmp/evil-setup.exe",
            "sub/dir-setup.exe",
            "JPOP Corpus Tool-setup.exe",
            "JPOP.Corpus.Tool_0.2.9_x64.msi",
            "-setup.exe",
            "",
        ] {
            let asset = AssetView {
                name: name.into(),
                size: 1,
                url: format!("{DOWNLOAD_PREFIX}v0.2.9/x-setup.exe"),
                sha256: Some("00".repeat(32)),
            };
            let dir = std::env::temp_dir().join(format!("jp-update-name-{}", std::process::id()));
            let err = download_installer(&asset, &dir, |_, _| {}).unwrap_err();
            assert!(format!("{err}").contains("文件名"), "{name:?} 没被拒：{err}");
        }
        assert!(check_asset_name("JPOP.Corpus.Tool_0.2.8_x64-setup.exe").is_ok());
    }
}

/// 只接受本仓库 releases 页面，拒绝跳转伪装、查询串和路径穿越。
pub fn is_official(url: &str) -> bool {
    let base = "https://github.com/Yisoragoto/jpop-corpus-tool/releases";
    if url == base { return true; }
    url.strip_prefix(&format!("{base}/tag/")).is_some_and(|tag|
        !tag.is_empty() && !tag.contains("..") && tag.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_')))
}

#[cfg(test)]
mod page_tests {
    #[test]
    fn official_pages_only() {
        for url in ["https://github.com/Yisoragoto/jpop-corpus-tool/releases", "https://github.com/Yisoragoto/jpop-corpus-tool/releases/tag/v0.3.3", "https://github.com/Yisoragoto/jpop-corpus-tool/releases/tag/debug"] { assert!(super::is_official(url)); }
        for url in ["http://github.com/Yisoragoto/jpop-corpus-tool/releases", "https://github.com.evil.test/Yisoragoto/jpop-corpus-tool/releases", "https://github.com/Yisoragoto/jpop-corpus-tool/releases/tag/../evil", "https://github.com/Yisoragoto/jpop-corpus-tool/releases?redirect=evil", "https://github.com/Yisoragoto/jpop-corpus-tool/releases/tag/%2e%2e"] { assert!(!super::is_official(url)); }
    }
}

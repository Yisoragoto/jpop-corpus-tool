//! debug 是滚动包：版本相同也能有新构建；只有构建编号决定是否提醒，semver 只挡降级。
//!
//! 同一个 debug 发布里两个平台各有一份清单：Windows 读 `latest.json`（NSIS 安装包），
//! macOS 读 `latest-macos.json`（.dmg）。两边的构建编号是同一次 CI 算出来的同一个值。
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use super::{API_BASE, AssetView, Channel, DOWNLOAD_PREFIX, ReleaseView, UpdateStatus, is_newer, parse_release_for};

pub trait Transport { fn get(&self, url: &str) -> Result<Option<Vec<u8>>>; }
pub struct OfficialTransport;
impl Transport for OfficialTransport { fn get(&self, url: &str) -> Result<Option<Vec<u8>>> { super::get_optional(url) } }

/// 检查更新的是哪个客户端。决定 debug 读哪份清单、认哪种安装包文件名
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform { Windows, MacOS, MacOSIntel }

impl Platform {
    /// 编译成哪个平台就是哪个（jp-ffi 只在 macOS 客户端里用，Windows 客户端走 jp-app）
    pub const CURRENT: Platform = if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        Platform::MacOSIntel
    } else if cfg!(target_os = "macos") {
        Platform::MacOS
    } else {
        Platform::Windows
    };

    pub(super) fn mac_architectures(self) -> &'static [&'static str] {
        match self {
            Platform::Windows => &[],
            Platform::MacOS => &["universal", "arm64"],
            Platform::MacOSIntel => &["universal", "x86_64"],
        }
    }

    fn debug_manifest(self) -> &'static str {
        match self { Platform::Windows => "latest.json", Platform::MacOS | Platform::MacOSIntel => "latest-macos.json" }
    }
}

/// 按平台和架构识别 debug 安装包的文件名。
pub fn debug_asset_version_for(name: &str, platform: Platform) -> Option<&str> {
    if platform != Platform::Windows {
        return platform.mac_architectures().iter()
            .find_map(|arch| super::mac_asset_version(name, "-debug", arch));
    }
    let version = name.strip_prefix("JPOP.Corpus.Tool_")?.strip_suffix("-debug.exe")?;
    semver::Version::parse(version).ok()?;
    Some(version)
}

pub(super) fn not_older(current: &str, candidate: &str) -> bool {
    match (semver::Version::parse(current.trim_start_matches(['v', 'V'])), semver::Version::parse(candidate)) {
        (Ok(now), Ok(next)) => next >= now,
        _ => false,
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest { build_id: String, version: String, file: String, sha256: String, size: u64 }

/// API 给资产的 `digest`（`sha256:<hex>`），去掉前缀、转小写
fn asset_sha256(asset: &serde_json::Value) -> Option<String> {
    let hex = asset["digest"].as_str()?.strip_prefix("sha256:")?;
    (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit())).then(|| hex.to_ascii_lowercase())
}

fn debug(transport: &impl Transport, platform: Platform) -> Result<Option<ReleaseView>> {
    let Some(body) = transport.get(&format!("{API_BASE}/tags/debug"))? else { return Ok(None) };
    let release: serde_json::Value = serde_json::from_slice(&body).context("debug 发布信息不是有效 JSON")?;
    ensure!(release["tag_name"] == "debug" && release["prerelease"] == true && release["draft"] == false, "debug 发布必须是固定 tag 的非草稿预发布");
    let assets = release["assets"].as_array().context("debug 发布缺少资产列表")?;
    let prefix = format!("{DOWNLOAD_PREFIX}debug/");
    let name = platform.debug_manifest();
    let manifests: Vec<_> = assets.iter().filter(|a| a["name"] == name).collect();
    if platform != Platform::Windows && manifests.is_empty() {
        anyhow::bail!("debug 发布里还没有 macOS 构建（main 合入新提交后会自动构建；Windows 包先发出，macOS 包随后挂上），稍后再检查");
    }
    ensure!(manifests.len() == 1, "debug 发布缺少唯一的 {name}，不能安装");
    let url = manifests[0]["browser_download_url"].as_str().context("debug 清单缺少下载地址")?;
    ensure!(url == format!("{prefix}{name}"), "debug 清单地址不在本仓库的 debug 发布下");
    // 清单可能是经镜像拿到的（见 `GITHUB_MIRRORS`）：和 API 直连给的哈希逐字节对上才用
    let manifest_sha = asset_sha256(manifests[0]).with_context(|| format!("debug 发布没给 {name} 的校验值，不能安装"))?;
    let bytes = transport.get(url)?.with_context(|| format!("debug 的 {name} 不存在，不能安装"))?;
    {
        use sha2::Digest;
        let got = sha2::Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect::<String>();
        ensure!(got == manifest_sha, "下到的 {name} 和 GitHub 记录的校验值对不上，不能安装");
    }
    let manifest: Manifest = serde_json::from_slice(&bytes).with_context(|| format!("debug 的 {name} 缺少必要字段或格式损坏，不能安装"))?;
    ensure!(!manifest.build_id.is_empty() && manifest.build_id.len() <= 128 && manifest.build_id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')), "debug 构建编号无效，不能安装");
    ensure!(manifest.sha256.len() == 64 && manifest.sha256.bytes().all(|b| b.is_ascii_hexdigit()), "debug 缺少有效的 SHA-256，不能安装");
    ensure!(manifest.size > 0, "debug 清单里的安装包大小无效");
    if platform != Platform::Windows && debug_asset_version_for(&manifest.file, platform).is_none()
        && [Platform::MacOS, Platform::MacOSIntel].into_iter()
            .any(|mac| debug_asset_version_for(&manifest.file, mac).is_some())
    {
        anyhow::bail!("此版本没有适用于当前 Mac 架构的安装包");
    }
    ensure!(debug_asset_version_for(&manifest.file, platform) == Some(manifest.version.as_str()), "debug 清单版本与安装包文件名不一致");
    // 安装包会下到缓存目录，文件名要过那道检查
    super::check_asset_name(&manifest.file)?;
    let files: Vec<_> = assets.iter().filter(|a| a["name"].as_str() == Some(&manifest.file)).collect();
    ensure!(files.len() == 1, "debug 发布缺少清单指定的唯一安装包");
    let url = files[0]["browser_download_url"].as_str().context("debug 安装包缺少下载地址")?;
    ensure!(url == format!("{prefix}{}", manifest.file), "debug 安装包地址不在本仓库的 debug 发布下");
    ensure!(files[0]["size"].as_u64() == Some(manifest.size), "debug 发布资产大小与 latest.json 不一致");
    ensure!(asset_sha256(files[0]).as_deref() == Some(manifest.sha256.to_ascii_lowercase().as_str()), "debug 安装包的校验值和 GitHub 记录的对不上，不能安装");
    Ok(Some(ReleaseView {
        build_id: Some(manifest.build_id), version: manifest.version, tag: "debug".into(),
        name: "debug build".into(), notes: release["body"].as_str().unwrap_or("").into(),
        published_at: release["published_at"].as_str().unwrap_or("").into(),
        url: release["html_url"].as_str().unwrap_or("").into(), prerelease: true,
        installer: Some(AssetView { name: manifest.file, size: manifest.size, url: url.into(), sha256: Some(manifest.sha256.to_ascii_lowercase()) }),
    }))
}

fn stable(transport: &impl Transport, platform: Platform) -> Result<Option<ReleaseView>> {
    let Some(body) = transport.get(&format!("{API_BASE}/latest"))? else { return Ok(None) };
    let value = serde_json::from_slice(&body).context("正式版发布信息不是有效 JSON")?;
    Ok(parse_release_for(&value, platform).filter(|r| !r.prerelease && semver::Version::parse(&r.version).is_ok_and(|v| v.pre.is_empty())))
}

pub fn check_with(current: &str, build_id: &str, channel: Channel, transport: &impl Transport) -> Result<UpdateStatus> {
    check_on(Platform::CURRENT, current, build_id, channel, transport)
}

/// 同 [`check_with`]，平台显式给出（测试两个平台的 debug 清单用）
pub fn check_on(platform: Platform, current: &str, build_id: &str, channel: Channel, transport: &impl Transport) -> Result<UpdateStatus> {
    let (latest, effective) = match channel {
        Channel::Stable => (stable(transport, platform)?, Channel::Stable),
        Channel::Debug => match debug(transport, platform)? {
            Some(release) => (Some(release), Channel::Debug),
            None => (stable(transport, platform)?, Channel::Stable),
        },
    };
    let newer = latest.as_ref().is_some_and(|r| match effective {
        Channel::Stable => is_newer(current, &r.version),
        Channel::Debug => r.build_id.as_deref() != Some(build_id) && not_older(current, &r.version),
    });
    let missing_mac_installer = platform != Platform::Windows
        && newer && latest.as_ref().is_some_and(|r| r.installer.is_none());
    let update_available = newer && !missing_mac_installer;
    let message = if missing_mac_installer {
        "此版本没有适用于当前 Mac 架构的安装包".into()
    } else if effective == Channel::Stable && latest.as_ref().is_some_and(|r| is_newer(&r.version, current)) {
        "当前是 debug 版，正式版还没有更新".into()
    } else { String::new() };
    Ok(UpdateStatus { current: current.into(), build_id: build_id.into(), channel: effective, skipped: false, message, latest, update_available })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::VecDeque};
    use serde_json::{Value, json};

    struct Scripted(RefCell<VecDeque<(String, Option<Vec<u8>>)>>);
    impl Transport for Scripted {
        fn get(&self, url: &str) -> Result<Option<Vec<u8>>> {
            let (expected, reply) = self.0.borrow_mut().pop_front().expect("不该再发请求");
            assert_eq!(url, expected);
            Ok(reply)
        }
    }
    fn script(replies: Vec<(&str, Option<Value>)>) -> Scripted {
        Scripted(RefCell::new(replies.into_iter().map(|(url, v)| (url.to_string(), v.map(|v| serde_json::to_vec(&v).unwrap()))).collect()))
    }
    fn stable_body() -> Value { json!({"tag_name":"v0.3.3","draft":false,"prerelease":false,"assets":[]}) }
    fn debug_body() -> Value { json!({"tag_name":"debug","draft":false,"prerelease":true,"assets":[
        {"name":"latest.json","browser_download_url":format!("{DOWNLOAD_PREFIX}debug/latest.json")},
        {"name":"JPOP.Corpus.Tool_0.3.3-debug.exe","size":12,"digest":format!("sha256:{}", "ab".repeat(32)),"browser_download_url":format!("{DOWNLOAD_PREFIX}debug/JPOP.Corpus.Tool_0.3.3-debug.exe")}
    ]}) }
    fn manifest(id: &str) -> Value { json!({"buildId":id,"version":"0.3.3","file":"JPOP.Corpus.Tool_0.3.3-debug.exe","sha256":"ab".repeat(32),"size":12}) }
    /// 发布里清单那一项的 `digest` 按清单实际字节算好（GitHub 就是这么给的）；已经写了的不动
    fn sign(mut body: Value, name: &str, manifest: &Value) -> Value {
        use sha2::Digest;
        let digest = sha2::Sha256::digest(serde_json::to_vec(manifest).unwrap()).iter().map(|b| format!("{b:02x}")).collect::<String>();
        for asset in body["assets"].as_array_mut().unwrap() {
            if asset["name"] == name && asset.get("digest").is_none() {
                asset["digest"] = json!(format!("sha256:{digest}"));
            }
        }
        body
    }
    fn debug_script(body: Value, manifest: Value) -> Scripted {
        let body = sign(body, "latest.json", &manifest);
        script(vec![("https://api.github.com/repos/Yisoragoto/jpop-corpus-tool/releases/tags/debug", Some(body)),
            ("https://github.com/Yisoragoto/jpop-corpus-tool/releases/download/debug/latest.json", Some(manifest))])
    }

    #[test]
    fn stable_uses_latest_and_semver_and_never_accepts_prereleases() {
        let url = "https://api.github.com/repos/Yisoragoto/jpop-corpus-tool/releases/latest";
        let status = check_on(Platform::Windows, "0.3.2", "old", Channel::Stable, &script(vec![(url,Some(stable_body()))])).unwrap();
        assert!(status.update_available);
        for field in ["prerelease", "tag_name"] {
            let mut body = stable_body();
            body[field] = if field == "prerelease" { json!(true) } else { json!("v0.3.4-beta.1") };
            assert!(check_with("0.3.2", "old", Channel::Stable, &script(vec![(url,Some(body))])).unwrap().latest.is_none());
        }
    }
    #[test]
    fn debug_compares_build_ids_even_when_the_version_is_equal() {
        let w = Platform::Windows;
        assert!(check_on(w, "0.3.3", "old", Channel::Debug, &debug_script(debug_body(),manifest("new"))).unwrap().update_available);
        assert!(!check_on(w, "0.3.3", "new", Channel::Debug, &debug_script(debug_body(),manifest("new"))).unwrap().update_available);
        assert!(!check_on(w, "0.4.0", "old", Channel::Debug, &debug_script(debug_body(),manifest("new"))).unwrap().update_available);
    }

    const MAC_DMG: &str = "JPOP.Corpus.Tool_0.3.3-debug_macOS_arm64.dmg";
    fn debug_body_with_mac() -> Value {
        let mut body = debug_body();
        body["assets"].as_array_mut().unwrap().extend([
            json!({"name":"latest-macos.json","browser_download_url":format!("{DOWNLOAD_PREFIX}debug/latest-macos.json")}),
            json!({"name":MAC_DMG,"size":34,"digest":format!("sha256:{}", "cd".repeat(32)),"browser_download_url":format!("{DOWNLOAD_PREFIX}debug/{MAC_DMG}")}),
        ]);
        body
    }
    fn mac_manifest(id: &str) -> Value { json!({"buildId":id,"version":"0.3.3","file":MAC_DMG,"sha256":"cd".repeat(32),"size":34}) }
    fn mac_script(body: Value, manifest: Value) -> Scripted {
        let body = sign(body, "latest-macos.json", &manifest);
        script(vec![("https://api.github.com/repos/Yisoragoto/jpop-corpus-tool/releases/tags/debug", Some(body)),
            ("https://github.com/Yisoragoto/jpop-corpus-tool/releases/download/debug/latest-macos.json", Some(manifest))])
    }

    #[test]
    fn macos_reads_its_own_manifest_and_dmg_from_the_shared_debug_release() {
        let m = Platform::MacOS;
        let status = check_on(m, "0.3.3", "old", Channel::Debug, &mac_script(debug_body_with_mac(), mac_manifest("new"))).unwrap();
        assert!(status.update_available);
        assert_eq!(status.channel, Channel::Debug);
        let installer = status.latest.unwrap().installer.unwrap();
        assert_eq!(installer.name, MAC_DMG);
        assert_eq!(installer.size, 34);
        assert!(!check_on(m, "0.3.3", "new", Channel::Debug, &mac_script(debug_body_with_mac(), mac_manifest("new"))).unwrap().update_available,
            "同一次构建：不提醒");
        // Windows 客户端在同一个发布里仍只看 latest.json 和 exe
        let w = check_on(Platform::Windows, "0.3.3", "old", Channel::Debug, &debug_script(debug_body_with_mac(), manifest("new"))).unwrap();
        assert_eq!(w.latest.unwrap().installer.unwrap().name, "JPOP.Corpus.Tool_0.3.3-debug.exe");
    }

    #[test]
    fn intel_only_offers_compatible_mac_upgrades() {
        let latest = "https://api.github.com/repos/Yisoragoto/jpop-corpus-tool/releases/latest";
        let mut body = stable_body();
        let arm = "JPOP.Corpus.Tool_0.3.3_macOS_arm64.dmg";
        let universal = "JPOP.Corpus.Tool_0.3.3_macOS_universal.dmg";
        let asset = |name| json!({"name": name, "browser_download_url": format!("{DOWNLOAD_PREFIX}v0.3.3/{name}")});
        body["assets"] = json!([asset(arm)]);
        let check = |platform, body| check_on(platform, "0.3.2", "old", Channel::Stable,
            &script(vec![(latest, Some(body))])).unwrap();
        let intel = check(Platform::MacOSIntel, body.clone());
        assert!(!intel.update_available);
        assert!(!intel.message.is_empty());
        assert!(intel.latest.unwrap().installer.is_none());
        assert_eq!(check(Platform::MacOS, body.clone()).latest.unwrap().installer.unwrap().name, arm);
        body["assets"] = json!([asset(arm), asset(universal)]);
        for platform in [Platform::MacOS, Platform::MacOSIntel] {
            let status = check(platform, body.clone());
            assert!(status.update_available);
            assert_eq!(status.latest.unwrap().installer.unwrap().name, universal);
        }

        let intel = Platform::MacOSIntel;
        assert!(check_on(intel, "0.3.3", "old", Channel::Debug,
            &mac_script(debug_body_with_mac(), mac_manifest("new"))).is_err());
        let universal_debug = "JPOP.Corpus.Tool_0.3.3-debug_macOS_universal.dmg";
        let mut body = debug_body_with_mac();
        let asset = &mut body["assets"][3];
        asset["name"] = json!(universal_debug);
        asset["browser_download_url"] = json!(format!("{DOWNLOAD_PREFIX}debug/{universal_debug}"));
        let mut manifest = mac_manifest("new");
        manifest["file"] = json!(universal_debug);
        let status = check_on(intel, "0.3.3", "old", Channel::Debug, &mac_script(body, manifest)).unwrap();
        assert!(status.update_available);
        assert_eq!(status.latest.unwrap().installer.unwrap().name, universal_debug);
    }

    #[test]
    fn macos_rejects_a_windows_package_and_explains_a_missing_mac_build() {
        let m = Platform::MacOS;
        let mut wrong = mac_manifest("new"); wrong["file"] = json!("JPOP.Corpus.Tool_0.3.3-debug.exe");
        assert!(check_on(m, "0.3.3", "old", Channel::Debug, &mac_script(debug_body_with_mac(), wrong)).is_err(), "清单指向 exe：不认");
        let only_windows = script(vec![("https://api.github.com/repos/Yisoragoto/jpop-corpus-tool/releases/tags/debug", Some(debug_body()))]);
        let err = check_on(m, "0.3.3", "old", Channel::Debug, &only_windows).unwrap_err().to_string();
        assert!(err.contains("macOS"), "{err}");
        assert_eq!(debug_asset_version_for(MAC_DMG, m), Some("0.3.3"));
        assert_eq!(debug_asset_version_for(MAC_DMG, Platform::Windows), None);
    }
    #[test]
    fn debug_fails_closed_on_missing_manifest_hash_and_malformed_metadata() {
        let mut missing = debug_body(); missing["assets"] = json!([]);
        let transport = script(vec![("https://api.github.com/repos/Yisoragoto/jpop-corpus-tool/releases/tags/debug",Some(missing))]);
        let w = Platform::Windows;
        assert!(check_on(w, "0.3.2", "old", Channel::Debug, &transport).is_err());
        for field in ["sha256", "buildId", "file", "size"] {
            let mut bad = manifest("new"); bad.as_object_mut().unwrap().remove(field);
            assert!(check_on(w, "0.3.2", "old", Channel::Debug, &debug_script(debug_body(),bad)).is_err(), "缺 {field}");
        }
        let mut bad = manifest("new"); bad["sha256"] = json!("00");
        assert!(check_on(w, "0.3.2", "old", Channel::Debug, &debug_script(debug_body(),bad)).is_err());
    }
    #[test]
    fn a_manifest_or_installer_that_does_not_match_the_api_digest_is_refused() {
        let w = Platform::Windows;
        // 镜像给了一份被改过的清单：API 记的是原来那份的哈希
        let signed = sign(debug_body(), "latest.json", &manifest("new"));
        let mut tampered = manifest("new"); tampered["buildId"] = json!("evil");
        let transport = script(vec![("https://api.github.com/repos/Yisoragoto/jpop-corpus-tool/releases/tags/debug", Some(signed)),
            ("https://github.com/Yisoragoto/jpop-corpus-tool/releases/download/debug/latest.json", Some(tampered))]);
        let err = check_on(w, "0.3.3", "old", Channel::Debug, &transport).unwrap_err().to_string();
        assert!(err.contains("校验值对不上"), "{err}");
        // 清单里的安装包哈希和 API 记的不一样
        let mut other = manifest("new"); other["sha256"] = json!("ef".repeat(32));
        let err = check_on(w, "0.3.3", "old", Channel::Debug, &debug_script(debug_body(), other)).unwrap_err().to_string();
        assert!(err.contains("安装包的校验值"), "{err}");
        // API 没给清单的哈希：不装
        let mut unsigned = debug_body(); unsigned["assets"][0]["digest"] = json!(null);
        let transport = script(vec![("https://api.github.com/repos/Yisoragoto/jpop-corpus-tool/releases/tags/debug", Some(unsigned))]);
        assert!(check_on(w, "0.3.3", "old", Channel::Debug, &transport).is_err());
    }
    #[test]
    fn only_an_absent_debug_release_falls_back_to_stable() {
        let transport = script(vec![("https://api.github.com/repos/Yisoragoto/jpop-corpus-tool/releases/tags/debug",None),
            ("https://api.github.com/repos/Yisoragoto/jpop-corpus-tool/releases/latest",Some(stable_body()))]);
        let status = check_on(Platform::Windows, "0.3.2", "old", Channel::Debug, &transport).unwrap();
        assert_eq!(status.channel, Channel::Stable); assert!(status.update_available);
    }
    #[test]
    fn switching_to_stable_does_not_downgrade() {
        let transport = script(vec![("https://api.github.com/repos/Yisoragoto/jpop-corpus-tool/releases/latest",Some(stable_body()))]);
        let status = check_with("0.4.0", "debug-build", Channel::Stable, &transport).unwrap();
        assert!(!status.update_available); assert!(!status.message.is_empty());
    }
    #[test]
    fn local_build_identity_is_embedded() { assert!(!super::super::BUILD_ID.is_empty()); assert!(super::super::BUILD_ID.contains('-')); }
}

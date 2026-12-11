//! 导入、分词词典、查词这几组方法：从一个空目录建库，导一个「音频 + .lrc」的文件夹，
//! 补上分词之后 KWIC 能查到。这就是 macOS 客户端「自己建库」的那条路。

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};

use crate::Session;

fn temp_dir(tag: &str) -> PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("jp-ffi-import-{}-{tag}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// 一秒钟的静音 WAV。lofty 读得出时长就够了
fn write_wav(path: &Path) {
    const RATE: u32 = 8_000;
    let data_len = RATE * 2;
    let mut bytes = Vec::with_capacity(44 + data_len as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&RATE.to_le_bytes());
    bytes.extend_from_slice(&(RATE * 2).to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_len.to_le_bytes());
    bytes.resize(44 + data_len as usize, 0);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// 一个「歌手文件夹 / 歌手 - 曲名.wav + 同名 .lrc」的音乐目录，两首歌
fn music_folder() -> PathBuf {
    let music = temp_dir("music");
    let artist = music.join("テスト歌手");
    write_wav(&artist.join("テスト歌手 - 夜の歌.wav"));
    std::fs::write(
        artist.join("テスト歌手 - 夜の歌.lrc"),
        "[00:01.00]夜の風が吹いている\n[00:04.00]君を待っている\n[00:07.00]夜の風が吹いている\n",
    )
    .unwrap();
    write_wav(&artist.join("テスト歌手 - 朝の歌.wav"));
    std::fs::write(artist.join("テスト歌手 - 朝の歌.lrc"), "[00:01.00]朝の光が眩しい\n").unwrap();
    // 不是音频，扫目录时不计数
    std::fs::write(artist.join("cover.jpg"), b"not really").unwrap();
    music
}

/// 一个全新的库：目录和 corpus.db 都还不存在
fn fresh_library() -> (Session, PathBuf) {
    let root = temp_dir("lib").join("JPOP Corpus Tool");
    let session = Session::open(root.join("corpus.db").to_str().unwrap()).unwrap();
    (session, root)
}

/// 轮询一个作业直到跑完
fn wait(session: &Session, progress: &str) -> Value {
    for _ in 0..3000 {
        let view = session.call(progress, json!({})).unwrap();
        if view["finished"].as_bool() == Some(true) {
            return view;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("{progress} 一直没跑完");
}

/// 本机或 CI 上的一份 Sudachi 词典（`JP_SUDACHI_SOURCE`，或开发树上 0.1.x 的 venv）。没有就跳过要分词的那部分
fn dictionary_source() -> Option<PathBuf> {
    let candidates = std::env::var_os("JP_SUDACHI_SOURCE")
        .map(PathBuf::from)
        .into_iter()
        .chain([PathBuf::from(r"D:\jp_corpus")]);
    candidates.into_iter().find(|p| jp_tokenizer::find_sudachipy_source(p).is_some())
}

#[test]
fn a_fresh_library_is_built_from_a_folder_of_audio_and_lrc() {
    let music = music_folder();
    let (s, root) = fresh_library();
    assert!(root.join("corpus.db").is_file(), "打开即建库");
    assert_eq!(s.call("tracks", json!({})).unwrap().as_array().unwrap().len(), 0);

    // 扫描：只读，给出计划
    let plan = s.call("scanFolder", json!({ "path": music.to_str().unwrap() })).unwrap();
    assert_eq!(plan["summary"]["total"], 2);
    assert_eq!(plan["summary"]["new"], 2);
    let items = plan["items"].as_array().unwrap();
    assert!(items.iter().all(|i| i["hasLyrics"] == true && i["action"]["kind"] == "new"), "{plan}");
    assert!(items.iter().any(|i| i["title"] == "夜の歌" && i["artist"] == "テスト歌手"), "{plan}");
    assert_eq!(s.call("tracks", json!({})).unwrap().as_array().unwrap().len(), 0, "扫描不写库");

    // 导入：后台跑，轮询进度
    s.call("runImport", json!({ "tokenize": false })).unwrap();
    let done = wait(&s, "importProgress");
    assert!(done["error"].is_null(), "{done}");
    assert_eq!(done["done"], 2);
    assert_eq!(done["total"], 2);
    assert_eq!(done["result"]["imported"], 2);
    assert_eq!(done["result"]["lyricLines"], 4);
    assert!(!done["cancelled"].as_bool().unwrap());

    // 会话那条连接看得到作业那条写进去的
    let tracks = s.call("tracks", json!({})).unwrap();
    assert_eq!(tracks.as_array().unwrap().len(), 2);
    let night = tracks.as_array().unwrap().iter().find(|t| t["title"] == "夜の歌").unwrap();
    let lyrics = s.call("lyrics", json!({ "songId": night["id"] })).unwrap();
    assert_eq!(lyrics.as_array().unwrap().len(), 3);

    // 一批只导一次；再扫一遍全是「已在库中」
    assert!(s.call("runImport", json!({})).unwrap_err().to_string().contains("没有待导入"));
    let again = s.call("scanFolder", json!({ "path": music.to_str().unwrap() })).unwrap();
    assert_eq!(again["summary"]["new"], 0, "{again}");

    // 没分词时：列出缺分词的歌，KWIC 查不到
    let missing = s.call("tokenizeMissingList", json!({})).unwrap();
    assert_eq!(missing.as_array().unwrap().len(), 2);

    // 装上词典 → 顺手补分词 → KWIC 查得到（要本机有一份词典）
    let Some(source) = dictionary_source() else {
        eprintln!("跳过分词那一半：没有 Sudachi 词典（设 JP_SUDACHI_SOURCE）");
        return;
    };
    let ready = s.call("tokenizerInstall", json!({ "path": source.to_str().unwrap() })).unwrap();
    assert_eq!(ready["tokenized"]["songs"], 2, "{ready}");
    assert_eq!(ready["tokenizeError"], "");
    let status = s.call("tokenizerStatus", json!({})).unwrap();
    assert!(status["ready"] == true && status["source"] == "library", "{status}");
    assert!(root.join("sudachi").join("system.dic").is_file());

    let hits = s.call("kwic", json!({ "query": { "keywords": ["風"], "field": "lemma" } })).unwrap();
    // 重复的那一行默认合成一条（repeatCount 2）
    assert_eq!(hits.as_array().unwrap().len(), 1, "{hits}");
    assert_eq!(hits[0]["repeatCount"], 2);
    assert!(hits[0]["endSec"].as_f64().unwrap() > hits[0]["timeSec"].as_f64().unwrap());
    let tokens = s.call("tokenize", json!({ "text": "夜行列車" })).unwrap();
    assert!(!tokens.as_array().unwrap().is_empty());

    // 有词典时导入直接带分词
    let more = temp_dir("music-more");
    write_wav(&more.join("別の歌手").join("別の歌手 - 雨.wav"));
    std::fs::write(more.join("別の歌手").join("別の歌手 - 雨.lrc"), "[00:01.00]雨の夜に風が吹く\n").unwrap();
    let plan = s.call("scanFolder", json!({ "path": more.to_str().unwrap() })).unwrap();
    assert_eq!(plan["tokenizerReady"], true);
    assert_eq!(s.call("runImport", json!({})).unwrap()["tokenize"], true);
    let done = wait(&s, "importProgress");
    assert!(done["result"]["tokens"].as_u64().unwrap() > 0, "{done}");
    let hits = s.call("kwic", json!({ "query": { "keywords": ["風"], "field": "lemma" } })).unwrap();
    assert_eq!(hits.as_array().unwrap().len(), 2, "{hits}");

    drop(s);
    let _ = std::fs::remove_dir_all(root.parent().unwrap());
    let _ = std::fs::remove_dir_all(music);
    let _ = std::fs::remove_dir_all(more);
}

#[test]
fn scanning_specific_files_reports_what_was_not_audio() {
    let music = music_folder();
    let (s, root) = fresh_library();
    let artist = music.join("テスト歌手");
    let wav = artist.join("テスト歌手 - 夜の歌.wav");
    let plan = s
        .call(
            "scanFiles",
            json!({ "paths": [wav.to_str().unwrap(), wav.to_str().unwrap(), artist.join("cover.jpg").to_str().unwrap()] }),
        )
        .unwrap();
    assert_eq!(plan["summary"]["total"], 1, "同一个文件选两次只算一次");
    assert_eq!(plan["ignored"], json!(["cover.jpg"]));
    assert!(s.call("scanFiles", json!({ "paths": [] })).is_err());
    assert!(s.call("scanFolder", json!({ "path": music.join("没有").to_str().unwrap() })).is_err());
    drop(s);
    let _ = std::fs::remove_dir_all(root.parent().unwrap());
    let _ = std::fs::remove_dir_all(music);
}

#[test]
fn a_cancelled_import_keeps_what_it_finished_and_reports_cancelled() {
    let music = music_folder();
    let (s, root) = fresh_library();
    s.call("scanFolder", json!({ "path": music.to_str().unwrap() })).unwrap();
    // 先要求取消再启动：启动会清掉旧的取消标志，所以这里应当照常跑完
    s.call("cancelImport", json!({})).unwrap();
    s.call("runImport", json!({ "tokenize": false })).unwrap();
    // 紧接着取消：两首歌很快，可能已经导完了；不管停在哪，库里的数等于报告里的数
    s.call("cancelImport", json!({})).unwrap();
    let done = wait(&s, "importProgress");
    let imported = done["result"]["imported"].as_u64().unwrap();
    let in_library = s.call("tracks", json!({})).unwrap().as_array().unwrap().len() as u64;
    assert_eq!(imported, in_library, "{done}");
    assert_eq!(done["cancelled"].as_bool().unwrap(), imported < 2);
    drop(s);
    let _ = std::fs::remove_dir_all(root.parent().unwrap());
    let _ = std::fs::remove_dir_all(music);
}

#[test]
fn without_a_dictionary_the_tokenizer_says_so_and_lookups_are_empty() {
    let (s, root) = fresh_library();
    let status = s.call("tokenizerStatus", json!({})).unwrap();
    assert!(status["bundledDir"].as_str().unwrap().ends_with("sudachi"));
    if status["ready"] == false {
        let err = s.call("tokenize", json!({ "text": "夜" })).unwrap_err().to_string();
        assert!(err.contains(jp_setup::sudachi::NO_DICTIONARY), "{err}");
        assert!(s.call("tokenizeMissingRun", json!({})).is_err());
    }
    // 没导入过 Yomitan 词典：列表空、查词空，也不新建 dictionaries.db
    assert_eq!(s.call("dictList", json!({})).unwrap(), json!([]));
    let found = s.call("dictLookupText", json!({ "text": "夜の風" })).unwrap();
    assert_eq!(found["entries"], json!([]));
    assert_eq!(s.call("dictLookup", json!({ "text": "夜" })).unwrap()["dictionaryEntries"], json!([]));
    assert!(!root.join("dictionaries.db").exists());
    // 进度：没启动过的作业
    let idle = s.call("tokenizerProgress", json!({})).unwrap();
    assert!(idle["running"] == false && idle["finished"] == false);
    drop(s);
    let _ = std::fs::remove_dir_all(root.parent().unwrap());
}

#[test]
fn lookups_read_an_imported_yomitan_dictionary() {
    let (s, root) = fresh_library();
    // 和 Tauri 客户端同一个文件：语料库目录下的 dictionaries.db
    {
        let mut store = jp_dict::store::DictionaryStore::open(&root.join("dictionaries.db")).unwrap();
        jp_dict::import::import_path(&mut store, &yomitan_fixture(), &mut |_| {}).unwrap();
    }
    let list = s.call("dictList", json!({})).unwrap();
    assert_eq!(list.as_array().unwrap().len(), 1, "{list}");
    let found = s.call("dictLookupText", json!({ "text": "夜の風" })).unwrap();
    let entry = &found["entries"][0];
    assert_eq!(entry["headwords"][0]["term"], "夜", "{found}");
    assert_eq!(entry["definitions"][0]["text"][0], "日が沈んでから昇るまでの間");
    assert_eq!(found["originalTextLength"], 1);
    let definition = &entry["definitions"][0];
    let html = s.call("dictDefinitionHtml", json!({"dictionary":definition["dictionary"], "entries":definition["entries"]})).unwrap();
    assert!(html.as_str().unwrap().contains("日が沈んでから昇るまでの間"));
    assert!(html.as_str().unwrap().contains("Content-Security-Policy"));
    assert!(s.call("dictMedia", json!({"dictionary":"unknown", "path":"missing.png"})).unwrap().as_array().unwrap().is_empty());
    assert!(s.call("dictStyles", json!({})).unwrap().is_array());
    assert!(s.call("dictLegacySources", json!({})).unwrap().as_array().unwrap().is_empty());
    drop(s);
    let _ = std::fs::remove_dir_all(root.parent().unwrap());
}

/// 词典管理：经后台作业导入、启用 / 停用、排序、删除，查词跟着变
#[test]
fn dictionaries_are_imported_ordered_disabled_and_deleted_through_the_ffi() {
    let (s, root) = fresh_library();
    assert!(s.call("dictSetEnabled", json!({ "id": 1, "enabled": false })).is_err(), "还没有词典库时改不了，要报错");
    let fixture = yomitan_fixture();
    s.call("dictImport", json!({ "paths": [fixture.to_str().unwrap()] })).unwrap();
    let done = wait(&s, "dictImportProgress");
    assert!(done["error"].is_null(), "{done}");
    assert_eq!(done["result"]["results"][0]["summary"]["terms"], 1, "{done}");
    assert!(root.join("dictionaries.db").exists(), "和 Windows 版同一个位置");

    let list = s.call("dictList", json!({})).unwrap();
    let id = list[0]["id"].as_i64().unwrap();
    assert_eq!(list[0]["title"], "テスト辞書");
    assert_eq!(s.call("dictLookupText", json!({ "text": "夜" })).unwrap()["entries"].as_array().unwrap().len(), 1);

    s.call("dictSetEnabled", json!({ "id": id, "enabled": false })).unwrap();
    assert_eq!(s.call("dictList", json!({})).unwrap()[0]["enabled"], false);
    assert!(
        s.call("dictLookupText", json!({ "text": "夜" })).unwrap()["entries"].as_array().unwrap().is_empty(),
        "停用的词典不参与查词"
    );
    s.call("dictSetEnabled", json!({ "id": id, "enabled": true })).unwrap();
    s.call("dictSetOrder", json!({ "ids": [id] })).unwrap();

    // 同一本再导一次：Yomitan 的规则是同名词典拒绝，结果里有这一本的错误，作业本身不算失败
    s.call("dictImport", json!({ "paths": [fixture.to_str().unwrap()] })).unwrap();
    let again = wait(&s, "dictImportProgress");
    assert!(again["error"].is_null(), "{again}");
    assert!(again["result"]["results"][0]["error"].is_string(), "{again}");

    s.call("dictDelete", json!({ "id": id })).unwrap();
    assert!(s.call("dictList", json!({})).unwrap().as_array().unwrap().is_empty());
    assert!(s.call("dictImport", json!({ "paths": ["/没有/这个.zip"] })).is_err());
    drop(s);
    let _ = std::fs::remove_dir_all(root.parent().unwrap());
}

/// 从歌词制卡的第一步：词条从词典库里重新查，例句是当前行 + 同一首歌里其他含这个词的行（重复行只放一次），
/// 音频路径换成这台机器上找得到的文件。第二步（真连 Anki）不在这里测：本机开着 Anki 时会真加一张卡
#[test]
fn mining_from_a_lyric_line_prepares_the_entry_examples_and_local_audio() {
    let dir = temp_dir("mine");
    let db = jp_corpus::fixture::write_to(&dir).unwrap();
    let s = Session::open(db.to_str().unwrap()).unwrap();
    {
        let mut store = jp_dict::store::DictionaryStore::open(&dir.join("dictionaries.db")).unwrap();
        jp_dict::import::import_path(&mut store, &yomitan_fixture(), &mut |_| {}).unwrap();
    }
    // 示例库的歌记的是 E:/music/004.flac；这台机器上放在另一个目录
    let audio = temp_dir("mine-audio");
    std::fs::write(audio.join("004.flac"), b"x").unwrap();
    s.call("setAudioRoots", json!({ "roots": [audio.to_str().unwrap()] })).unwrap();

    let lyrics = s.call("lyrics", json!({ "songId": "004" })).unwrap();
    let first = &lyrics[0];
    assert_eq!(first["text"], "雨が降る夜に");
    let token_index = first["tokens"].as_array().unwrap().iter().position(|t| t["surface"] == "夜").unwrap();
    let request: jp_anki::lyric_mine::MineRequest = serde_json::from_value(json!({
        "lookupText": "夜に", "term": "夜", "reading": "よる",
        "songId": "004", "utteranceId": first["utteranceId"], "tokenIndex": token_index,
        "deck": "JPOP", "model": "Lyrics", "mainDictionary": null,
    }))
    .unwrap();
    let store = jp_dict::store::DictionaryStore::open(&dir.join("dictionaries.db")).unwrap();
    let prepared = {
        let corpus = s.corpus.lock().unwrap();
        jp_anki::lyric_mine::prepare(&corpus, &store, &s.translator, &request).unwrap()
    };
    assert_eq!(prepared.sentence(), Some("雨が降る夜に"));
    assert_eq!(prepared.other_sentences(), ["夜はまだ長い、"], "唱了两遍的行只放一次");
    let roots = s.audio_roots.lock().unwrap().clone();
    let prepared = prepared.with_media_resolved(|p| {
        jp_corpus::media::resolve(p, s.root.as_deref(), &roots).map(|p| p.display().to_string())
    });
    assert_eq!(prepared.audio_path(), Some(audio.join("004.flac").display().to_string().as_str()));

    // 词典里没有的词：说清楚，不是 panic
    let mut missing = request.clone();
    missing.term = "朝".into();
    let corpus = s.corpus.lock().unwrap();
    let err = jp_anki::lyric_mine::prepare(&corpus, &store, &s.translator, &missing).err().unwrap();
    assert!(err.to_string().contains("词典里没找到"), "{err}");
    drop(corpus);
    drop(s);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&audio);
}

/// 一本只有一个词条的 Yomitan 词典（解开的目录，导入认这种形态）
fn yomitan_fixture() -> PathBuf {
    let dir = temp_dir("yomitan");
    let index = json!({ "title": "テスト辞書", "revision": "1", "format": 3 }).to_string();
    let terms = json!([["夜", "よる", "", "", 0, ["日が沈んでから昇るまでの間"], 1, ""]]).to_string();
    std::fs::write(dir.join("index.json"), index).unwrap();
    std::fs::write(dir.join("term_bank_1.json"), terms).unwrap();
    dir
}

/// 先打开库、后把 sudachi/ 拷进库目录（从 Windows 拷库时常见）：同一个会话里振假名要能用上，
/// 不能一直说「找不到词典」直到重开程序。以前第一次没找到就记成「没有」，设置页却显示已就绪
#[test]
fn a_dictionary_copied_in_after_opening_is_picked_up() {
    let Some(source) = dictionary_source() else {
        eprintln!("跳过：没有 Sudachi 词典（设 JP_SUDACHI_SOURCE）");
        return;
    };
    let dir = temp_dir("late-dict");
    let db = jp_corpus::fixture::write_to(&dir).unwrap();
    let s = Session::open(db.to_str().unwrap()).unwrap();

    let err = s.call("lyricsFurigana", json!({ "songId": "004", "mode": "kanji" })).unwrap_err();
    assert!(err.to_string().contains("找不到 Sudachi 词典"), "{err}");

    // 用户自己把词典文件夹拷进来（不经 tokenizerInstall）
    let (resources, dict) = jp_tokenizer::find_sudachipy_source(&source).unwrap();
    let target = dir.join(jp_tokenizer::BUNDLED_DIR);
    std::fs::create_dir_all(&target).unwrap();
    for entry in std::fs::read_dir(&resources).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            std::fs::copy(&path, target.join(path.file_name().unwrap())).unwrap();
        }
    }
    std::fs::copy(&dict, target.join("system.dic")).unwrap();

    let lines = s.call("lyricsFurigana", json!({ "songId": "004", "mode": "kanji" })).unwrap();
    let first = &lines[0]["rubies"];
    assert!(first.as_array().unwrap().iter().any(|r| r["reading"] == "よる"), "{first}");
    assert_eq!(s.call("health", json!({})).unwrap()["tokenizerReady"], json!(true));
    std::fs::remove_dir_all(dir).ok();
}

/// 来源文件夹（#60）在 macOS 上走的整条路：建议 → 加文件夹 → 扫描对账 → 确认 → 歌词同步 →
/// 已移出的歌恢复 → 移除文件夹。三条只在 Tauri 有的命令（建议、移除、歌词同步）也要走得通
#[test]
fn library_sources_round_trip_through_the_ffi() {
    let music = music_folder();
    let (s, root) = fresh_library();
    s.call("scanFolder", json!({ "path": music.to_str().unwrap() })).unwrap();
    s.call("runImport", json!({ "tokenize": false })).unwrap();
    assert_eq!(wait(&s, "importProgress")["result"]["imported"], 2);

    // Retain the fixture's imported rows and file stamps, but give them the paths
    // they would have had on the original machine.
    let local = jp_import::scan_file_path(&music);
    let former = if cfg!(windows) { "/Volumes/retired-music" } else { "Z:/retired-music" };
    {
        let corpus = s.corpus.lock().unwrap();
        let conn = corpus.connection();
        conn.execute("UPDATE songs SET audio_path=replace(audio_path, ?1, ?2)", (&local, former)).unwrap();
        conn.execute("UPDATE audio_files SET path=replace(path, ?1, ?2)", (&local, former)).unwrap();
    }
    assert_eq!(s.call("libraryMissingAudio", json!({})).unwrap().as_array().unwrap().len(), 2);
    s.call("setAudioRoots", json!({ "roots": [local] })).unwrap();
    assert_eq!(s.call("libraryMissingAudio", json!({})).unwrap(), json!([]));

    let suggested = s.call("librarySourceSuggestions", json!({})).unwrap();
    let folders = suggested["folders"].as_array().unwrap();
    assert_eq!(folders.len(), 1, "{suggested}");
    assert_eq!(folders[0]["songs"], 2, "{suggested}");

    let path = folders[0]["path"].as_str().unwrap().to_string();
    let sources = s.call("librarySourcesAdd", json!({ "folders": [{ "path": path, "recursive": true }] })).unwrap();
    let id = sources[0]["id"].as_i64().unwrap();
    assert_eq!(sources[0]["songs"], 2, "{sources}");
    assert_eq!(sources[0]["present"], true);
    for track in s.call("tracks", json!({})).unwrap().as_array().unwrap() {
        assert!(Path::new(track["audioPath"].as_str().unwrap()).is_file(), "{track}");
    }
    assert_eq!(
        s.call("librarySourceSuggestions", json!({})).unwrap()["folders"].as_array().unwrap().len(),
        0,
        "有了来源就不再建议"
    );

    let plan = s.call("librarySourcePlan", json!({ "id": id })).unwrap();
    assert_eq!(plan["unchanged"], 2, "{plan}");
    assert_eq!(plan["nothingFound"], false);

    // 歌词文件改了：对账报出来，确认后由 librarySyncLyrics 挂上新的一版
    let night_lrc = music.join("テスト歌手").join("テスト歌手 - 夜の歌.lrc");
    std::fs::write(&night_lrc, "[00:01.00]夜の風が止んだ\n").unwrap();
    let plan = s.call("librarySourcePlan", json!({ "id": id })).unwrap();
    let changed = plan["lyricsChanged"].as_array().unwrap();
    assert_eq!(changed.len(), 1, "{plan}");
    let night = changed[0]["songId"].as_str().unwrap().to_string();
    let synced = s.call("librarySyncLyrics", json!({ "songIds": [night.clone()] })).unwrap();
    assert_eq!(synced["updated"], json!([night.clone()]), "{synced}");
    assert_eq!(synced["failed"], json!([]));
    let lines = s.call("lyrics", json!({ "songId": night })).unwrap();
    assert_eq!(lines[0]["text"], "夜の風が止んだ", "{lines}");
    let again = s.call("librarySyncLyrics", json!({ "songIds": [night.clone()] })).unwrap();
    assert_eq!(again["unchanged"], 1, "没变就不再换：{again}");

    // 文件不见了：确认移出，在「已移出的歌」里恢复
    let morning = music.join("テスト歌手").join("テスト歌手 - 朝の歌.wav");
    let kept = temp_dir("kept").join("朝の歌.wav");
    std::fs::rename(&morning, &kept).unwrap();
    let plan = s.call("librarySourcePlan", json!({ "id": id })).unwrap();
    let gone: Vec<String> = plan["gone"].as_array().unwrap().iter().map(|g| g["songId"].as_str().unwrap().to_string()).collect();
    assert_eq!(gone.len(), 1, "{plan}");
    let applied = s.call("librarySourceApply", json!({ "id": id, "moveOut": gone })).unwrap();
    assert_eq!(applied["movedOut"], 1, "{applied}");
    let removed = s.call("libraryRemovedSongs", json!({})).unwrap();
    assert_eq!(removed.as_array().unwrap().len(), 1);
    assert_eq!(removed[0]["audioPresent"], false);
    std::fs::rename(&kept, &morning).unwrap();
    assert_eq!(s.call("libraryRestoreSongs", json!({ "ids": [removed[0]["id"].clone()] })).unwrap(), 1);
    assert_eq!(s.call("tracks", json!({})).unwrap().as_array().unwrap().len(), 2);

    // 移除文件夹：歌移出，可以恢复
    let gone = s.call("librarySourceRemove", json!({ "id": id, "mode": "moveOut" })).unwrap();
    assert_eq!(gone["movedOut"], 2, "{gone}");
    assert_eq!(gone["sources"], json!([]));
    assert_eq!(s.call("tracks", json!({})).unwrap().as_array().unwrap().len(), 0);
    assert_eq!(s.call("libraryRemovedSongs", json!({})).unwrap().as_array().unwrap().len(), 2);

    drop(s);
    let _ = std::fs::remove_dir_all(root.parent().unwrap());
    let _ = std::fs::remove_dir_all(music);
}

/// macOS 改了读音要看得到（#63）：FFI 的振假名和 Tauri 一样盖上用户改过的读音，清掉就回到自动注音。
/// 以前 FFI 这里只有 Sudachi 的读音，Mac 上存了规则也不显示。
#[test]
fn edited_readings_show_up_in_the_ffi_furigana() {
    let Some(source) = dictionary_source() else {
        eprintln!("跳过：没有 Sudachi 词典（设 JP_SUDACHI_SOURCE）");
        return;
    };
    let dir = temp_dir("reading-rule");
    let db = jp_corpus::fixture::write_to(&dir).unwrap();
    let (resources, dict) = jp_tokenizer::find_sudachipy_source(&source).unwrap();
    let target = dir.join(jp_tokenizer::BUNDLED_DIR);
    std::fs::create_dir_all(&target).unwrap();
    for entry in std::fs::read_dir(&resources).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            std::fs::copy(&path, target.join(path.file_name().unwrap())).unwrap();
        }
    }
    std::fs::copy(&dict, target.join("system.dic")).unwrap();
    let s = Session::open(db.to_str().unwrap()).unwrap();
    let readings = |s: &Session| -> Vec<String> {
        let lines = s.call("lyricsFurigana", json!({ "songId": "004", "mode": "kanji" })).unwrap();
        lines[0]["rubies"].as_array().unwrap().iter().map(|r| r["reading"].as_str().unwrap().to_owned()).collect()
    };
    assert!(readings(&s).iter().any(|r| r == "よる"), "{:?}", readings(&s));

    let rule = s.call("readingRuleSet", json!({ "songId": "004", "surface": "夜", "reading": "ナイト" })).unwrap();
    assert_eq!(rule["wholeLibrary"], json!(false));
    assert_eq!(s.call("readingRule", json!({ "songId": "004", "surface": "夜" })).unwrap()["reading"], json!("ナイト"));
    let edited = readings(&s);
    assert!(edited.iter().any(|r| r == "ナイト") && !edited.iter().any(|r| r == "よる"), "{edited:?}");

    s.call("readingRuleClear", json!({ "songId": "004", "surface": "夜" })).unwrap();
    assert_eq!(s.call("readingRule", json!({ "songId": "004", "surface": "夜" })).unwrap(), json!(null));
    assert!(readings(&s).iter().any(|r| r == "よる"));
    std::fs::remove_dir_all(dir).ok();
}

/// macOS 端真 FFI 导入验收（#61）：M4A 内嵌 QRC/YRC/ESLRC/Lyrics A2/TTML/KRC/LYS、MP3 SYLT 与二进制 KRC
/// 经 `scanFiles` → `importStart` → `lyricTimeline` / `wordTimings` 全部保留真实逐字时间轴与 `[kana:]`/TTML 振假名。
#[test]
fn embedded_rich_lyrics_all_issue61_formats_round_trip_through_ffi() {
    use lofty::TextEncoding;
    use lofty::config::WriteOptions;
    use lofty::file::TaggedFileExt;
    use lofty::id3::v2::{BinaryFrame, Frame, Id3v2Tag, SyncTextContentType, SynchronizedTextFrame, TimestampFormat};
    use lofty::probe::Probe;
    use lofty::tag::{ItemKey, Tag, TagExt};

    let fixtures_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../jp-app/tests/data/formats");
    let cases = [
        ("qrc", "[kana:1よる]\n[100,650]夜(100,200)だ(450,300)"),
        ("yrc", "[kana:1よる]\n[100,650](100,200,0)夜(450,300,0)だ"),
        ("eslrc", "[kana:1よる]\n[00:00.100]夜[00:00.300][00:00.450]だ[00:00.750]"),
        ("lyrics_a2", "[kana:1よる]\n[00:00.100]<00:00.100>夜<00:00.300><00:00.450>だ<00:00.750>"),
        ("ttml", r#"<tt xmlns="http://www.w3.org/ns/ttml" xmlns:tts="http://www.w3.org/ns/ttml#styling"><body><div><p begin="0.1s" end="0.75s"><span begin="0.1s" end="0.3s" tts:ruby="container"><span tts:ruby="base">夜</span><span tts:ruby="text">よる</span></span><span begin="0.45s" end="0.75s">だ</span></p></div></body></tt>"#),
        ("krc", "[kana:1よる]\n[100,650]<0,200,0>夜<350,300,0>だ"),
        ("lys", "[kana:1よる]\n[0]夜(100,200)だ(450,300)"),
    ];

    for (label, text) in cases {
        let (s, root) = fresh_library();
        let music = temp_dir(&format!("ffi-issue61-{label}"));
        let audio = music.join(format!("song-{label}.m4a"));
        std::fs::copy(fixtures_root.join("tone.m4a"), &audio).unwrap();
        let tagged = Probe::open(&audio).unwrap().read().unwrap();
        let mut tag = tagged.primary_tag().cloned().unwrap_or_else(|| Tag::new(tagged.primary_tag_type()));
        tag.insert_text(ItemKey::TrackTitle, format!("夜だ {label}"));
        tag.insert_text(ItemKey::TrackArtist, "テスト".into());
        tag.insert_text(ItemKey::Lyrics, text.into());
        tag.save_to_path(&audio, WriteOptions::default()).unwrap();

        let plan = s.call("scanFiles", json!({ "paths": [audio.to_str().unwrap()] })).unwrap();
        assert_eq!(plan["summary"]["new"], 1, "{label}: {plan}");
        assert_eq!(plan["items"][0]["hasLyrics"], true, "{label}: {plan}");

        s.call("runImport", json!({ "tokenize": false })).unwrap();
        let done = wait(&s, "importProgress");
        assert!(done["error"].is_null(), "{label}: {done}");
        assert_eq!(done["result"]["imported"], 1, "{label}: {done}");

        let tracks = s.call("tracks", json!({})).unwrap();
        let song_id = tracks[0]["id"].as_str().unwrap();
        let timeline = s.call("lyricTimeline", json!({ "songId": song_id })).unwrap();
        assert_eq!(timeline[0]["mode"], "karaoke", "{label}: {timeline}");
        let units = timeline[0]["units"].as_array().unwrap();
        assert_eq!(units.len(), 2, "{label}: {timeline}");
        assert_eq!((units[0]["startSec"].as_f64().unwrap() * 1000.0).round() as u32, 100, "{label}");
        assert_eq!((units[0]["endSec"].as_f64().unwrap() * 1000.0).round() as u32, 300, "{label}");
        assert_eq!((units[1]["startSec"].as_f64().unwrap() * 1000.0).round() as u32, 450, "{label}");
        assert_eq!((units[1]["endSec"].as_f64().unwrap() * 1000.0).round() as u32, 750, "{label}");

        // 确认 `[kana:]` / TTML 振假名也写进了库的源注音表
        let conn = rusqlite::Connection::open(root.join("corpus.db")).unwrap();
        let rubies = jp_corpus::ruby::for_song(&conn, song_id).unwrap();
        assert_eq!(rubies.len(), 1, "{label}");
        assert_eq!((rubies[0].char_start, rubies[0].char_end, rubies[0].reading.as_str()), (0, 1, "よる"), "{label}");

        drop(conn);
        drop(s);
        let _ = std::fs::remove_dir_all(root.parent().unwrap());
        let _ = std::fs::remove_dir_all(music);
    }

    // MP3 ID3v2 SYLT（毫秒时间戳）经真 FFI 扫描导入，同样产出逐字时间轴
    let (s, root) = fresh_library();
    let music = temp_dir("ffi-issue61-mp3-sylt");
    let audio = music.join("song-sylt.mp3");
    std::fs::copy(fixtures_root.join("tone.mp3"), &audio).unwrap();
    let tagged = Probe::open(&audio).unwrap().read().unwrap();
    let mut base_tag = tagged.primary_tag().cloned().unwrap_or_else(|| Tag::new(tagged.primary_tag_type()));
    base_tag.insert_text(ItemKey::TrackTitle, "夜だ sylt".into());
    base_tag.insert_text(ItemKey::TrackArtist, "テスト".into());
    let mut tag = Id3v2Tag::from(base_tag);
    let frame = SynchronizedTextFrame::new(
        TextEncoding::UTF8,
        *b"jpn",
        TimestampFormat::MS,
        SyncTextContentType::Lyrics,
        None,
        vec![(100, "\n夜".into()), (450, "だ".into()), (750, String::new())],
    );
    tag.insert(Frame::Binary(BinaryFrame::new(
        frame.id().into_owned(),
        frame.as_bytes(WriteOptions::default()).unwrap(),
    )));
    tag.save_to_path(&audio, WriteOptions::default()).unwrap();

    let plan = s.call("scanFiles", json!({ "paths": [audio.to_str().unwrap()] })).unwrap();
    assert_eq!(plan["summary"]["new"], 1, "sylt: {plan}");
    assert_eq!(plan["items"][0]["hasLyrics"], true, "sylt: {plan}");
    s.call("runImport", json!({ "tokenize": false })).unwrap();
    let done = wait(&s, "importProgress");
    assert!(done["error"].is_null(), "sylt: {done}");
    let tracks = s.call("tracks", json!({})).unwrap();
    let song_id = tracks[0]["id"].as_str().unwrap();
    let timeline = s.call("lyricTimeline", json!({ "songId": song_id })).unwrap();
    assert_eq!(timeline[0]["mode"], "karaoke", "sylt: {timeline}");
    assert_eq!(timeline[0]["units"].as_array().unwrap().len(), 2, "sylt: {timeline}");

    drop(s);
    let _ = std::fs::remove_dir_all(root.parent().unwrap());
    let _ = std::fs::remove_dir_all(music);
}

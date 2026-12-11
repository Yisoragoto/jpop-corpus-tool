import Foundation
import JPCore
import Observation
import os

/// 播放器。音频走 AVFoundation（原生解码 FLAC / MP3 / AAC，系统的音量与输出设备），
/// **定位规则走 Rust**：每行的起止（`lineSpans`）、试听窗口（`listenWindow`）都由
/// jp-corpus 的 segments.rs 算，和 Windows 客户端完全同一套——这里不自己推「下一行在哪」。
///
/// 精度来自 Rust 验证过的真实单位；没有完整词级时间时只跟随行，不估算。
@MainActor
@Observable
public final class PlayerModel {
    public private(set) var track: Track? { didSet { refreshCurrentLine(); if oldValue != track { publishNowPlaying() } } }
    public private(set) var lines: [LyricLine] = [] { didSet { rebuildLineIndex() } }
    public private(set) var timelines: [Int64: LineTimeline] = [:] { didSet { rebuildLineIndex() } }
    public private(set) var spans: [Int64: LineSpan] = [:] { didSet { rebuildLineIndex() } }
    /// 源音频秒数。只在真的变了时才写：@Observable 的属性一写就通知，暂停时也每 50ms 写一次同样的值，
    /// 读它的界面就会白白重算
    public private(set) var position: Double = 0 {
        didSet {
            let quarter = (position * 4).rounded(.down) / 4
            if quarter != coarsePosition { coarsePosition = quarter }
            refreshCurrentLine()
        }
    }
    /// `position` 取整到 0.25 秒。进度条、检索结果的「正在放」只要这个精度，
    /// 读它的视图每秒最多重算 4 次，而不是 20 次
    public private(set) var coarsePosition: Double = 0
    /// 当前唱到哪一行：最后一个时间不晚于当前位置的行。存起来而不是每次现算：
    /// 歌词面板每一行都要问一次，现算就是每个时钟周期 O(行数²)
    public private(set) var currentUtterance: Int64?
    /// `currentUtterance` 在 `lines` 里的下标
    public private(set) var currentIndex: Int?
    public private(set) var duration: Double = 0 { didSet { if oldValue != duration { publishNowPlaying() } } }
    public private(set) var isPlaying = false { didSet { if oldValue != isPlaying { publishNowPlaying() } } }
    /// 正在循环的那一段：交给时钟的起止。`utteranceId` 是第一行
    public private(set) var loop: LineSpan? {
        didSet {
            if loop == nil, loopRegion != nil { loopRegion = nil }
            refreshLoopedLines()
        }
    }
    /// 循环区间和记住的微调（#64），由 Rust 的 loop_region 算；和 `loop` 一起设、一起清
    public private(set) var loopRegion: LoopRegion? { didSet { refreshLoopedLines() } }
    /// 循环覆盖的那几行，歌词面板标循环图标用
    public private(set) var loopedLines: Set<Int64> = []
    /// 微调一下挪多少（毫秒）：普通 0.1 秒，按着 Option 0.5 秒，和 Windows 一样
    public static let fineLoopStepMs = 100
    public static let coarseLoopStepMs = 500
    /// 连着按快捷键时一次接一次地改，后一次基于前一次的结果
    @ObservationIgnored private var loopQueue: Task<Void, Never>?
    /// 试听一句：播到这里自动停
    public private(set) var stopAt: Double?
    /// 歌词面板要滚到的那一行（检索结果点进来时）
    public var focusUtterance: Int64?
    public static let rateSteps: [Float] = [0.5, 0.75, 0.9, 1, 1.1, 1.25, 1.5, 2]
    public static let pitchSteps = Array(-6...6)
    public private(set) var rate: Float = 1 { didSet { if oldValue != rate { publishNowPlaying() } } }
    public private(set) var pitch: Int = 0
    public private(set) var volume: Float
    public var showRemaining = true
    public var spectrumEnabled: Bool {
        didSet {
            defaults.set(spectrumEnabled, forKey: "player-spectrum")
            engine.spectrumEnabled = spectrumEnabled
        }
    }
    public var audioAvailable: Bool { engine.outputAvailable }
    public var spectrum: [Float] { engine.spectrum }
    public private(set) var canPlay = false
    public var tuneBadge: String {
        [rate == 1 ? nil : "\(String(format: "%g", rate))×",
         pitch == 0 ? nil : String(format: "%+d", pitch)].compactMap { $0 }.joined(separator: " · ")
    }
    public var lastError: String?
    /// 播放历史最近一次没写进库的原因（写成功就清掉）。首页「继续听」和统计都靠这张表
    public private(set) var historyError: String?

    /// 播放队列：从专辑、歌手、曲库列表、检索结果开始放时，那一组歌按界面上的顺序进来。
    /// 一首放完接下一首；单独放一首（不在队列里）时队列就只有它
    public private(set) var queue: [Track] = [] { didSet { if oldValue.map(\.id) != queue.map(\.id) { publishNowPlaying() } } }
    /// 当前这首在 `queue` 里的下标
    public private(set) var queueIndex: Int? { didSet { if oldValue != queueIndex { publishNowPlaying() } } }
    public var hasNext: Bool { queueIndex.map { $0 + 1 < queue.count } ?? false }
    public var hasPrevious: Bool { (queueIndex ?? 0) > 0 }
    /// 「上一首」在这一秒之后按，是回到本首开头（和 Apple 音乐一样）
    public static let restartThreshold: Double = 3

    weak var app: AppModel?
    @ObservationIgnored private let log = Logger(subsystem: "org.jpcorpus.app", category: "history")

    /// 系统的「正在播放」和媒体键（F7/F8/F9、耳机按键、控制中心）。只有真正的应用会接上，测试里是 nil
    @ObservationIgnored public var systemMedia: (any SystemMediaPublishing)? {
        didSet { publishNowPlaying() }
    }

    @ObservationIgnored private let engine: any PlaybackEngine
    @ObservationIgnored private let defaults: UserDefaults
    private var lastAudibleVolume: Float
    /// 这首听了多久（播放历史用，和 Windows 客户端写同一张表）
    private var listened: Double = 0
    private var lastTick: Double?
    private var source = "library"
    private var loadSequence: UInt64 = 0
    private var seekSequence: UInt64 = 0
    /// 用户最近一次「放什么」的请求。试听、从某行放这类先查一圈再加载的操作，
    /// 每次 await 回来都要确认自己还是最新的那次，不然慢的旧请求会把停止点、播放状态套到新歌上
    private var intentSequence: UInt64 = 0
    private var loadingLyrics = false
    /// 当前这首来自哪个库。播放历史只记回这个库：换库后新库里同 id 的歌不是这一首
    private var loadedClient: (any CorpusCalling)?

    public init(engine: (any PlaybackEngine)? = nil, defaults: UserDefaults = .standard) {
        let audio = engine ?? NativePlaybackEngine()
        self.engine = audio
        self.defaults = defaults
        let saved = defaults.object(forKey: "player-volume") as? NSNumber
        let value = saved?.floatValue ?? 1
        let initialVolume: Float = value.isFinite ? min(1, max(0, value)) : 1
        volume = initialVolume
        let audible = defaults.float(forKey: "player-audible-volume")
        lastAudibleVolume = initialVolume > 0 ? initialVolume : (audible.isFinite && audible > 0 ? min(1, audible) : 1)
        spectrumEnabled = defaults.object(forKey: "player-spectrum") as? Bool ?? true
        audio.volume = volume
        audio.spectrumEnabled = spectrumEnabled
        audio.onTick = { [weak self] seconds in self?.tick(seconds) }
        audio.onStateChange = { [weak self] in
            guard let self else { return }
            self.setPosition(self.engine.position)
            self.isPlaying = self.engine.isPlaying
            self.lastTick = nil
            if let error = self.engine.lastError { self.lastError = error }
            if !self.isPlaying { self.flushHistory() }
        }
    }

    /// 每行验证过的逐字单位和起点，歌词、时间轴、行区间变了才重算（渲染时会被反复问到）
    @ObservationIgnored private var unitCache: [Int64: (text: String, units: [LyricTimingUnit]?)] = [:]
    @ObservationIgnored private var lineStarts: [Double?] = []
    /// 有起点的行按（起点, 下标）排好，二分找当前行用
    @ObservationIgnored private var sortedStarts: [(start: Double, index: Int)] = []
    /// 下一行快到时补的那一次刷新（时钟 50ms 一拍，换行不必等下一拍）
    @ObservationIgnored private var boundaryTask: Task<Void, Never>?
    /// 卡拉 OK 版式要的每行起止（和 `lines` 一一对应）。换歌词时算一次，全屏卡拉 OK 每帧只做查找
    public private(set) var ktvLines: [KtvLine] = []

    private func rebuildLineIndex() {
        var cache: [Int64: (text: String, units: [LyricTimingUnit]?)] = [:]
        var starts: [Double?] = []
        var ktv: [KtvLine] = []
        starts.reserveCapacity(lines.count)
        ktv.reserveCapacity(lines.count)
        for line in lines {
            let units = validatedUnits(for: line)
            cache[line.utteranceId] = (line.text, units)
            starts.append(line.timeSec.flatMap { $0.isFinite && $0 >= 0 ? $0 : nil } ?? units?.first?.startSec)
            ktv.append(KtvLine(start: units?.first?.startSec ?? line.timeSec, end: units?.last?.endSec))
        }
        unitCache = cache
        lineStarts = starts
        sortedStarts = PlayerModel.sortStarts(starts)
        if ktv != ktvLines { ktvLines = ktv }
        refreshCurrentLine()
    }

    /// 有起点的行按（起点, 下标）升序排；起点相同的保持原顺序
    nonisolated static func sortStarts(_ starts: [Double?]) -> [(start: Double, index: Int)] {
        starts.enumerated()
            .compactMap { index, start in start.map { (start: $0, index: index) } }
            .sorted { $0.start != $1.start ? $0.start < $1.start : $0.index < $1.index }
    }

    /// 当前行：起点不晚于 `position` 的行里起点最大的（并列取靠后的）。二分，O(log 行数)。
    /// 返回在 `sorted` 里的位置，nil = 还没到第一行
    nonisolated static func currentSlot(_ sorted: [(start: Double, index: Int)], at position: Double) -> Int? {
        guard position.isFinite else { return nil }
        var lo = 0, hi = sorted.count
        while lo < hi {
            let mid = (lo + hi) / 2
            if sorted[mid].start <= position { lo = mid + 1 } else { hi = mid }
        }
        return lo == 0 ? nil : lo - 1
    }

    private func refreshCurrentLine() {
        let slot = track == nil ? nil : PlayerModel.currentSlot(sortedStarts, at: position)
        let index = slot.map { sortedStarts[$0].index }
        let id = index.flatMap { $0 < lines.count ? lines[$0].utteranceId : nil }
        if currentIndex != index { currentIndex = index }
        if currentUtterance != id { currentUtterance = id }
        scheduleBoundary(after: slot)
    }

    /// 下一行在下一拍之前就开始的话，到点再按引擎时钟刷一次——换行准到毫秒级，而不是晚最多一拍。
    /// 暂停、倍速、跳转都会再走一遍 refreshCurrentLine，把这次安排换掉
    private func scheduleBoundary(after slot: Int?) {
        boundaryTask?.cancel()
        boundaryTask = nil
        guard isPlaying, rate > 0 else { return }
        let next = slot.map { $0 + 1 } ?? 0
        guard next < sortedStarts.count else { return }
        let wait = (sortedStarts[next].start - position) / Double(rate)
        guard wait > 0, wait < 0.06 else { return }
        boundaryTask = Task { @MainActor [weak self] in
            try? await Task.sleep(for: .seconds(wait))
            guard let self, !Task.isCancelled, self.isPlaying else { return }
            let now = self.timingPosition
            // 只往前补：引擎时钟还没到就等下一拍，不让当前行往回闪
            if now > self.position { self.setPosition(now) }
        }
    }

    private func validatedUnits(for line: LyricLine) -> [LyricTimingUnit]? {
        // The estimated listen/loop window is not a bound on real source clocks.
        let bound = spans[line.utteranceId].flatMap { $0.endKind == .estimated ? nil : $0.endSec }
        return timelines[line.utteranceId]?.validatedUnits(for: line, endSec: bound)
    }

    public func timingUnits(for line: LyricLine) -> [LyricTimingUnit]? {
        if let cached = unitCache[line.utteranceId], cached.text == line.text { return cached.units }
        return validatedUnits(for: line)
    }

    public func displayMode(for line: LyricLine) -> LyricTimelineMode {
        if timingUnits(for: line) != nil { return .karaoke }
        if let t = line.timeSec, t.isFinite, t >= 0 { return .lineSynced }
        return .plain
    }

    // MARK: - 加载

    /// 打点时直接读取引擎时钟，避免使用界面刷新前的旧位置。
    public var timingPosition: Double {
        let seconds = engine.position
        return seconds.isFinite ? seconds : position
    }

    /// 换歌词后清理旧行 ID 与循环区间，保持音频播放位置。
    public func refreshLyrics(songId: String) async {
        guard track?.id == songId, let client = app?.client else { return }
        let request = loadSequence
        do {
            async let l = client.lyrics(songId)
            async let s = client.lineSpans(songId)
            async let t = client.lyricTimeline(songId)
            let (newLines, newSpans, newTimelines) = try await (l, s, t)
            guard request == loadSequence, track?.id == songId, app?.client === client else { return }
            lines = newLines
            spans = Dictionary(uniqueKeysWithValues: newSpans.map { ($0.utteranceId, $0) })
            timelines = Dictionary(newTimelines.map { ($0.utteranceId, $0) }, uniquingKeysWith: { first, _ in first })
            loop = nil; stopAt = nil; focusUtterance = nil
        } catch { lastError = error.localizedDescription }
    }

    /// 打开一首歌。`at` 有值就跳过去，`autoplay` 决定放不放。
    /// `queue` 有值就换成这组歌（应当包含 `track`）；没给时，这首在现有队列里就只挪位置，不在就只剩它一首
    /// 返回 true 表示这首加载好了、请求没被后来的顶掉，可以放
    @discardableResult
    public func open(_ track: Track, at: Double? = nil, autoplay: Bool = true, focus: Int64? = nil,
                     source: String = "library", queue newQueue: [Track]? = nil) async -> Bool {
        intentSequence &+= 1
        return await load(track, at: at, autoplay: autoplay, focus: focus, source: source, queue: newQueue)
    }

    private func load(_ track: Track, at: Double?, autoplay: Bool, focus: Int64?,
                      source: String, queue newQueue: [Track]?) async -> Bool {
        guard let client = app?.client else { return false }
        placeInQueue(track, newQueue)
        loadSequence &+= 1
        let request = loadSequence
        defer { if request == loadSequence { loadingLyrics = false } }
        if self.track?.id != track.id || loadingLyrics || loadedClient !== client || !engine.isLoaded {
            flushHistory()
            loadingLyrics = true
            lastError = nil
            pause()
            loop = nil
            stopAt = nil
            setPosition(0)
            lastTick = nil
            lines = []
            spans = [:]
            timelines = [:]
            engine.unload()
            canPlay = false
            duration = 0
            do {
                async let l = client.lyrics(track.id)
                async let s = client.lineSpans(track.id)
                async let t = try? client.lyricTimeline(track.id)
                let (fetchedLines, fetchedSpans, fetchedTimelines) = try await (l, s, t)
                guard request == loadSequence, app?.client === client else { return false }
                lines = fetchedLines
                spans = Dictionary(uniqueKeysWithValues: fetchedSpans.map { ($0.utteranceId, $0) })
                timelines = Dictionary((fetchedTimelines ?? []).map { ($0.utteranceId, $0) }, uniquingKeysWith: { first, _ in first })
            } catch {
                guard request == loadSequence, app?.client === client else { return false }
                lastError = error.localizedDescription
                lines = []
                spans = [:]
                timelines = [:]
            }
            let path = try? await client.resolveMedia(track.audioPath)
            guard request == loadSequence, app?.client === client else { return false }
            guard let path else {
                self.track = track
                loadedClient = client
                engine.unload()
                canPlay = false
                isPlaying = false
                lastError = "找不到《\(track.title)》的音频：\(track.audioPath)。可以在设置里添加音频所在的文件夹。"
                focusUtterance = focus
                return false
            }
            self.track = track
            loadedClient = client
            loop = nil
            stopAt = nil
            listened = 0
            do {
                try engine.load(URL(fileURLWithPath: path))
                duration = engine.duration
                canPlay = true
            } catch {
                engine.unload()
                canPlay = false
                lastError = "无法播放《\(track.title)》：\(error.localizedDescription)"
                return false
            }
        }
        self.source = source
        focusUtterance = focus
        if let at { await seek(to: at) }
        guard request == loadSequence, app?.client === client, engine.isLoaded else { return false }
        if autoplay { play() }
        return true
    }

    /// 检索结果的「试听」：加载那首歌、从窗口起点放、到窗口终点自动停
    public func audition(_ utteranceId: Int64, before: Int = 0, after: Int = 0) async {
        guard let client = app?.client else { return }
        intentSequence &+= 1
        let intent = intentSequence
        do {
            let window = try await client.listenWindow(utteranceId, before: before, after: after)
            guard intent == intentSequence, app?.client === client else { return }
            guard let window else {
                lastError = "这一行没有时间戳，没法定位到音频"
                return
            }
            let found = try await app?.track(window.songId)
            guard intent == intentSequence, app?.client === client, let track = found else { return }
            let ready = await load(track, at: window.startSec, autoplay: false, focus: utteranceId, source: "search", queue: nil)
            // 加载期间又点了别的：停止点和播放都让给后来的那次
            guard ready, intent == intentSequence, self.track?.id == window.songId else { return }
            loop = nil
            stopAt = window.endSec
            play()
        } catch {
            guard intent == intentSequence else { return }
            lastError = error.localizedDescription
        }
    }

    /// 从某一行接着往下放（不停）。KWIC 里双击 / 回车就是这个
    /// `queue` 是检索结果里的那组歌：这首放完接着放结果里的下一首
    @discardableResult
    public func playFrom(songId: String, utteranceId: Int64, timeSec: Double?, leadIn: Double = 0.4, queue: [Track]? = nil) async -> Bool {
        intentSequence &+= 1
        let intent = intentSequence
        let client = app?.client
        let found = try? await app?.track(songId)
        guard intent == intentSequence, app?.client === client, let track = found else { return false }
        let start = timeSec.map { max(0, $0 - leadIn) }
        let ready = await load(track, at: start, autoplay: timeSec != nil, focus: utteranceId, source: "search", queue: queue)
        guard ready, intent == intentSequence else { return false }
        stopAt = nil
        return true
    }

    // MARK: - 队列

    private func placeInQueue(_ track: Track, _ newQueue: [Track]?) {
        if let newQueue {
            var seen = Set<String>()
            let unique = newQueue.filter { seen.insert($0.id).inserted }
            queue = seen.contains(track.id) ? unique : [track]
        }
        if let index = queue.firstIndex(where: { $0.id == track.id }) {
            queueIndex = index
        } else {
            queue = [track]
            queueIndex = 0
        }
    }

    /// 下一首。已经是最后一首就不动，返回 false
    @discardableResult
    public func next() async -> Bool { await advance(skipUnplayable: false) }

    /// 上一首：这首放过 3 秒或已经是第一首，就回到这首开头；否则放前一首
    public func previous() async {
        guard let index = queueIndex else { return }
        if index == 0 || timingPosition > Self.restartThreshold {
            stopAt = nil
            loop = nil
            await seek(to: 0)
            return
        }
        await open(queue[index - 1], autoplay: true, source: source)
    }

    /// 往后挪一首。自然放完时跳过找不到 / 放不了的歌，接着找能放的
    private func advance(skipUnplayable: Bool) async -> Bool {
        guard var target = queueIndex.map({ $0 + 1 }), target < queue.count else { return false }
        while target < queue.count {
            let song = queue[target]
            await open(song, autoplay: true, source: source)
            // 加载期间用户换了歌：让给用户
            guard track?.id == song.id, queueIndex == target else { return true }
            if canPlay || !skipUnplayable { return true }
            target += 1
        }
        return true
    }

    // MARK: - 控制

    public func play() {
        guard engine.isLoaded else { return }
        do {
            try engine.play()
            isPlaying = engine.isPlaying
            lastError = nil
            lastTick = nil
        } catch {
            isPlaying = false
            lastError = "播放失败：\(error.localizedDescription)"
        }
    }

    public func pause() {
        engine.pause()
        setPosition(engine.position)
        isPlaying = false
        lastTick = nil
        // 暂停也记一笔：首页「继续听」要停在这里
        flushHistory()
    }

    public func toggle() {
        isPlaying ? pause() : play()
    }

    public func seek(to seconds: Double) async {
        guard seconds.isFinite, engine.isLoaded else { return }
        seekSequence &+= 1
        let request = seekSequence
        let load = loadSequence
        engine.seek(to: min(duration, max(0, seconds)))
        guard request == seekSequence, load == loadSequence else { return }
        setPosition(engine.position)
        lastTick = nil
        publishNowPlaying()
    }

    public func nudge(_ seconds: Double) async { await seek(to: timingPosition + seconds) }

    public func setVolume(_ value: Float) {
        guard value.isFinite else { return }
        volume = min(1, max(0, value))
        engine.volume = volume
        defaults.set(volume, forKey: "player-volume")
        if volume > 0 {
            lastAudibleVolume = volume
            defaults.set(volume, forKey: "player-audible-volume")
        }
    }

    public func toggleMute() { setVolume(volume > 0 ? 0 : lastAudibleVolume) }
    public func toggleTimeDisplay() { showRemaining.toggle() }

    public func setRate(_ value: Float) {
        guard Self.rateSteps.contains(value) else { return }
        rate = value
        engine.rate = value
        lastTick = nil
    }

    public func setPitch(_ value: Int) {
        guard Self.pitchSteps.contains(value) else { return }
        pitch = value
        engine.pitch = value
    }

    public func resetTuning() { setRate(1); setPitch(0) }

    /// 点歌词某一行：跳过去接着放
    public func playLine(_ line: LyricLine) async {
        guard let t = line.timeSec, t.isFinite, t >= 0 else { return }
        stopAt = nil
        await seek(to: max(0, t - 0.2))
        play()
    }

    /// Native unit buttons seek to the original source onset, with no character
    /// interpolation or preroll. A unit from stale/invalid lyrics cannot seek.
    public func playUnit(_ unit: LyricTimingUnit, in line: LyricLine) async {
        guard timingUnits(for: line)?.contains(unit) == true else { return }
        let load = loadSequence
        if loop?.utteranceId != line.utteranceId { loop = nil }
        stopAt = nil
        focusUtterance = line.utteranceId
        await seek(to: unit.startSec)
        guard load == loadSequence else { return }
        play()
    }

    /// 循环这一行（再点一次取消；点到循环着的那几行里的任何一行也是取消）。
    /// 区间用 Rust 算：起点是行首，终点是最后一个字唱完，再加上这一行记住的微调
    public func toggleLoop(_ utteranceId: Int64?) async {
        if loop != nil, utteranceId.map({ loopedLines.contains($0) }) ?? true {
            loop = nil
            return
        }
        guard let id = utteranceId ?? currentUtterance, var span = spans[id] else { return }
        if let client = app?.client {
            let songId = track?.id
            do {
                let region = try await client.loopRegion(first: id, last: id)
                guard track?.id == songId else { return }
                guard await applyLoop(region, seek: true) else {
                    lastError = "这一句太短，无法循环"
                    return
                }
                play()
                return
            } catch is LoopRegionUnavailable {
                // 测试替身没有这条命令：退回按行起止
            } catch {
                lastError = error.localizedDescription
                return
            }
        }
        if let line = lines.first(where: { $0.utteranceId == id }),
           let units = timingUnits(for: line), let end = units.last?.endSec {
            // An estimated listen window must not cut off a real timed word.
            span.endSec = end
        }
        loop = span
        stopAt = nil
        await seek(to: span.startSec)
        play()
    }

    /// 在当前微调上再挪一点（毫秒，负数是提前）。改了起点就从新起点重放，好马上听出来
    public func nudgeLoop(startMs: Int = 0, endMs: Int = 0, matching expected: LoopRegion? = nil) async {
        await serialLoop { [self] in
            guard let region = loopRegion, expected == nil || region == expected,
                  let client = app?.client else { return }
            let next = try? await client.setLoopAdjust(first: region.firstUtteranceId, last: region.lastUtteranceId,
                                                       startDeltaMs: region.startDeltaMs + startMs,
                                                       endDeltaMs: region.endDeltaMs + endMs)
            await finishLoopChange(next, from: region, seek: startMs != 0)
        }
    }

    /// 这一段的微调清零
    public func resetLoopAdjust() async {
        await serialLoop { [self] in
            guard let region = loopRegion, region.adjusted, let client = app?.client else { return }
            let next = try? await client.setLoopAdjust(first: region.firstUtteranceId, last: region.lastUtteranceId,
                                                       startDeltaMs: 0, endDeltaMs: 0)
            await finishLoopChange(next, from: region, seek: region.startDeltaMs != 0)
        }
    }

    /// 往前或往后多循环一行（只算有时间戳的行）。往前加时起点变了，从新起点重放
    public func extendLoop(before: Bool) async {
        await serialLoop { [self] in
            guard let region = loopRegion, let client = app?.client else { return }
            let timed = timedLineIds
            guard let a = timed.firstIndex(of: region.firstUtteranceId), let b = timed.firstIndex(of: region.lastUtteranceId) else {
                lastError = "这一段调不了了，可能歌词刚换过"
                return
            }
            let first = before ? a - 1 : a
            let last = before ? b : b + 1
            guard timed.indices.contains(first), timed.indices.contains(last) else { return }
            let next = try? await client.loopRegion(first: timed[first], last: timed[last])
            await finishLoopChange(next, from: region, seek: before)
        }
    }

    /// 有时间戳的行，按歌词顺序：往前 / 往后加一行用
    public var timedLineIds: [Int64] { lines.filter { $0.timeSec != nil }.map(\.utteranceId) }

    /// 循环着的是几行（调整栏的标题）
    public var loopLineCount: Int {
        guard let region = loopRegion else { return loop == nil ? 0 : 1 }
        let timed = timedLineIds
        guard let a = timed.firstIndex(of: region.firstUtteranceId), let b = timed.firstIndex(of: region.lastUtteranceId), b >= a else { return 1 }
        return b - a + 1
    }

    private func serialLoop(_ job: @escaping @MainActor () async -> Void) async {
        let previous = loopQueue
        let task = Task { @MainActor in
            await previous?.value
            await job()
        }
        loopQueue = task
        await task.value
    }

    /// 改完的区间还是这首、还在循环同一段才用；对不上（换了歌、歌词刚换过、太短）就报错不动
    private func finishLoopChange(_ next: LoopRegion?, from region: LoopRegion, seek: Bool) async {
        guard loopRegion == region else { return }
        if !(await applyLoop(next, seek: seek)) { lastError = "这一段调不了了，可能歌词刚换过" }
    }

    /// 把 Rust 算好的区间交给时钟。太短的（< 0.15 秒，和 Windows 播放器同一条线）不设
    private func applyLoop(_ region: LoopRegion?, seek: Bool) async -> Bool {
        guard let region, region.songId == track?.id, region.endSec - region.startSec >= 0.15,
              var span = spans[region.firstUtteranceId] else { return false }
        span.startSec = region.startSec
        span.endSec = region.endSec
        loop = span
        loopRegion = region
        stopAt = nil
        if seek || position < region.startSec || position >= region.endSec { await self.seek(to: region.startSec) }
        return true
    }

    private func refreshLoopedLines() {
        var next: Set<Int64> = []
        if let loop {
            next = [loop.utteranceId]
            if let region = loopRegion,
               let a = lines.firstIndex(where: { $0.utteranceId == region.firstUtteranceId }),
               let b = lines.firstIndex(where: { $0.utteranceId == region.lastUtteranceId }), a <= b {
                next = Set(lines[a...b].map(\.utteranceId))
            }
        }
        if next != loopedLines { loopedLines = next }
    }

    /// 上一行 / 下一行
    public func step(_ delta: Int) async {
        let timed = lines.filter { $0.timeSec != nil }
        guard !timed.isEmpty else { return }
        let index = timed.firstIndex { $0.utteranceId == currentUtterance } ?? -1
        let next = min(max(index + delta, 0), timed.count - 1)
        await playLine(timed[next])
    }

    // MARK: - 时钟

    private func setPosition(_ seconds: Double) {
        if position != seconds { position = seconds }
    }

    /// 播放状态、曲目、时长、速度、跳转时才报给系统；系统按速度自己往前推进度，不用每个时钟周期都报
    private func publishNowPlaying() {
        systemMedia?.publish(NowPlayingState(
            track: track, duration: duration, position: position,
            isPlaying: isPlaying, rate: rate, hasNext: hasNext
        ))
    }

    private func tick(_ seconds: Double) {
        guard seconds.isFinite else { return }
        setPosition(seconds)
        // A stopped engine must not leave the UI playing, even if it did not send a state callback.
        // Natural EOF still goes through the loop/completion paths below.
        if isPlaying, !engine.isPlaying, engine.lastError != nil || seconds < duration - 0.05 {
            isPlaying = false
            lastTick = nil
            lastError = engine.lastError ?? "音频引擎意外停止，请重新播放"
            flushHistory()
            return
        }
        if isPlaying {
            if let last = lastTick, seconds > last, seconds - last < 1 { listened += (seconds - last) / Double(rate) }
            lastTick = seconds
        }
        if isPlaying, let loop, seconds >= loop.endSec {
            let request = loadSequence
            Task {
                guard isPlaying, request == loadSequence, self.loop?.utteranceId == loop.utteranceId else { return }
                await seek(to: loop.startSec)
                play()
            }
            return
        }
        if isPlaying, let stop = stopAt, seconds >= stop {
            stopAt = nil
            pause()
        }
        // 放完了
        if isPlaying, !engine.isPlaying, duration > 0, seconds >= duration - 0.05 {
            isPlaying = false
            flushHistory(completed: true)
            // 队列里还有：接着放下一首（放完这一下之后用户没换歌才接）
            guard hasNext else { return }
            let request = loadSequence
            Task {
                guard request == loadSequence, !isPlaying else { return }
                _ = await advance(skipUnplayable: true)
            }
        }
    }

    /// 把这一首的收听记进播放历史。听不到 2 秒的不记
    @ObservationIgnored private var historyWrite: Task<Void, Never>?

    public func prepareDeletion(_ songId: String) async {
        if track?.id == songId {
            pause(); engine.unload(); track = nil; lines = []; isPlaying = false; loadSequence += 1
            canPlay = false; setPosition(0); duration = 0; loop = nil; stopAt = nil; focusUtterance = nil
            spans = [:]; timelines = [:]; loadedClient = nil
        }
        // 删掉的歌也从队列里拿掉，当前这首的位置跟着挪
        if let removed = queue.firstIndex(where: { $0.id == songId }) {
            queue.remove(at: removed)
            if track == nil {
                queueIndex = nil
                queue = []
            } else if let index = queueIndex, removed < index {
                queueIndex = index - 1
            }
        }
        await historyWrite?.value
        historyWrite = nil
    }

    public func refreshMetadata(_ tracks: [Track]) {
        if let id = track?.id, let updated = tracks.first(where: { $0.id == id }) { track = updated }
        let byId = Dictionary(tracks.map { ($0.id, $0) }, uniquingKeysWith: { a, _ in a })
        let refreshed = queue.map { byId[$0.id] ?? $0 }
        if refreshed != queue { queue = refreshed }
    }

    /// 退出前调：把这首已经听的时长记下，并等前面排着的写入做完
    public func finishHistory() async {
        flushHistory()
        await historyWrite?.value
    }

    /// 换库前调：旧库这首的收听记回旧库并等写完，然后把播放器清空。
    /// 曲目、歌词行、队列里的 id 都是旧库的，留着会在新库里查错歌、写错历史
    public func detachLibrary() async {
        pause()
        await historyWrite?.value
        historyWrite = nil
        intentSequence &+= 1
        loadSequence &+= 1
        engine.unload()
        track = nil
        loadedClient = nil
        lines = []; spans = [:]; timelines = [:]
        queue = []; queueIndex = nil
        canPlay = false; isPlaying = false; duration = 0; setPosition(0)
        loop = nil; stopAt = nil; focusUtterance = nil
        listened = 0; lastTick = nil; lastError = nil
        loadingLyrics = false
    }

    /// 写进这首歌所属的那个库（`loadedClient`），不是写入那一刻的 `app.client`
    private func flushHistory(completed: Bool = false) {
        guard let track, listened >= 2, let client = loadedClient else { return }
        let event = PlayEvent(songId: track.id, listenedSec: listened, positionSec: position, completed: completed, source: source)
        listened = 0
        let previous = historyWrite
        historyWrite = Task<Void, Never> {
            await previous?.value
            do {
                try await client.recordPlay(event)
                historyError = nil
                app?.homeVersion += 1
            } catch {
                let message = error.localizedDescription
                log.error("播放记录没写进去：\(event.songId, privacy: .public) \(event.listenedSec) 秒：\(message, privacy: .public)")
                // 只在第一次失败时提示，不每暂停一次就弹一次
                if historyError == nil { app?.notice = "播放记录没写进去（首页「继续听」和统计会缺这一笔）：\(message)" }
                historyError = message
            }
        }
    }
}

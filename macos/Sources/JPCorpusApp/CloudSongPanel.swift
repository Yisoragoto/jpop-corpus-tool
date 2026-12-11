import JPCore
import JPCorpusModel
import SwiftUI

@MainActor
struct CloudSongPanel: View {
    @Environment(AppModel.self) private var app
    let word: CloudWord
    let hide: () -> Void
    @State private var timings: [WordTiming] = []
    @State private var calibrating: String?
    @State private var lookup = false
    private var model: VisualizationModel { app.visualizations }
    private var scope: Subcorpus {
        SubcorpusScope.mergeSubcorpus(Subcorpus(performerIds: model.cloudFilter.performerIds,yearFrom: model.cloudFilter.yearFrom,yearTo: model.cloudFilter.yearTo),app.scopes.active)
    }
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    var body: some View {
        VStack(alignment: .leading,spacing: 10) {
            HStack {
                Text(word.lemma).font(.app(.largeTitle).bold()); Spacer()
                Button { model.picked = nil } label: { Image(systemName: "xmark") }.buttonStyle(.borderless)
            }
            Text("出现 \(model.cloudSongs.reduce(0) { $0+$1.count }) 次 · \(model.cloudSongs.count) 首\(model.cloudTruncated ? "（只查了前 3,000 行）" : "")").font(.app(.caption)).foregroundStyle(.secondary)
            Button("不在词云里显示",action: hide).buttonStyle(.borderless)
            ScrollView {
                LazyVStack(alignment: .leading,spacing: 14) {
                    ForEach(model.cloudSongs) { song in songRow(song) }
                }.padding(.vertical,10)
            }
            HStack {
                Button("在检索页看 KWIC") { search() }
                Button("例句和释义") { lookup.toggle() }.popover(isPresented: $lookup) {
                    LookupPane(request: LookupRequest(text: word.lemma,scope: scope),close: { lookup = false }).frame(width: 400,height: 400)
                }
            }.buttonStyle(.borderless).font(.app(.caption))
        }.padding(16).glassCard()
        .task(id: "\(word)|\(scope)|\(app.library.version)") {
            if let core = app.core { await model.loadSongs(core,scope: app.scopes.active); await loadTimings() }
        }
    }
    private func songRow(_ s: SongHits) -> some View {
        let start = WordTimingLogic.wordStart(s.first,timings)
        let isCurrent = app.player.track?.id == s.songId
        let isPlaying = isCurrent && app.player.isPlaying
        return VStack(alignment: .leading,spacing: 6) {
            HStack(alignment: .center, spacing: 9) {
                Button { play(s,fullscreen: true) } label: { CoverImage(path: app.tracks.first { $0.id == s.songId }?.coverPath ?? "",size: 40,cornerRadius: 6) }.buttonStyle(.plain).help("播放并进入全屏歌词")
                Button { play(s) } label: {
                    VStack(alignment: .leading,spacing: 3) {
                        Text(s.title).fontWeight(.medium).lineLimit(1)
                        HStack(spacing: 4) {
                            Text("\(s.artist) · \(s.count) 次").lineLimit(1)
                            if let start { Text(LyricEdit.formatStamp(start.sec)).monospacedDigit() }
                            if start?.kind == "manual" { Text("已校准").foregroundStyle(Color.accentColor) }
                        }
                        .font(.app(.caption)).foregroundStyle(.secondary)
                        (Text(s.atStart ? "句首 · " : "")+Text(s.first.left)+Text(s.first.keyword).bold().foregroundColor(.accentColor)+Text(s.first.right)).font(.app(.caption)).lineLimit(3)
                    }.frame(maxWidth: .infinity,alignment: .leading)
                }.buttonStyle(.plain)
                    .help("从词首播放；没有逐字时间时从行首播放")
                Button { play(s) } label: {
                    CloudPlayingIcon(playing: isPlaying)
                        .frame(width: 34, height: 34)
                        .background(.white.opacity(isCurrent ? 0.22 : 0.10), in: Circle())
                        .contentShape(Circle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("播放 \(s.title)")
            }
            .padding(7)
            .background(.white.opacity(isCurrent ? 0.12 : 0), in: RoundedRectangle(cornerRadius: 10))
            .animation(reduceMotion ? nil : .easeInOut(duration: 0.18), value: isCurrent)
            .contextMenu {
                Button("从行首校准词首") { beginCalibration(s) }
                Button("歌曲详情") { app.show(.song(s.songId)) }
            }
            if calibrating != s.songId, start?.kind == "line", WordTimingLogic.validLyricTime(s.first.timeSec) {
                Button("校准词首") { beginCalibration(s) }.buttonStyle(.borderless).font(.app(.caption))
            }
            if calibrating == s.songId {
                Button("听到「\(s.first.keyword)」时点这里") { calibrate(s) }
                HStack {
                    if start?.kind == "manual" {
                        Button("−0.1") { nudge(s,-0.1) }; Button("+0.1") { nudge(s,0.1) }; Button("重听") { play(s) }
                        Button("撤销") { Task { do { try await app.core?.wordTimeClear(utteranceId: s.first.utteranceId,charStart: WordTimingLogic.keywordSpan(s.first).start); await loadTimings() } catch { app.errorMessage = error.localizedDescription } } }
                    }
                    Button("完成") { calibrating = nil }
                }.buttonStyle(.borderless).font(.app(.caption))
            }
        }
    }
    private func play(_ s: SongHits,fullscreen: Bool = false) {
        Task {
            let ready = await app.player.playFrom(songId: s.songId, utteranceId: s.first.utteranceId,
                                                  timeSec: WordTimingLogic.wordStart(s.first, timings)?.sec, leadIn: 0)
            if ready && fullscreen { app.showStage = true }
        }
    }
    private func loadTimings() async {
        let fresh = (try? await app.core?.wordTimings(model.cloudSongs.map { $0.first.utteranceId })) ?? []
        if !Task.isCancelled { timings = fresh }
    }
    private func beginCalibration(_ s: SongHits) {
        calibrating = s.songId
        Task { await app.player.playFrom(songId: s.songId,utteranceId: s.first.utteranceId,timeSec: max(0,(s.first.timeSec ?? 0)-0.5),leadIn: 0) }
    }
    private func calibrate(_ s: SongHits) {
        let player = app.player
        guard player.track?.id == s.songId else { app.errorMessage = "现在放的不是这首，先从这一行放起来"; return }
        // 用引擎的实时时钟，不用界面上隔一拍才更新的位置
        switch WordTimingLogic.calibration(s.first,playing: player.isPlaying,position: player.timingPosition,duration: player.duration) {
        case .success(let at): set(s,at: at)
        case .failure(let problem): app.errorMessage = problem.message
        }
    }
    private func nudge(_ s: SongHits,_ delta: Double) {
        let start = WordTimingLogic.keywordSpan(s.first).start
        guard let manual = timings.first(where: { $0.utteranceId == s.first.utteranceId && $0.source == "manual" && $0.charStart == start }) else { return }
        let duration = app.player.track?.id == s.songId ? app.player.duration : nil
        switch WordTimingLogic.nudged(s.first,from: manual.startSec,by: delta,duration: duration) {
        case .success(let at): set(s,at: at)
        case .failure(let problem): app.errorMessage = problem.message
        }
    }
    private func set(_ s: SongHits,at: Double) {
        let span = WordTimingLogic.keywordSpan(s.first)
        Task { do { try await app.core?.wordTimeSet(utteranceId: s.first.utteranceId,charStart: span.start,charEnd: span.end,startSec: at); await loadTimings(); await app.player.playFrom(songId: s.songId,utteranceId: s.first.utteranceId,timeSec: max(0,at-0.05),leadIn: 0) } catch { app.errorMessage = error.localizedDescription } }
    }
    private func search() {
        app.searchRequest = SearchRequest(keyword: word.variants.joined(separator: " | "),field: .lemma,scope: scope,pos: word.pos); app.section = .search
    }
}

/// Only the active row animates, independent of the cloud canvas and the audio clock.
private struct CloudPlayingIcon: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    let playing: Bool

    var body: some View {
        if playing && !reduceMotion {
            Image(systemName: "waveform")
                .font(.appSystem(size: 16, weight: .semibold))
                .symbolEffect(.variableColor.iterative)
        } else {
            Image(systemName: playing ? "waveform" : "play.fill")
                .font(.appSystem(size: 15, weight: .semibold))
        }
    }
}

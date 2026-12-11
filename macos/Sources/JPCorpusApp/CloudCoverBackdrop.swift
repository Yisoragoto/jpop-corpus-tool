import JPCore
import JPCorpusModel
import SwiftUI

struct CloudCoverRequest: Hashable {
    let generation: Int
    let trackRevision: Int
    let libraryVersion: Int
    let performerIDs: [Int64]

    @MainActor
    init(_ app: AppModel) {
        generation = app.libraryGeneration
        trackRevision = app.tracksRevision
        libraryVersion = app.library.version
        performerIDs = Array(Set(app.visualizations.cloudFilter.performerIds)).sorted()
    }
}

struct CloudCoverCatalog {
    let request: CloudCoverRequest
    let paths: [String]
    let complete: Bool
}

/// The shell owns this task so presenting the same cloud full screen doesn't rescan the library.
struct CloudCoverLoader: ViewModifier {
    @Environment(AppModel.self) private var app

    func body(content: Content) -> some View {
        let visible = CloudBackdropStore.coversPage(app) || app.visualizations.cloudPresent
        let request = visible && app.flowingCoverBackground && !app.showStage ? CloudCoverRequest(app) : nil
        content.task(id: request) {
            if let request { await load(request) }
        }
    }

    @MainActor
    private func load(_ request: CloudCoverRequest) async {
        let backdrop = CloudBackdropStore.shared
        guard let core = app.core,
              backdrop.covers?.request != request || backdrop.covers?.complete != true else { return }
        var candidates: [String]
        if request.performerIDs.isEmpty {
            candidates = app.tracks.map(\.coverPath)
        } else {
            candidates = []
            for id in request.performerIDs {
                guard !Task.isCancelled else { return }
                let works = (try? await core.personWorks(id)) ?? []
                candidates += works.lazy.filter { $0.performerIds.contains(id) }.map(\.track.coverPath)
            }
        }
        guard !Task.isCancelled else { return }
        await CoverWallArtwork.load(paths: candidates, resolve: { try? await core.resolveMedia($0) }) { paths, complete in
            guard request == CloudCoverRequest(app), app.flowingCoverBackground else { return }
            let alreadyVisible = backdrop.covers?.request == request && backdrop.covers?.paths.isEmpty == false
            if complete || !alreadyVisible {
                backdrop.covers = CloudCoverCatalog(request: request, paths: paths, complete: complete)
            }
        }
    }
}

struct CloudCoverBackdrop: View {
    let paths: [String]

    var body: some View {
        GeometryReader { geometry in
            let visibleSlots = CoverWallLayout(size: geometry.size, elapsed: 0).visibleSlots.count
            RotatingCoverBatches(paths: paths, capacity: min(24, max(12, visibleSlots)))
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}

private struct RotatingCoverBatches: View {
    private struct Frame {
        let index: Int
        let paths: [String]
        let images: [String: CGImage]
    }

    private struct Rotation: Equatable {
        let paths: [String]
        let capacity: Int
        let moving: Bool
    }

    let paths: [String]
    let capacity: Int
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.controlActiveState) private var controlActiveState
    @State private var frame: Frame?

    var body: some View {
        let moving = !reduceMotion && controlActiveState != .inactive
        let rotation = Rotation(paths: paths, capacity: capacity, moving: moving)
        ZStack {
            if let frame {
                FlowingCoverBackground(paths: frame.paths, active: true, initialImages: frame.images, softened: true)
                    .id(frame.paths)
                    .transition(.opacity)
            }
        }
        .animation(reduceMotion ? nil : .easeOut(duration: 0.55), value: frame?.paths)
        .task(id: rotation) { await rotate(rotation) }
    }

    @MainActor
    private func rotate(_ rotation: Rotation) async {
        let batches = coverWallBatches(rotation.paths, capacity: rotation.capacity)
        guard !batches.isEmpty else { return }
        if frame == nil, let loaded = await load(batches[0], index: 0), !Task.isCancelled { frame = loaded }
        guard rotation.moving, batches.count > 1 else { return }
        var next = ((frame?.index ?? 0) + 1) % batches.count
        while !Task.isCancelled {
            do { try await Task.sleep(for: .seconds(24)) } catch { return }
            if let loaded = await load(batches[next], index: next), !Task.isCancelled { frame = loaded }
            next = (next + 1) % batches.count
        }
    }

    @MainActor
    private func load(_ paths: [String], index: Int) async -> Frame? {
        var images: [String: CGImage] = [:]
        for path in paths {
            guard !Task.isCancelled else { return nil }
            images[path] = await CoverWallArtwork.thumbnail(at: path, softened: true)
        }
        guard !Task.isCancelled, images.count >= CoverWallArtwork.minimumCount else { return nil }
        return Frame(index: index, paths: paths.filter { images[$0] != nil }, images: images)
    }
}

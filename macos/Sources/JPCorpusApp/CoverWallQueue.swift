import Foundation

struct CoverWallSlot: Hashable {
    let row: Int
    let column: Int
}

/// Keep each tile's artwork until it moves out of the viewport. Newly available artwork
/// joins the current rotation without reassigning slots that already have artwork.
struct CoverWallQueue {
    private(set) var pathsBySlot: [CoverWallSlot: String] = [:]
    private var catalog: [String] = []
    private var assigned: Set<String> = []
    private var remaining: ArraySlice<String> = []

    mutating func fill(_ slots: [CoverWallSlot], from paths: [String]) {
        let active = Set(slots)
        pathsBySlot = pathsBySlot.filter { active.contains($0.key) }

        if paths != catalog {
            catalog = paths
            assigned.formIntersection(paths)
            remaining = paths.filter { !assigned.contains($0) }[...]
        }

        guard !catalog.isEmpty else { return }
        for slot in slots where pathsBySlot[slot] == nil {
            if remaining.isEmpty {
                assigned.removeAll(keepingCapacity: true)
                remaining = catalog[...]
            }
            guard let path = remaining.popFirst() else { break }
            pathsBySlot[slot] = path
            assigned.insert(path)
        }
    }
}

/// Spread the full catalog across equally sized batches, including the last batch.
func coverWallBatches(_ paths: [String], capacity: Int) -> [[String]] {
    guard !paths.isEmpty else { return [] }
    let count = 1 + (paths.count - 1) / capacity
    var batches = Array(repeating: [String](), count: count)
    for (index, path) in paths.enumerated() { batches[index % count].append(path) }
    return batches
}

struct CoverWallLayout {
    static let angle = Double.pi / 15
    static let rowCount = 7

    let size: CGSize
    let visibleSlots: [CoverWallSlot]
    let slots: [CoverWallSlot]
    private let tile: CGFloat
    private let step: CGFloat
    private let shifts: [Double]

    init(size: CGSize, elapsed: TimeInterval) {
        self.size = size
        let tile = max(96, size.width * 0.12, size.height * 0.21)
        self.tile = tile
        let step = tile + 9
        self.step = step
        let halfWidth = size.width / 2
        let halfHeight = size.height / 2
        // Transform the window into the grid's coordinates so no covers are queued for invisible rows.
        let corners = [
            CGPoint(x: -halfWidth, y: -halfHeight), CGPoint(x: halfWidth, y: -halfHeight),
            CGPoint(x: halfWidth, y: halfHeight), CGPoint(x: -halfWidth, y: halfHeight)
        ].map { point in
            CGPoint(x: point.x * cos(Self.angle) - point.y * sin(Self.angle),
                    y: point.x * sin(Self.angle) + point.y * cos(Self.angle))
        }

        var shifts: [Double] = []
        var visible: [CoverWallSlot] = []
        var upcoming: [CoverWallSlot] = []
        for row in 0..<Self.rowCount {
            let rate = Self.tilesPerSecond(in: row)
            let shift = Double(row % 3) / 3 - elapsed * rate
            shifts.append(shift)

            let y = Self.top(of: row, step: step)
            guard let span = Self.horizontalSpan(of: corners, in: y...(y + tile)) else { continue }
            let first = Int(floor(span.lowerBound / step + shift))
            let end = Int(ceil(span.upperBound / step + shift))
            guard end > first else { continue }

            visible += (first..<end).map { CoverWallSlot(row: row, column: $0) }
            // Decode the next tiles while they are still outside the visible wall.
            let prefetch = rate > 0 ? (first - 2)..<first : end..<(end + 2)
            upcoming += prefetch.map { CoverWallSlot(row: row, column: $0) }
        }
        self.shifts = shifts
        visibleSlots = visible
        slots = visible + upcoming
    }

    func rect(for slot: CoverWallSlot) -> CGRect {
        CGRect(x: (Double(slot.column) - shifts[slot.row]) * step,
               y: Self.top(of: slot.row, step: step), width: tile, height: tile)
    }

    func horizontalVelocity(in row: Int) -> Double {
        Self.tilesPerSecond(in: row) * step
    }

    private static func tilesPerSecond(in row: Int) -> Double {
        row.isMultiple(of: 2) ? -1.0 / 13.5 : 1.0 / 15.0
    }

    private static func top(of row: Int, step: CGFloat) -> CGFloat {
        (Double(row) - Double(rowCount) / 2) * step
    }

    private static func horizontalSpan(of corners: [CGPoint], in band: ClosedRange<CGFloat>) -> ClosedRange<CGFloat>? {
        var xs = corners.filter { band.contains($0.y) }.map(\.x)
        for (start, end) in zip(corners, corners.dropFirst() + corners.prefix(1)) {
            let edge = min(start.y, end.y)...max(start.y, end.y)
            for y in [band.lowerBound, band.upperBound] where y > edge.lowerBound && y < edge.upperBound {
                let fraction = (y - start.y) / (end.y - start.y)
                xs.append(start.x + fraction * (end.x - start.x))
            }
        }
        guard let left = xs.min(), let right = xs.max() else { return nil }
        return left...right
    }
}

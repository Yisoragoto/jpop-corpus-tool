import AppKit
import SwiftUI

/// 真毛玻璃：`NSVisualEffectView`，窗口**后面**的桌面透上来、被系统模糊（behindWindow），
/// 和 Finder 侧栏、控制中心是同一种材质。不是半透明颜色模仿的。
///
/// 状态固定成 `.active`：默认跟着窗口是否在前台走，切到后台整个窗口会变成一块灰板，
/// 对一个常开着边听边看的播放器来说太突兀。
@MainActor
struct GlassBackground: NSViewRepresentable {
    var material: NSVisualEffectView.Material = .underWindowBackground
    var blending: NSVisualEffectView.BlendingMode = .behindWindow

    func makeNSView(context: Context) -> NSVisualEffectView {
        let view = NSVisualEffectView()
        view.state = .active
        view.material = material
        view.blendingMode = blending
        return view
    }

    func updateNSView(_ view: NSVisualEffectView, context: Context) {
        view.material = material
        view.blendingMode = blending
    }
}

/// 把窗口本身调成适合毛玻璃的样子：标题栏透明、内容铺到标题栏下面。
///
/// 不开「拖背景移动窗口」：这个判断由窗口服务器在按下鼠标之前就做完了，应用里临时关掉也拦不住，
/// 于是时间轴、关系网上一拖，动的是整个窗口。拖窗口用顶上的标题栏 / 工具栏那一条
@MainActor
struct GlassWindowConfigurator: NSViewRepresentable {
    func makeNSView(context: Context) -> NSView {
        let view = NSView()
        DispatchQueue.main.async {
            guard let window = view.window else { return }
            window.titlebarAppearsTransparent = true
            window.styleMask.insert(.fullSizeContentView)
            window.isMovableByWindowBackground = false
        }
        return view
    }

    func updateNSView(_ nsView: NSView, context: Context) {}
}

extension View {
    func glassControlSurface() -> some View {
        modifier(GlassControlSurface())
    }

    /// 整块区域铺毛玻璃（铺满到窗口边缘，包括标题栏下面）
    func glass(_ material: NSVisualEffectView.Material = .underWindowBackground) -> some View {
        background(GlassBackground(material: material).ignoresSafeArea())
    }

    /// 表格、列表去掉自己的不透明底和斑马纹，让下面的毛玻璃透出来
    func clearScrollBackground() -> some View {
        scrollContentBackground(.hidden)
    }

    /// 浮在玻璃上的一张「卡片」：更浅一层的材质 + 圆角 + 细描边 + 轻阴影
    func glassCard(cornerRadius: CGFloat = 14) -> some View {
        background(.regularMaterial, in: RoundedRectangle(cornerRadius: cornerRadius, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                    .strokeBorder(.white.opacity(0.18), lineWidth: 0.5)
                    .allowsHitTesting(false)
            )
            .shadow(color: .black.opacity(0.12), radius: 12, y: 4)
    }
}

private struct GlassControlSurface: ViewModifier {
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

    func body(content: Content) -> some View {
        let base = Color(white: colorScheme == .dark ? 0.13 : 0.97)
        content.background {
            ZStack {
                if !reduceTransparency { Rectangle().fill(.regularMaterial) }
                base.opacity(reduceTransparency ? 1 : 0.84)
            }
            .ignoresSafeArea()
        }
    }
}

/// 封面图（磁盘上的文件）。读不到就是 nil，调用方降级
func loadImage(atPath path: String?) -> NSImage? {
    guard let path, !path.isEmpty else { return nil }
    return NSImage(contentsOfFile: path)
}

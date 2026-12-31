// The line of light, and the dusk it casts over the Mac. One shader draws both.
//
// Everything Luna feels is here: the line trembles with your voice, a point of light runs
// along it while Luna works, it turns amber when Luna needs you, and blooms when done.

import MetalKit

@MainActor final class Light: NSObject, MTKViewDelegate {
    enum Mood { case away, waiting, resting, listening, working, needsYou, done }
    var mood = Mood.away { didSet { if mood == .done && oldValue != .done { bloomed = CACurrentMediaTime() }; wake() } }
    /// How much of the screen's height, from the bottom, falls into dusk.
    var reach: Float = 0 { didSet { wake() } }
    var voice: () -> Float = { 0 }
    /// Set to hear about the next frame that actually reaches the screen.
    var onNextFrame: ((CFTimeInterval) -> Void)?

    let view: MTKView
    private let queue: MTLCommandQueue
    private let pipeline: MTLRenderPipelineState
    private var now = Uniforms()
    private var bloomed = -Double.infinity
    /// How long the light takes to climb through the answer when something is done.
    private static let climb = 1.2
    private var began = CACurrentMediaTime()
    private(set) var frames = Frames()

    struct Uniforms {
        var size = SIMD2<Float>(1, 1)
        var time: Float = 0
        var level: Float = 0
        var tint = SIMD4<Float>(0.74, 0.82, 1, 0) // colour, and how bright the line is
        var reach: Float = 0
        var bloom: Float = 0 // 1 as it leaves the line, 0 once it has gone
        var busy: Float = 0
        var alive: Float = 0
        var fold: Float = 0
    }

    init?(_ frame: NSRect) {
        guard let device = MTLCreateSystemDefaultDevice(), let queue = device.makeCommandQueue(),
              let library = try? device.makeLibrary(source: Self.shader, options: nil) else { return nil }
        let d = MTLRenderPipelineDescriptor()
        d.vertexFunction = library.makeFunction(name: "corner")
        d.fragmentFunction = library.makeFunction(name: "light")
        d.colorAttachments[0].pixelFormat = .bgra8Unorm
        guard let pipeline = try? device.makeRenderPipelineState(descriptor: d) else { return nil }
        (self.queue, self.pipeline) = (queue, pipeline)
        view = MTKView(frame: frame, device: device)
        super.init()
        view.colorPixelFormat = .bgra8Unorm
        view.clearColor = MTLClearColor(red: 0, green: 0, blue: 0, alpha: 0)
        view.layer?.isOpaque = false
        view.preferredFramesPerSecond = NSScreen.main?.maximumFramesPerSecond ?? 120
        view.autoresizingMask = [.width, .height]
        view.isPaused = true
        view.delegate = self
    }

    private func wake() { view.isPaused = false }
    var isDark: Bool { now.reach < 0.002 && now.tint.w < 0.01 }

    func mtkView(_ view: MTKView, drawableSizeWillChange size: CGSize) {}

    func draw(in view: MTKView) {
        let calm = NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
        let (tint, alive, busy): (SIMD4<Float>, Float, Float) = switch mood {
        case .away: ([0.74, 0.82, 1, 0], 0, 0)
        case .waiting: ([1, 0.70, 0.36, 0.55], 0, 0)
        case .resting: ([0.74, 0.82, 1, 0.75], 0.08, 0)
        case .listening: ([0.86, 0.91, 1, 1], calm ? 0.35 : 1, 0)
        case .working: ([0.70, 0.79, 1, 1], 0.14, calm ? 0 : 1)
        case .needsYou: ([1, 0.70, 0.36, 1], 0.05, 0)
        case .done: ([0.80, 0.90, 1, 0.9], 0.08, 0)
        }
        // each value eases toward where it should be, so a change of mind simply bends its path
        let k: Float = 0.16
        now.tint += (tint - now.tint) * (mood == .listening ? 0.45 : k)
        now.reach += (reach - now.reach) * k
        now.alive += (alive - now.alive) * 0.25
        now.busy += (busy - now.busy) * k
        now.level += (voice() - now.level) * 0.4
        now.fold += ((mood == .waiting ? 1 : 0) - now.fold) * k
        now.bloom = calm ? 0 : Float(max(0, 1 - (CACurrentMediaTime() - bloomed) / Self.climb))
        now.time = Float(CACurrentMediaTime() - began)
        let scale = Float(view.window?.backingScaleFactor ?? 2)
        now.size = [Float(view.drawableSize.width) / scale, Float(view.drawableSize.height) / scale]

        guard let pass = view.currentRenderPassDescriptor, let drawable = view.currentDrawable,
              let buffer = queue.makeCommandBuffer(), let encoder = buffer.makeRenderCommandEncoder(descriptor: pass) else { return }
        encoder.setRenderPipelineState(pipeline)
        encoder.setFragmentBytes(&now, length: MemoryLayout<Uniforms>.stride, index: 0)
        encoder.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
        encoder.endEncoding()
        let tell = onNextFrame
        onNextFrame = nil
        drawable.addPresentedHandler { [weak self] shown in
            let at = shown.presentedTime
            DispatchQueue.main.async {
                MainActor.assumeIsolated {
                    guard let self else { return }
                    // zero means macOS never showed this frame, so the next one tells
                    if at > 0 { self.frames.add(at); tell?(at) } else if self.onNextFrame == nil { self.onNextFrame = tell }
                }
            }
        }
        buffer.present(drawable)
        buffer.commit()
        if mood == .away && isDark { view.isPaused = true; frames.pause() }
    }

    /// How regularly frames reach the screen.
    struct Frames {
        private var last: CFTimeInterval = 0
        private(set) var gaps: [Double] = []
        mutating func add(_ at: CFTimeInterval) {
            if last > 0, at > last { gaps.append((at - last) * 1000) }
            last = at
        }
        mutating func pause() { last = 0 }
        mutating func take() -> [Double] { defer { gaps = [] }; return gaps }
    }
    func takeFrames() -> [Double] { frames.take() }

    private static let shader = """
    #include <metal_stdlib>
    using namespace metal;
    struct U { float2 size; float time; float level; float4 tint; float reach; float bloom; float busy; float alive; float fold; };
    struct V { float4 at [[position]]; float2 uv; };

    vertex V corner(uint i [[vertex_id]]) {
        float2 p = float2((i << 1) & 2, i & 2);
        return { float4(p * 2 - 1, 0, 1), p };
    }

    fragment float4 light(V in [[stage_in]], constant U& u [[buffer(0)]]) {
        float2 p = in.uv * u.size;                     // points, from the bottom left
        float mid = (p.x - u.size.x * 0.5) / u.size.x; // -0.5 ... 0.5
        float ground = 20;

        // dusk: near-black at the bottom, gone at the top of its reach
        float top = max(u.reach * u.size.y, 1.0);
        float solid = top * 0.6; // behind the words; above them it is gone within a hand's width
        float column = 1 - smoothstep(350.0, 620.0, abs(mid * u.size.x)); // nothing of the Mac shows through the words
        float dusk = u.reach > 0.001 ? (0.96 + 0.032 * column) * (1 - smoothstep(solid, min(top, solid + 260.0), p.y)) * smoothstep(0.0, 0.12, u.reach) : 0.0;

        // the line: still at rest, alive with the voice
        float env = exp(-mid * mid * 22);
        float wave = sin(p.x * 0.021 + u.time * 8.5) * 0.55 + sin(p.x * 0.047 - u.time * 13) * 0.3 + sin(p.x * 0.009 + u.time * 4) * 0.15;
        float y = ground + env * wave * u.alive * (3 + u.level * 26);
        float d = abs(p.y - y);
        float ends = smoothstep(0.5, 0.36, abs(mid)) ;
        float line = (exp(-d * d * 0.9) + 0.30 * exp(-d * 0.16)) * ends;

        // light rising off it into the content
        float glow = exp(-mid * mid * 9) * exp(-max(p.y - ground, 0.0) / (70 + 120 * u.bloom + 60 * u.level * u.alive)) * (0.20 + 0.5 * u.bloom + 0.25 * u.level * u.alive);
        // when something is done, a band of that light climbs from the line up through the answer
        float gone = 1 - u.bloom;
        float risen = ground + (1 - u.bloom * u.bloom) * max(solid, 160.0);
        float from = p.y - risen;
        glow += u.bloom * smoothstep(0.0, 0.12, gone) * 0.42 * exp(-mid * mid * 9) * exp(-from * from / (from > 0 ? 1800.0 : 16000.0));
        if (p.y < ground) glow *= smoothstep(-6.0, ground, p.y);

        // working: a point of light running along the line
        float run = fract(u.time * 0.55) * 1.3 - 0.65;
        float2 s = float2((mid - run) * u.size.x, p.y - ground);
        float spot = u.busy * (exp(-dot(s, s) * 0.012) + 0.5 * exp(-length(s * float2(0.35, 1)) * 0.07));

        // folded away with a message still waiting: one amber bead, readable on any background
        float bead = u.fold * smoothstep(6.5, 5.0, length(float2(mid * u.size.x, p.y - ground)));
        float halo = u.fold * 0.45 * exp(-max(length(float2(mid * u.size.x, p.y - ground)) - 5.0, 0.0) * 0.16);

        float3 white = mix(u.tint.rgb, float3(1), 0.55);
        float3 c = (white * line + u.tint.rgb * glow + white * spot) * u.tint.w;
        // a grain of noise so the dusk never bands
        float n = fract(sin(dot(p, float2(12.9898, 78.233))) * 43758.5453) / 255.0;
        float a = clamp(dusk + max(c.r, max(c.g, c.b)) * (1 - dusk) * 0.9, 0.0, 1.0);
        float3 night = float3(0.012, 0.018, 0.045) * dusk;
        float4 out = float4(min(night + c * (1 - u.fold), 1.0) + n * dusk, max(a * (1 - u.fold), halo));
        return mix(out, float4(1.0, 0.72, 0.38, 1.0), bead);
    }
    """
}

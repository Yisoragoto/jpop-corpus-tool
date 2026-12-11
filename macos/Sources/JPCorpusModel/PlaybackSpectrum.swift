import Accelerate
import AVFoundation
import Foundation

/// The audio tap owns the FFT scratch buffers. The lock protects only the published bands.
final class PlaybackSpectrum {
    private let count = 1024
    private let setup: FFTSetup?
    private var window = [Float](repeating: 0, count: 1024)
    private var samples = [Float](repeating: 0, count: 1024)
    private var input = [Float](repeating: 0, count: 1024)
    private var real = [Float](repeating: 0, count: 512)
    private var imag = [Float](repeating: 0, count: 512)
    private var power = [Float](repeating: 0, count: 512)
    private var cursor = 0
    private var sampleRate: Double = 0
    private var bins: [Range<Int>] = []
    private let lock = NSLock()
    private var bands = [Float](repeating: 0, count: 48)

    init() {
        setup = vDSP_create_fftsetup(vDSP_Length(10), FFTRadix(kFFTRadix2))
        vDSP_hann_window(&window, vDSP_Length(1024), Int32(vDSP_HANN_DENORM))
    }

    deinit { if let setup { vDSP_destroy_fftsetup(setup) } }

    func consume(_ buffer: AVAudioPCMBuffer) {
        guard let channels = buffer.floatChannelData, let setup else { return }
        let channelCount = Int(buffer.format.channelCount)
        guard channelCount > 0 else { return }
        let rate = buffer.format.sampleRate
        guard rate.isFinite, rate > 0 else { return }
        if rate != sampleRate { configureBands(sampleRate: rate) }

        let interleaved = buffer.format.isInterleaved
        let stride = interleaved ? channelCount : 1
        let scale = 1 / Float(channelCount)
        let frameCount = Int(buffer.frameLength)
        var offset = 0
        while offset < frameCount {
            let length = min(count - cursor, frameCount - offset)
            samples.withUnsafeMutableBufferPointer { scratch in
                let target = scratch.baseAddress!.advanced(by: cursor)
                var unity: Float = 1
                vDSP_vsmul(channels[0].advanced(by: offset * stride), stride, &unity, target, 1, vDSP_Length(length))
                for channel in 1..<channelCount {
                    let source = interleaved ? channels[0].advanced(by: offset * stride + channel)
                                             : channels[channel].advanced(by: offset)
                    vDSP_vadd(target, 1, source, stride, target, 1, vDSP_Length(length))
                }
                if channelCount > 1 {
                    var gain = scale
                    vDSP_vsmul(target, 1, &gain, target, 1, vDSP_Length(length))
                }
            }
            offset += length
            cursor += length
            if cursor == count {
                cursor = 0
                analyze(setup: setup)
            }
        }
    }

    private func configureBands(sampleRate: Double) {
        self.sampleRate = sampleRate
        cursor = 0
        let nyquist = sampleRate / 2
        let binHz = sampleRate / Double(count)
        let limit = count / 2
        var previous = max(1, Int(min(Double(limit), 30 / binHz)))
        bins = (0..<48).map { band in
            let hz = 30 * pow(max(1, nyquist / 30), Double(band + 1) / 48)
            let end = min(limit, max(previous + 1, Int(min(Double(limit), hz / binHz))))
            defer { previous = end }
            return previous..<end
        }
    }

    private func analyze(setup: FFTSetup) {
        vDSP_vmul(samples, 1, window, 1, &input, 1, vDSP_Length(count))
        input.withUnsafeBufferPointer { source in
            source.baseAddress!.withMemoryRebound(to: DSPComplex.self, capacity: 512) { packed in
                real.withUnsafeMutableBufferPointer { realBuffer in
                    imag.withUnsafeMutableBufferPointer { imagBuffer in
                        var split = DSPSplitComplex(realp: realBuffer.baseAddress!, imagp: imagBuffer.baseAddress!)
                        vDSP_ctoz(packed, 2, &split, 1, vDSP_Length(512))
                        vDSP_fft_zrip(setup, &split, 1, vDSP_Length(10), FFTDirection(FFT_FORWARD))
                        vDSP_zvmags(&split, 1, &power, 1, vDSP_Length(512))
                    }
                }
            }
        }
        let result = power.withUnsafeBufferPointer { values in
            bins.map { range -> Float in
                guard !range.isEmpty else { return 0 }
                var peak: Float = 0
                vDSP_maxv(values.baseAddress!.advanced(by: range.lowerBound), 1, &peak, vDSP_Length(range.count))
                // The real FFT includes a factor of two. Scale to a single-sided amplitude.
                let amplitude = sqrt(peak) / Float(count)
                return amplitude > 0 ? min(1, max(0, (20 * log10(amplitude) + 70) / 70)) : 0
            }
        }
        lock.lock(); bands = result; lock.unlock()
    }

    func snapshot() -> [Float] {
        lock.lock(); defer { lock.unlock() }
        return bands
    }

    func clear() {
        lock.lock(); bands = Array(repeating: 0, count: 48); lock.unlock()
    }
}

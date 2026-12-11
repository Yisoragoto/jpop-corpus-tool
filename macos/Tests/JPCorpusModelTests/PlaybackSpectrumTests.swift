import AVFoundation
import XCTest
@testable import JPCorpusModel

final class PlaybackSpectrumTests: XCTestCase {
    func testSilenceToneAndChannelCancellationWithoutAudioDevice() throws {
        let format = try XCTUnwrap(AVAudioFormat(standardFormatWithSampleRate: 48000, channels: 2))
        let buffer = try XCTUnwrap(AVAudioPCMBuffer(pcmFormat: format, frameCapacity: 1024))
        let channels = try XCTUnwrap(buffer.floatChannelData)
        buffer.frameLength = 1024
        for index in 0..<1024 { channels[0][index] = 0; channels[1][index] = 0 }
        let spectrum = PlaybackSpectrum()
        spectrum.consume(buffer)
        XCTAssertEqual(spectrum.snapshot(), Array(repeating: 0, count: 48))
        for index in 0..<1024 {
            let value = Float(sin(2 * .pi * 440 * Double(index) / 48000))
            channels[0][index] = value; channels[1][index] = value
        }
        spectrum.consume(buffer)
        let bands = spectrum.snapshot()
        XCTAssertEqual(bands.count, 48)
        XCTAssertTrue(bands.allSatisfy { $0.isFinite && (0...1).contains($0) })
        XCTAssertGreaterThan(bands.max() ?? 0, 0.7)
        XCTAssertLessThan(bands.last ?? 1, 0.1)
        for index in 0..<1024 { channels[1][index] = -channels[0][index] }
        spectrum.consume(buffer)
        XCTAssertEqual(spectrum.snapshot(), Array(repeating: 0, count: 48))
        spectrum.clear()
        XCTAssertEqual(spectrum.snapshot().count, 48)
    }

    func testInterleavedChunksMatchPlanarFFTWindow() throws {
        let planarFormat = try XCTUnwrap(AVAudioFormat(standardFormatWithSampleRate: 48000, channels: 2))
        let interleavedFormat = try XCTUnwrap(AVAudioFormat(commonFormat: .pcmFormatFloat32,
                                                            sampleRate: 48000, channels: 2, interleaved: true))
        func tone(_ index: Int, frequency: Double) -> Float {
            Float(sin(2 * .pi * frequency * Double(index) / 48000))
        }
        let full = try XCTUnwrap(AVAudioPCMBuffer(pcmFormat: planarFormat, frameCapacity: 1024))
        full.frameLength = 1024
        let planar = try XCTUnwrap(full.floatChannelData)
        for frame in 0..<1024 {
            planar[0][frame] = tone(frame, frequency: 440)
            planar[1][frame] = tone(frame, frequency: 880)
        }
        let reference = PlaybackSpectrum()
        reference.consume(full)

        let chunked = PlaybackSpectrum()
        for range in [0..<333, 333..<1024] {
            let frames = AVAudioFrameCount(range.count)
            let chunk = try XCTUnwrap(AVAudioPCMBuffer(pcmFormat: interleavedFormat, frameCapacity: frames))
            chunk.frameLength = frames
            let stereo = try XCTUnwrap(chunk.floatChannelData)[0]
            for (offset, frame) in range.enumerated() {
                stereo[offset * 2] = tone(frame, frequency: 440)
                stereo[offset * 2 + 1] = tone(frame, frequency: 880)
            }
            chunked.consume(chunk)
        }

        XCTAssertGreaterThan(chunked.snapshot().max() ?? 0, 0.7)
        for (expected, actual) in zip(reference.snapshot(), chunked.snapshot()) {
            XCTAssertEqual(actual, expected, accuracy: 0.0001)
        }
    }
}

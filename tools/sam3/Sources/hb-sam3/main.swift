// hb-sam3: Textprompt-Erkennung (SAM 3.1, MLX) auf jedem n-ten Frame eines Videos.
//
//   hb-sam3 detect --weights DIR --video FILE [--from N] [--to N] [--step N]
//                  [--text ball] [--threshold 0.5]
//       stdout: CSV "frame,time_s,x1,y1,x2,y2,score" (Bildpixel), eine Zeile je Fund
//       stderr: Fortschritt und Zeiten
//   hb-sam3 bench --weights DIR --video FILE [--from N] [--frames 5] [--text ball]
//       misst Laden, Encoder und Erkennung je Bild (stderr), Ergebnis-Zeile auf stdout:
//       "bench load_s=.. encode_ms=.. detect_ms=.. frames=.."
//
// Frame-Nummern zählen die Bilder der Videospur in Dekodierreihenfolge ab 0, wie `hb`.
import AVFoundation
import CoreMedia
import CoreVideo
import Foundation
import SAM31

struct Failure: Error, CustomStringConvertible { let description: String }

func log(_ s: String) { FileHandle.standardError.write(Data((s + "\n").utf8)) }

/// Command-line options "--key value".
struct Options {
    var values: [String: String] = [:]
    init(_ args: ArraySlice<String>) throws {
        var it = args.makeIterator()
        while let a = it.next() {
            guard a.hasPrefix("--"), let v = it.next() else { throw Failure(description: "Option erwartet: \(a)") }
            values[String(a.dropFirst(2))] = v
        }
    }
    func str(_ k: String, _ d: String? = nil) throws -> String {
        if let v = values[k] ?? d { return v }
        throw Failure(description: "--\(k) fehlt")
    }
    func int(_ k: String, _ d: Int) throws -> Int {
        guard let v = values[k] else { return d }
        guard let n = Int(v) else { throw Failure(description: "--\(k): keine Zahl") }
        return n
    }
    func float(_ k: String, _ d: Float) throws -> Float {
        guard let v = values[k] else { return d }
        guard let n = Float(v) else { throw Failure(description: "--\(k): keine Zahl") }
        return n
    }
}

/// Sequential frames of the video track with presentation times.
final class FrameReader {
    let reader: AVAssetReader
    let output: AVAssetReaderTrackOutput
    var index = -1

    init(path: String) async throws {
        let asset = AVURLAsset(url: URL(fileURLWithPath: path))
        guard let track = try await asset.loadTracks(withMediaType: .video).first else {
            throw Failure(description: "keine Videospur: \(path)")
        }
        reader = try AVAssetReader(asset: asset)
        output = AVAssetReaderTrackOutput(
            track: track, outputSettings: [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA])
        output.alwaysCopiesSampleData = false
        reader.add(output)
        guard reader.startReading() else {
            throw Failure(description: "Video nicht lesbar: \(reader.error?.localizedDescription ?? "?")")
        }
    }

    /// Next frame (index, time in s, image); nil at the end.
    func next() -> (Int, Double, CVPixelBuffer)? {
        while let sample = output.copyNextSampleBuffer() {
            guard let buf = CMSampleBufferGetImageBuffer(sample) else { continue }
            index += 1
            return (index, CMSampleBufferGetPresentationTimeStamp(sample).seconds, buf)
        }
        return nil
    }
}

func detect(_ o: Options) async throws {
    let from = try o.int("from", 0), to = try o.int("to", Int.max), step = max(1, try o.int("step", 5))
    let text = try o.str("text", "ball"), threshold = try o.float("threshold", 0.5)
    let t0 = Date()
    let model = try await SAM31Model.load(from: URL(fileURLWithPath: try o.str("weights"), isDirectory: true))
    log(String(format: "Modell geladen in %.1f s", Date().timeIntervalSince(t0)))
    let frames = try await FrameReader(path: try o.str("video"))
    print("frame,time_s,x1,y1,x2,y2,score")
    var done = 0
    var spent = 0.0
    let start = Date()
    while let (i, t, buf) = frames.next() {
        if i > to { break }
        if i < from || (i - from) % step != 0 { continue }
        let t1 = Date()
        let feat = try await model.encode(.pixelBuffer(buf))
        let dets = try await model.detect(feat, text: text, scoreThreshold: threshold)
        spent += Date().timeIntervalSince(t1)
        for d in dets {
            let b = d.box
            print(String(format: "%d,%.4f,%.1f,%.1f,%.1f,%.1f,%.3f", i, t, b.minX, b.minY, b.maxX, b.maxY, d.score))
        }
        done += 1
        if done % 25 == 0 {
            fflush(stdout)
            log(String(format: "  %d Bilder (Frame %d, %.0f s Video), %.2f s je Bild, gesamt %.0f s", done, i, t,
                       spent / Double(done), Date().timeIntervalSince(start)))
        }
    }
    fflush(stdout)
    log(String(format: "Fertig: %d Bilder, %.2f s je Bild (Modell), %.0f s gesamt", done,
               done > 0 ? spent / Double(done) : 0, Date().timeIntervalSince(start)))
}

func bench(_ o: Options) async throws {
    let from = try o.int("from", 0), n = try o.int("frames", 5)
    let text = try o.str("text", "ball")
    let t0 = Date()
    let model = try await SAM31Model.load(from: URL(fileURLWithPath: try o.str("weights"), isDirectory: true))
    let load = Date().timeIntervalSince(t0)
    let frames = try await FrameReader(path: try o.str("video"))
    var enc = 0.0, det = 0.0, k = 0, found = 0
    while let (i, _, buf) = frames.next() {
        if i < from { continue }
        let t1 = Date()
        let feat = try await model.encode(.pixelBuffer(buf))
        let t2 = Date()
        let dets = try await model.detect(feat, text: text, scoreThreshold: 0.5)
        let t3 = Date()
        if k > 0 { // the first frame includes warm-up
            enc += t2.timeIntervalSince(t1)
            det += t3.timeIntervalSince(t2)
        }
        found += dets.count
        log(String(format: "  Frame %d: Encoder %.0f ms, Erkennung %.0f ms, %d Funde", i,
                   t2.timeIntervalSince(t1) * 1000, t3.timeIntervalSince(t2) * 1000, dets.count))
        k += 1
        if k > n { break }
    }
    let m = Double(max(1, k - 1))
    print(String(format: "bench load_s=%.1f encode_ms=%.0f detect_ms=%.0f frames=%d found=%d", load,
                 enc / m * 1000, det / m * 1000, k, found))
}

let args = CommandLine.arguments.dropFirst()
do {
    guard let cmd = args.first else { throw Failure(description: "Befehl fehlt: detect | bench") }
    let o = try Options(args.dropFirst())
    switch cmd {
    case "detect": try await detect(o)
    case "bench": try await bench(o)
    case "version": print("hb-sam3 1")
    default: throw Failure(description: "unbekannter Befehl \(cmd)")
    }
} catch {
    log("hb-sam3: \(error)")
    exit(1)
}

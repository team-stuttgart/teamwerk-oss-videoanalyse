// hb-sam3: Textprompt-Erkennung (SAM 3.1, MLX) auf jedem n-ten Frame eines Videos.
//
//   hb-sam3 detect --weights DIR --video FILE [--from N] [--to N] [--step N]
//                  [--text ball] [--threshold 0.5]
//       stdout: CSV "frame,time_s,x1,y1,x2,y2,score" (Bildpixel), eine Zeile je Fund
//       stderr: Fortschritt und Zeiten
//   hb-sam3 serve --weights DIR --video FILE [--text ball] [--threshold 0.5]
//       stdin: je Zeile "<Nummer>,<Zeit in s>" eines Bildes, beliebige Reihenfolge; gesucht
//       wird nach der Zeit, die Nummer kommt nur zurück
//       stdout: je Nummer die CSV-Zeilen wie bei detect, dann "end,<Nummer>"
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

/// Frames of the video track with presentation times, in order.
final class FrameReader {
    /// Decoding this much video (s) in passing is cheaper than opening a new reader.
    static let skipAhead = 4.0
    /// Frames before the wanted one a new reader starts with (s): its first frame carries the
    /// start time instead of its own.
    static let lead = 0.2
    /// Times agree within this (s); the caller's are rounded to milliseconds.
    static let sameTime = 0.002

    let asset: AVURLAsset
    let track: AVAssetTrack
    var reader: AVAssetReader
    var output: AVAssetReaderTrackOutput
    var index = -1
    /// time of the last frame read
    var time = -1.0

    init(path: String) async throws {
        asset = AVURLAsset(url: URL(fileURLWithPath: path))
        guard let t = try await asset.loadTracks(withMediaType: .video).first else {
            throw Failure(description: "keine Videospur: \(path)")
        }
        track = t
        (reader, output) = try Self.open(asset, track, from: 0)
    }

    static func open(_ asset: AVAsset, _ track: AVAssetTrack, from: Double) throws
        -> (AVAssetReader, AVAssetReaderTrackOutput)
    {
        let r = try AVAssetReader(asset: asset)
        let o = AVAssetReaderTrackOutput(
            track: track, outputSettings: [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA])
        o.alwaysCopiesSampleData = false
        r.add(o)
        if from > 0 {
            r.timeRange = CMTimeRange(start: CMTime(seconds: from, preferredTimescale: 90000), end: .positiveInfinity)
        }
        guard r.startReading() else {
            throw Failure(description: "Video nicht lesbar: \(r.error?.localizedDescription ?? "?")")
        }
        return (r, o)
    }

    /// Next frame (index, time in s, image); nil at the end. The index holds until `frame(at:)`.
    func next() -> (Int, Double, CVPixelBuffer)? {
        while let sample = output.copyNextSampleBuffer() {
            guard let buf = CMSampleBufferGetImageBuffer(sample) else { continue }
            index += 1
            time = CMSampleBufferGetPresentationTimeStamp(sample).seconds
            return (index, time, buf)
        }
        return nil
    }

    /// The frame shown from time `t` on, without decoding everything before it. By time, not by
    /// number: the decoder adds a frame for an empty edit at the start of the file, so numbers
    /// cannot be told from the samples; times also hold with a variable frame rate.
    func frame(at t: Double) throws -> CVPixelBuffer {
        if t <= time + Self.sameTime || t > time + Self.skipAhead {
            reader.cancelReading()
            (reader, output) = try Self.open(asset, track, from: t - Self.lead)
        }
        while let (_, pts, buf) = next(), pts <= t + Self.sameTime {
            if pts >= t - Self.sameTime { return buf }
        }
        throw Failure(description: String(format: "kein Bild bei %.3f s im Video", t))
    }
}

func loadModel(_ o: Options) async throws -> SAM31Model {
    try await SAM31Model.load(from: URL(fileURLWithPath: try o.str("weights"), isDirectory: true))
}

func row(_ i: Int, _ t: Double, _ d: Detection) -> String {
    let b = d.box
    return String(format: "%d,%.4f,%.1f,%.1f,%.1f,%.1f,%.3f", i, t, b.minX, b.minY, b.maxX, b.maxY, d.score)
}

/// One process for many short windows: the caller asks for frame after frame and stops where
/// it knows enough.
func serve(_ o: Options) async throws {
    let text = try o.str("text", "ball"), threshold = try o.float("threshold", 0.5)
    let model = try await loadModel(o)
    let frames = try await FrameReader(path: try o.str("video"))
    while let line = readLine() {
        let f = line.split(separator: ",")
        guard f.count == 2, let n = Int(f[0]), let t = Double(f[1]) else {
            throw Failure(description: "Frame,Zeit erwartet: \(line)")
        }
        let feat = try await model.encode(.pixelBuffer(try frames.frame(at: t)))
        for d in try await model.detect(feat, text: text, scoreThreshold: threshold) { print(row(n, t, d)) }
        print("end,\(n)")
        fflush(stdout)
    }
}

func detect(_ o: Options) async throws {
    let from = try o.int("from", 0), to = try o.int("to", Int.max), step = max(1, try o.int("step", 5))
    let text = try o.str("text", "ball"), threshold = try o.float("threshold", 0.5)
    let t0 = Date()
    let model = try await loadModel(o)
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
        for d in dets { print(row(i, t, d)) }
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
    let model = try await loadModel(o)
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
    guard let cmd = args.first else { throw Failure(description: "Befehl fehlt: detect | serve | bench") }
    let o = try Options(args.dropFirst())
    switch cmd {
    case "detect": try await detect(o)
    case "serve": try await serve(o)
    case "bench": try await bench(o)
    case "version": print("hb-sam3 2")
    default: throw Failure(description: "unbekannter Befehl \(cmd)")
    }
} catch {
    log("hb-sam3: \(error)")
    exit(1)
}

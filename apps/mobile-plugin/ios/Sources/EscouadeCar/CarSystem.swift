import AVFoundation
import CarPlay
import Foundation
import Speech

/// The car's screen: CarPlay's interface controller.
public final class CarInterfaceScreens: CarScreens {
    private weak var interface: CPInterfaceController?

    public init(_ interface: CPInterfaceController) {
        self.interface = interface
    }

    public func setRoot(_ template: CPTemplate) {
        interface?.setRootTemplate(template, animated: false, completion: nil)
    }

    public func push(_ template: CPTemplate) {
        interface?.pushTemplate(template, animated: true, completion: nil)
    }

    public func popToRoot() {
        interface?.popToRootTemplate(animated: true, completion: nil)
    }

    public func present(_ template: CPTemplate) {
        interface?.presentTemplate(template, animated: true, completion: nil)
    }

    public func dismiss() {
        interface?.dismissTemplate(animated: true, completion: nil)
    }
}

/// The audio session of a call (`playAndRecord`, mode `voiceChat`: the system's echo suppression, the car's microphone
/// and speakers by CarPlay), held only during the exchange; the microphone in 20 ms frames at 48 kHz, mono; Escouade's
/// voice played as it comes. Nothing is written: the sound stays in memory.
public final class CarSystemAudio: CarAudio {
    enum CaptureError: Error { case noMicrophone }

    public static let rate: Double = 48_000
    public static let frame = 960

    private let engine = AVAudioEngine()
    private let player = AVAudioPlayerNode()
    private let format = AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: CarSystemAudio.rate, channels: 1,
                                       interleaved: false)!
    private let lock = NSLock()
    private var pending: [Float] = []
    private var converter: AVAudioConverter?
    private var capturing = false
    private var wired = false
    public private(set) var isActive = false

    public init() {}

    public func activate() throws {
        let session = AVAudioSession.sharedInstance()
        try session.setCategory(.playAndRecord, mode: .voiceChat, options: [.allowBluetooth, .duckOthers])
        try session.setActive(true)
        if !wired {
            // The echo of the car's speakers taken out of the microphone, before the engine first starts.
            try? engine.inputNode.setVoiceProcessingEnabled(true)
            engine.attach(player)
            engine.connect(player, to: engine.mainMixerNode, format: format)
            wired = true
        }
        isActive = true
    }

    public func deactivate() {
        stopCapture()
        stopPlaying()
        if engine.isRunning { engine.stop() }
        if isActive {
            // The music or the radio comes back.
            try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
        }
        isActive = false
    }

    private func run() throws {
        if !engine.isRunning {
            engine.prepare()
            try engine.start()
        }
    }

    public func startCapture(_ frame: @escaping ([Float]) -> Void) throws {
        guard !capturing else { return }
        let input = engine.inputNode
        let inFormat = input.outputFormat(forBus: 0)
        // Without the right to the microphone (ESC-985), or without a microphone, the format is empty: a tap on it would
        // stop the app.
        guard AVAudioSession.sharedInstance().recordPermission == .granted, inFormat.sampleRate > 0, inFormat.channelCount > 0
        else { throw CaptureError.noMicrophone }
        converter = AVAudioConverter(from: inFormat, to: format)
        lock.lock()
        pending.removeAll()
        lock.unlock()
        input.installTap(onBus: 0, bufferSize: 1024, format: inFormat) { [weak self] buffer, _ in
            self?.convert(buffer, frame)
        }
        capturing = true
        try run()
    }

    private func convert(_ buffer: AVAudioPCMBuffer, _ frame: ([Float]) -> Void) {
        guard let converter else { return }
        let ratio = format.sampleRate / buffer.format.sampleRate
        let capacity = AVAudioFrameCount(Double(buffer.frameLength) * ratio) + 64
        guard let out = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: capacity) else { return }
        var given = false
        var error: NSError?
        converter.convert(to: out, error: &error) { _, status in
            if given {
                status.pointee = .noDataNow
                return nil
            }
            given = true
            status.pointee = .haveData
            return buffer
        }
        guard error == nil, let channel = out.floatChannelData else { return }
        let samples = Array(UnsafeBufferPointer(start: channel[0], count: Int(out.frameLength)))
        lock.lock()
        pending.append(contentsOf: samples)
        var frames: [[Float]] = []
        while pending.count >= Self.frame {
            frames.append(Array(pending.prefix(Self.frame)))
            pending.removeFirst(Self.frame)
        }
        lock.unlock()
        frames.forEach(frame)
    }

    public func stopCapture() {
        guard capturing else { return }
        engine.inputNode.removeTap(onBus: 0)
        capturing = false
        lock.lock()
        pending.removeAll()
        lock.unlock()
    }

    public func play(_ pcm: [Float]) {
        guard !pcm.isEmpty, let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: AVAudioFrameCount(pcm.count)),
              let channel = buffer.floatChannelData else { return }
        buffer.frameLength = AVAudioFrameCount(pcm.count)
        pcm.withUnsafeBufferPointer { channel[0].update(from: $0.baseAddress!, count: pcm.count) }
        guard (try? run()) != nil else { return }
        player.scheduleBuffer(buffer, completionHandler: nil)
        if !player.isPlaying { player.play() }
    }

    public func stopPlaying() {
        player.stop()
    }
}

/// The fallback V3: the iPhone's recognizer, **on the device** only (`requiresOnDeviceRecognition`: the sound never
/// leaves the phone, as M9 wants); the end of a sentence by 1.5 s without a new word.
public final class CarSystemEars: CarEars {
    private var engine: AVAudioEngine?
    private var request: SFSpeechAudioBufferRecognitionRequest?
    private var task: SFSpeechRecognitionTask?
    private var silence: DispatchWorkItem?
    private var answer: ((String?) -> Void)?
    private var last = ""

    public init() {}

    public enum Refusal: Error {
        case notOnDevice
        case notAllowed
    }

    public func listen(lang: String, heard: @escaping (String?) -> Void) throws {
        stop()
        guard SFSpeechRecognizer.authorizationStatus() == .authorized else {
            SFSpeechRecognizer.requestAuthorization { _ in }
            throw Refusal.notAllowed
        }
        guard let recognizer = SFSpeechRecognizer(locale: Locale(identifier: lang)), recognizer.isAvailable,
              recognizer.supportsOnDeviceRecognition else { throw Refusal.notOnDevice }
        let request = SFSpeechAudioBufferRecognitionRequest()
        request.shouldReportPartialResults = true
        request.requiresOnDeviceRecognition = true
        let engine = AVAudioEngine()
        let input = engine.inputNode
        input.installTap(onBus: 0, bufferSize: 1024, format: input.outputFormat(forBus: 0)) { buffer, _ in
            request.append(buffer)
        }
        engine.prepare()
        try engine.start()
        self.engine = engine
        self.request = request
        answer = heard
        last = ""
        task = recognizer.recognitionTask(with: request) { [weak self] result, error in
            DispatchQueue.main.async {
                guard let self, self.request === request else { return }
                if let result {
                    self.last = result.bestTranscription.formattedString
                    if result.isFinal { return self.end(self.last) }
                    self.waitSilence()
                } else if error != nil {
                    self.end(self.last)
                }
            }
        }
        // Nothing said in 8 s: nothing heard.
        waitSilence(8)
    }

    private func waitSilence(_ seconds: TimeInterval = 1.5) {
        silence?.cancel()
        let item = DispatchWorkItem { [weak self] in
            guard let self else { return }
            self.end(self.last)
        }
        silence = item
        DispatchQueue.main.asyncAfter(deadline: .now() + seconds, execute: item)
    }

    private func end(_ text: String) {
        let answer = self.answer
        stop()
        answer?(text.isEmpty ? nil : text)
    }

    public func stop() {
        silence?.cancel()
        silence = nil
        answer = nil
        engine?.stop()
        engine?.inputNode.removeTap(onBus: 0)
        request?.endAudio()
        task?.cancel()
        engine = nil
        request = nil
        task = nil
    }
}

/// The service phrases, by the iPhone's synthesis (never an agent's answer: that one is Escouade's voice).
public final class CarSystemMouth: CarMouth {
    private let synthesizer = AVSpeechSynthesizer()

    public init() {}

    public func say(_ text: String, lang: String) {
        let utterance = AVSpeechUtterance(string: text)
        utterance.voice = AVSpeechSynthesisVoice(language: lang)
        synthesizer.speak(utterance)
    }

    public func hush() {
        synthesizer.stopSpeaking(at: .immediate)
    }
}

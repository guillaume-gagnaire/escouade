import CarPlay
import Foundation

// CAR-4 (ESC-726, docs/CAR.md § 3, 4, 5 and 8.2): Escouade under CarPlay, in the category of the voice-based
// conversation alone. A « WhatsApp » of the agents that run: their list (`CPListTemplate`, from `car_agents`), then the
// call of the one touched (`CPVoiceControlTemplate`), with Escouade's voice. Everything in this module is the car's
// logic, written against the protocols below: the CarPlay scene of the plugin (EscouadeMobilePlugin) gives it the Rust
// of the phone (CAR-2), the audio session and the recognizer of the iPhone; the XCTest gives it fakes.

/// What a line of the list is (`car_agents`, § 5.1).
public enum CarLineKind: Equatable {
    /// The Overseer, first when it exists.
    case overseer
    /// An agent launched.
    case agent
    /// A space whose policy shows numbers only (`servers.aggregateView`): not called.
    case space
}

/// Where an agent of the list stands.
public enum CarLineState: Equatable {
    case waiting
    case working
}

/// A line of the list: a name, a project, a state; never a message's text, never an image.
public struct CarLine: Equatable {
    public let id: String
    public let kind: CarLineKind
    public let name: String
    public let project: String?
    public let state: CarLineState
    public let count: UInt32?

    public init(id: String, kind: CarLineKind, name: String, project: String? = nil, state: CarLineState, count: UInt32? = nil) {
        self.id = id
        self.kind = kind
        self.name = name
        self.project = project
        self.state = state
        self.count = count
    }
}

/// Who is called.
public enum CarCallee: Equatable {
    case overseer
    case agent(String)
}

/// What the other side of a call does.
public enum CarPhase: Equatable {
    /// « Je t'écoute ».
    case listening
    /// « Il réfléchit ».
    case thinking
    /// « Il te parle ».
    case speaking
}

/// Why a call ended.
public enum CarEnd: Equatable {
    /// The phone hung up.
    case hungUp
    /// The core hung up: its word (`idle`, `replaced`, `failed`…).
    case byCore(String?)
    case revoked
    case stopped
    /// The flow could not be reopened after a cut.
    case failed
}

/// What a call's flow tells (CAR-2's `VoiceEvent`).
public enum CarFlowEvent: Equatable {
    case state(CarPhase)
    /// An Opus packet of Escouade's voice.
    case audio(Data)
    /// The tunnel is down: what is said is held (two minutes at most).
    case reconnecting
    case resumed
    /// What was said without the tunnel was given up: « pas envoyé, redis-le ».
    case notSent
    case closed(CarEnd)
}

/// Why a call of the core failed (CAR-2's `CarError`).
public enum CarFailure: Error, Equatable {
    /// No answer: the tunnel is down, or the core does not answer.
    case unreachable
    /// The core said no (`code`: its word, like `policy`).
    case refused(String)
    case revoked
    case stopped
    case busy
    case closed
    case other(String)
}

/// A call's flow, both ways (CAR-2's `MobileCarVoice`).
public protocol CarFlow: AnyObject {
    func send(_ opus: Data) throws
    /// « Arrêter »: the core stops its reading (`car_voice_interrupt`).
    func interrupt() throws
    /// The next event, waiting up to `timeoutMs`; nil when nothing came.
    func nextEvent(timeoutMs: UInt32) -> CarFlowEvent?
    func hangUp()
}

/// A space of the phone whose car mode is on (CAR-2's `MobileCar`): blocking calls, made off the main thread.
public protocol CarSpace: AnyObject {
    var id: String { get }
    var name: String { get }
    func agents() throws -> [CarLine]
    func call(_ callee: CarCallee) throws -> CarFlow
    /// The fallback V3: what the phone heard by itself, sent to an agent as a message `origin: car`.
    func sendText(agent: String, text: String) throws
    func setDriving(_ driving: Bool)
}

/// The sound of a call in Opus, 48 kHz, mono, 960 samples (20 ms) a packet.
public protocol CarCodec: AnyObject {
    func encode(_ pcm: [Float]) throws -> Data
    func decode(_ opus: Data) throws -> [Float]
}

/// The audio session (`playAndRecord`, mode `voiceChat`: the system's echo suppression), the microphone and the
/// speaker. Held only during the exchange.
public protocol CarAudio: AnyObject {
    var isActive: Bool { get }
    func activate() throws
    func deactivate()
    /// The microphone, 960 samples at 48 kHz at a time, on the audio thread.
    func startCapture(_ frame: @escaping ([Float]) -> Void) throws
    func stopCapture()
    func play(_ pcm: [Float])
    func stopPlaying()
}

/// The fallback V3: the iPhone's recognizer, on the device.
public protocol CarEars: AnyObject {
    /// Hears one sentence; `heard` is called once on the main thread, with nil when nothing was heard.
    func listen(lang: String, heard: @escaping (String?) -> Void) throws
    func stop()
}

/// The service phrases alone (« pas de réseau, je réessaie »), by the iPhone's synthesis.
public protocol CarMouth: AnyObject {
    func say(_ text: String, lang: String)
    func hush()
}

/// The car's screen (`CPInterfaceController`).
public protocol CarScreens: AnyObject {
    func setRoot(_ template: CPTemplate)
    func push(_ template: CPTemplate)
    func popToRoot()
    func present(_ template: CPTemplate)
    func dismiss()
}

/// Where the work goes: blocking calls off the main thread, the templates on it, and the timers.
public protocol CarWork {
    func background(_ work: @escaping () -> Void)
    func main(_ work: @escaping () -> Void)
    func after(_ seconds: TimeInterval, _ work: @escaping () -> Void)
}

/// The dispatch queues.
public struct CarQueues: CarWork {
    public init() {}

    public func background(_ work: @escaping () -> Void) {
        DispatchQueue.global(qos: .userInitiated).async(execute: work)
    }

    public func main(_ work: @escaping () -> Void) {
        DispatchQueue.main.async(execute: work)
    }

    public func after(_ seconds: TimeInterval, _ work: @escaping () -> Void) {
        DispatchQueue.main.asyncAfter(deadline: .now() + seconds, execute: work)
    }
}

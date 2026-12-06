import CarPlay
import EscouadeCar
import EscouadeMobileCore
import Foundation
import UIKit

// CAR-4 (ESC-726): the CarPlay scene, in the category of the voice-based conversation alone
// (`com.apple.developer.carplay-voice-based-conversation`). Its logic is EscouadeCar's (tested by XCTest); here, what
// it is given: the spaces whose car mode is on, their ways (the Rust of the phone, CAR-2), the iPhone's audio session,
// recognizer and synthesis. No WebView: the scene lives with the phone locked.

// ---------- the bytes between Swift and the Rust's bindings ----------

private func data(_ d: Data) -> Data { d }
private func data(_ a: [UInt8]) -> Data { Data(a) }
private func bytes(_ d: Data) -> Data { d }
private func bytes(_ d: Data) -> [UInt8] { [UInt8](d) }

/// The Rust's error (`CarError.<Variant>`) as the car's logic reads it.
private func failure(_ error: Error) -> CarFailure {
    let label = Mirror(reflecting: error).children.first?.label ?? "\(error)"
    switch label.lowercased() {
    case "unreachable": return .unreachable
    case "revoked": return .revoked
    case "stopped": return .stopped
    case "busy": return .busy
    case "closed": return .closed
    case "refused", "failed", "version": return .refused(label)
    default: return .other(label)
    }
}

/// A call's flow (`MobileCarVoice`).
final class RustCarFlow: CarFlow {
    private let voice: MobileCarVoice

    init(_ voice: MobileCarVoice) {
        self.voice = voice
    }

    func send(_ opus: Data) throws {
        do { try voice.send(opus: bytes(opus)) } catch { throw failure(error) }
    }

    func interrupt() throws {
        do { try voice.interrupt() } catch { throw failure(error) }
    }

    func nextEvent(timeoutMs: UInt32) -> CarFlowEvent? {
        guard let event = voice.nextEvent(timeoutMs: timeoutMs) else { return nil }
        switch event {
        case let .state(state, _):
            switch state {
            case .listening: return .state(.listening)
            case .thinking: return .state(.thinking)
            case .speaking: return .state(.speaking)
            }
        case let .audio(opus):
            return .audio(data(opus))
        case .reconnecting:
            return .reconnecting
        case .resumed:
            return .resumed
        case .notSent:
            return .notSent
        case let .closed(reason):
            switch reason {
            case .hungUp: return .closed(.hungUp)
            case let .byCore(word): return .closed(.byCore(word))
            case .revoked: return .closed(.revoked)
            case .stopped: return .closed(.stopped)
            case .failed: return .closed(.failed)
            }
        }
    }

    func hangUp() {
        voice.hangUp()
    }
}

/// A space whose car mode is on (`MobileCar`).
final class RustCarSpace: CarSpace {
    let id: String
    let name: String
    private let car: MobileCar

    init(id: String, name: String, car: MobileCar) {
        self.id = id
        self.name = name
        self.car = car
    }

    func agents() throws -> [CarLine] {
        do {
            return try car.carAgents().map { a in
                let kind: CarLineKind
                switch a.kind {
                case .overseer: kind = .overseer
                case .agent: kind = .agent
                case .space: kind = .space
                }
                return CarLine(id: a.id, kind: kind, name: a.name, project: a.project,
                               state: a.state == .waiting ? .waiting : .working, count: a.count)
            }
        } catch {
            throw failure(error)
        }
    }

    func call(_ callee: CarCallee) throws -> CarFlow {
        let target: CarTarget
        switch callee {
        case .overseer: target = .overseer
        case let .agent(id): target = .agent(id: id)
        }
        do { return RustCarFlow(try car.carVoiceOpen(target: target)) } catch { throw failure(error) }
    }

    func sendText(agent: String, text: String) throws {
        do { try car.sendText(id: agent, text: text) } catch { throw failure(error) }
    }

    func setDriving(_ driving: Bool) {
        try? car.deviceCarState(driving: driving)
    }
}

/// Opus by the Rust of the phone (`opus-pure`).
final class RustCarCodec: CarCodec {
    private let up: MobileOpusUp
    private let down: MobileOpusDown

    init() throws {
        up = try MobileOpusUp()
        down = try MobileOpusDown()
    }

    func encode(_ pcm: [Float]) throws -> Data {
        data(try up.encode(pcm: pcm))
    }

    func decode(_ opus: Data) throws -> [Float] {
        try down.decode(opus: bytes(opus))
    }
}

/// The car mode of each space (docs/CAR.md § 7.4): off by default, turned on by the app for a space (`setCarMode`),
/// with the name it shows and the app's version (the core asks for its own). Not a secret: the app's defaults.
final class CarSpaces {
    static let shared = CarSpaces()
    private let key = "dev.escouade.car.spaces"
    private let versionKey = "dev.escouade.car.version"

    private var entries: [[String: String]] {
        UserDefaults.standard.array(forKey: key) as? [[String: String]] ?? []
    }

    func set(_ space: String, name: String, on: Bool, version: String?) {
        var kept = entries.filter { $0["space"] != space }
        if on { kept.append(["space": space, "name": name]) }
        UserDefaults.standard.set(kept, forKey: key)
        if let version, !version.isEmpty { UserDefaults.standard.set(version, forKey: versionKey) }
        if !on { SpaceWays.shared.release(space, by: .car) }
    }

    func isOn(_ space: String) -> Bool {
        entries.contains { $0["space"] == space }
    }

    private var version: String {
        UserDefaults.standard.string(forKey: versionKey)
            ?? Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0.0.0"
    }

    /// The spaces of the car: car mode on, paired (kept in the Keychain), their way held by the car.
    func spaces() -> [CarSpace] {
        let version = self.version
        return entries.compactMap { e in
            guard let space = e["space"], let kept = SpaceWays.shared.kept(space),
                  let way = try? SpaceWays.shared.hold(space, kept, by: .car) else { return nil }
            return RustCarSpace(id: space, name: e["name"] ?? "", car: way.car(version))
        }
    }

    /// A CarPlay scene is connected: the car's ways are not let go.
    var inUse = false

    func release() {
        guard !inUse else { return }
        SpaceWays.shared.releaseAll(by: .car)
    }
}

/// The CarPlay scene (`CPTemplateApplicationScene`), named in the app's Info.plist.
@objc(EscouadeCarSceneDelegate)
public final class EscouadeCarSceneDelegate: UIResponder, CPTemplateApplicationSceneDelegate, CPInterfaceControllerDelegate {
    private var controller: CarController?
    private var timers: [Timer] = []

    public func templateApplicationScene(_ templateApplicationScene: CPTemplateApplicationScene,
                                         didConnect interfaceController: CPInterfaceController) {
        interfaceController.delegate = self
        let controller = CarController(
            spaces: { CarSpaces.shared.spaces() },
            screens: CarInterfaceScreens(interfaceController),
            audio: CarSystemAudio(),
            codec: { try? RustCarCodec() },
            ears: CarSystemEars(),
            mouth: CarSystemMouth()
        )
        self.controller = controller
        CarSpaces.shared.inUse = true
        controller.connect()
        // The list read again every 10 s; the core told every 10 minutes that the user still drives (§ 8.1).
        timers = [
            Timer.scheduledTimer(withTimeInterval: 10, repeats: true) { [weak self] _ in self?.controller?.tick() },
            Timer.scheduledTimer(withTimeInterval: 600, repeats: true) { [weak self] _ in self?.controller?.stillDriving() },
        ]
    }

    public func templateApplicationScene(_ templateApplicationScene: CPTemplateApplicationScene,
                                         didDisconnectInterfaceController interfaceController: CPInterfaceController) {
        timers.forEach { $0.invalidate() }
        timers = []
        controller?.disconnect()
        controller = nil
        CarSpaces.shared.inUse = false
        // The core is told first (`disconnect`, off the main thread), then the car's ways let go, unless the car came back.
        DispatchQueue.main.asyncAfter(deadline: .now() + 5) { CarSpaces.shared.release() }
    }

    public func templateDidDisappear(_ aTemplate: CPTemplate, animated: Bool) {
        controller?.templateGone(aTemplate)
    }
}

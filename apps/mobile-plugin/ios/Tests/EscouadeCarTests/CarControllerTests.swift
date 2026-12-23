import CarPlay
@testable import EscouadeCar
import XCTest

// CAR-4 (ESC-726): the CarPlay scene's logic against fakes of the core (the Rust of CAR-2), of the audio session, of
// the iPhone's recognizer and synthesis, and of the car's screen. Run by the Mac job of the CI, on the simulator,
// without signing: the list built from `car_agents` (its order, no message's text), the call pushed when a line is
// touched, one call at a time, the audio session held then given back, the sound both ways, « Arrêter », the fallback
// V3 and « Pas de réseau ».

// ---------- the fakes ----------

final class FakeFlow: CarFlow {
    var sent: [Data] = []
    var interrupted = 0
    var hungUp = false

    func send(_ opus: Data) throws {
        if hungUp { throw CarFailure.closed }
        sent.append(opus)
    }

    func interrupt() throws { interrupted += 1 }
    func nextEvent(timeoutMs: UInt32) -> CarFlowEvent? { nil }
    func hangUp() { hungUp = true }
}

final class FakeSpace: CarSpace {
    let id: String
    let name: String
    var lines: [CarLine]
    var unreachable = false
    var openFails: CarFailure?
    var flows: [FakeFlow] = []
    var called: [CarCallee] = []
    var texts: [(agent: String, text: String)] = []
    var textFails: CarFailure?
    var driving: [Bool] = []
    /// Each line of the log: what happened, in order, across the fakes.
    let log: Log

    init(id: String = "s1", name: String = "Travail", lines: [CarLine], log: Log) {
        self.id = id
        self.name = name
        self.lines = lines
        self.log = log
    }

    func agents() throws -> [CarLine] {
        if unreachable { throw CarFailure.unreachable }
        return lines
    }

    func call(_ callee: CarCallee) throws -> CarFlow {
        if let openFails { throw openFails }
        called.append(callee)
        log.add("open \(callee)")
        let flow = FakeFlow()
        flows.append(flow)
        return flow
    }

    func sendText(agent: String, text: String) throws {
        if let textFails { throw textFails }
        texts.append((agent, text))
    }

    func setDriving(_ driving: Bool) { self.driving.append(driving) }
}

final class Log {
    var lines: [String] = []
    func add(_ line: String) { lines.append(line) }
}

final class FakeAudio: CarAudio {
    var isActive = false
    var activations = 0
    var capturing = false
    var frame: (([Float]) -> Void)?
    var played: [[Float]] = []
    var stoppedPlaying = 0
    let log: Log

    init(log: Log) { self.log = log }

    func activate() throws {
        isActive = true
        activations += 1
        log.add("audio on")
    }

    func deactivate() {
        if isActive { log.add("audio off") }
        isActive = false
        capturing = false
    }

    func startCapture(_ frame: @escaping ([Float]) -> Void) throws {
        capturing = true
        self.frame = frame
    }

    func stopCapture() { capturing = false }
    func play(_ pcm: [Float]) { played.append(pcm) }
    func stopPlaying() { stoppedPlaying += 1 }
}

final class FakeCodec: CarCodec {
    func encode(_ pcm: [Float]) throws -> Data { Data("opus\(pcm.count)".utf8) }
    func decode(_ opus: Data) throws -> [Float] { Array(repeating: 0.5, count: opus.count) }
}

final class FakeEars: CarEars {
    var heard: ((String?) -> Void)?
    var stops = 0

    func listen(lang: String, heard: @escaping (String?) -> Void) throws { self.heard = heard }
    func stop() { stops += 1 }
}

final class FakeMouth: CarMouth {
    var said: [String] = []
    func say(_ text: String, lang: String) { said.append(text) }
    func hush() {}
}

final class FakeScreens: CarScreens {
    var root: CPTemplate?
    var stack: [CPTemplate] = []
    var presented: CPTemplate?

    func setRoot(_ template: CPTemplate) { root = template }
    func push(_ template: CPTemplate) { stack.append(template) }
    func popToRoot() { stack.removeAll() }
    func present(_ template: CPTemplate) { presented = template }
    func dismiss() { presented = nil }
}

/// Everything at once, on the test's thread; the timers kept, to be fired by the test.
final class FakeWork: CarWork {
    var timers: [(TimeInterval, () -> Void)] = []
    func background(_ work: @escaping () -> Void) { work() }
    func main(_ work: @escaping () -> Void) { work() }
    func after(_ seconds: TimeInterval, _ work: @escaping () -> Void) { timers.append((seconds, work)) }

    func fire() {
        let due = timers
        timers.removeAll()
        due.forEach { $0.1() }
    }
}

// ---------- the tests ----------

final class CarControllerTests: XCTestCase {
    var log: Log!
    var space: FakeSpace!
    var audio: FakeAudio!
    var ears: FakeEars!
    var mouth: FakeMouth!
    var screens: FakeScreens!
    var work: FakeWork!
    var car: CarController!

    let overseer = CarLine(id: "overseer", kind: .overseer, name: "Chef d’escouade", state: .waiting)
    let working = CarLine(id: "a2", kind: .agent, name: "api", project: "Atlas", state: .working)
    let waiting = CarLine(id: "a1", kind: .agent, name: "tests-e2e", project: "Atlas", state: .waiting)

    override func setUp() {
        log = Log()
        // The core's order is not trusted: the Overseer, then those that wait, then those that work.
        space = FakeSpace(lines: [working, waiting, overseer], log: log)
        audio = FakeAudio(log: log)
        ears = FakeEars()
        mouth = FakeMouth()
        screens = FakeScreens()
        work = FakeWork()
        car = CarController(spaces: { [unowned self] in [self.space] }, screens: screens, audio: audio,
                            codec: { FakeCodec() }, ears: ears, mouth: mouth, work: work, words: .french, pump: false)
        car.connect()
    }

    private var items: [CPListItem] {
        guard let list = screens.root as? CPListTemplate else { return [] }
        return list.sections.flatMap { $0.items }.compactMap { $0 as? CPListItem }
    }

    private func touch(_ index: Int) {
        let item = items[index]
        item.handler?(item, {})
    }

    private var flow: FakeFlow { space.flows.last! }

    func testTheListPutsTheOverseerFirstThenTheAgentsThatWaitThenThoseThatWorkWithNoMessage() {
        XCTAssertEqual(space.driving, [true])
        XCTAssertTrue(screens.root is CPListTemplate)
        XCTAssertEqual(items.map { $0.text }, ["Chef d’escouade", "tests-e2e", "api"])
        XCTAssertEqual(items.map { $0.detailText }, ["t’attend", "Atlas · t’attend", "Atlas · travaille"])
        // A name, a project, a state: nothing else, no image.
        for item in items {
            XCTAssertNil(item.image)
            XCTAssertNotNil(item.handler)
        }
        // A space shown as numbers is a line that is not called; 12 lines at most.
        space.lines = (0..<20).map { CarLine(id: "x\($0)", kind: .agent, name: "agent \($0)", state: .working) }
            + [CarLine(id: "", kind: .space, name: "Perso", state: .working, count: 3)]
        car.refresh()
        XCTAssertEqual(items.count, CarController.maxLines)
        space.lines = [CarLine(id: "", kind: .space, name: "Perso", state: .working, count: 3)]
        car.refresh()
        XCTAssertEqual(items.map { $0.text }, ["3 agents"])
        XCTAssertNil(items[0].handler)
        // Nothing runs: the list says so; without the network, it says « Pas de réseau ».
        space.lines = []
        car.refresh()
        XCTAssertEqual((screens.root as? CPListTemplate)?.emptyViewTitleVariants, ["Aucun agent ne tourne"])
        space.unreachable = true
        car.refresh()
        XCTAssertEqual((screens.root as? CPListTemplate)?.emptyViewTitleVariants, ["Pas de réseau"])
        // The same list drawn again, never pushed.
        XCTAssertTrue(screens.stack.isEmpty)
    }

    func testTouchingALineCallsItsAgentOnTheScreenOfTheCall() {
        touch(1)
        XCTAssertEqual(space.called, [.agent("a1")])
        let template = try! XCTUnwrap(screens.stack.last as? CPVoiceControlTemplate)
        XCTAssertTrue(car.call?.template === template)
        XCTAssertEqual(template.activeStateIdentifier, CarController.StateID.calling)
        // The agent's name in the title of each state, then « Je t'écoute », « Il réfléchit », « Il te parle ».
        let titles = template.voiceControlStates.compactMap { $0.titleVariants?.first }
        XCTAssertEqual(titles, ["tests-e2e · Appel…", "tests-e2e · Je t’écoute", "tests-e2e · Il réfléchit",
                                "tests-e2e · Il te parle"])
        car.handle(.state(.listening))
        XCTAssertEqual(template.activeStateIdentifier, CarController.StateID.listening)
        car.handle(.state(.thinking))
        XCTAssertEqual(template.activeStateIdentifier, CarController.StateID.thinking)
        car.handle(.state(.speaking))
        XCTAssertEqual(template.activeStateIdentifier, CarController.StateID.speaking)
        // « Parler » (« Arrêter » while it speaks) and « Raccrocher ».
        XCTAssertEqual(car.call?.talkButton.title, "Arrêter")
        XCTAssertEqual(car.call?.hangUpButton.title, "Raccrocher")
        car.handle(.state(.listening))
        XCTAssertEqual(car.call?.talkButton.title, "Parler")
        // « Raccrocher »: the flow closed, the list again.
        car.hangUp() // what « Raccrocher » does (CPBarButton keeps its handler to itself)
        XCTAssertNil(car.call)
        XCTAssertTrue(flow.hungUp)
        XCTAssertTrue(screens.stack.isEmpty)
        // The Overseer is called as an agent is.
        touch(0)
        XCTAssertEqual(space.called.last, .overseer)
    }

    func testOneCallAtATimeTouchingAnotherAgentHangsUpFirst() {
        touch(1)
        let first = flow
        touch(2)
        XCTAssertTrue(first.hungUp)
        XCTAssertFalse(flow.hungUp)
        XCTAssertEqual(space.called, [.agent("a1"), .agent("a2")])
        XCTAssertEqual(screens.stack.count, 1)
        XCTAssertEqual(car.call?.line, working)
        // The first one hung up before the second was opened.
        XCTAssertEqual(log.lines.filter { $0.hasPrefix("open") || $0.hasPrefix("audio off") },
                       ["open agent(\"a1\")", "audio off", "open agent(\"a2\")"])
        // A flow that comes late, after a hang up, is closed at once.
        let late = FakeFlow()
        let made = car.call!
        car.hangUp()
        car.opened(made, .success(late))
        XCTAssertTrue(late.hungUp)
    }

    func testTheAudioSessionIsHeldOnlyDuringTheExchange() {
        XCTAssertFalse(audio.isActive)
        touch(1)
        XCTAssertTrue(audio.isActive)
        car.handle(.state(.listening))
        XCTAssertTrue(audio.capturing)
        // The agent works: no microphone; a long turn lets the session go.
        car.handle(.state(.thinking))
        XCTAssertFalse(audio.capturing)
        XCTAssertTrue(audio.isActive)
        work.fire()
        XCTAssertFalse(audio.isActive)
        // Its voice comes back: the session again.
        car.handle(.state(.speaking))
        XCTAssertTrue(audio.isActive)
        XCTAssertFalse(audio.capturing)
        // A timer of a turn that is over does nothing.
        car.handle(.state(.thinking))
        car.handle(.state(.listening))
        work.fire()
        XCTAssertTrue(audio.isActive)
        // Hung up: given back.
        car.hangUp()
        XCTAssertFalse(audio.isActive)
        XCTAssertFalse(audio.capturing)
        // The core hangs up (a minute without speech): given back too, the list again.
        touch(1)
        car.handle(.closed(.byCore("idle")))
        XCTAssertNil(car.call)
        XCTAssertFalse(audio.isActive)
        XCTAssertTrue(screens.stack.isEmpty)
    }

    func testTheVoiceGoesUpToTheCoreAndEscouadesVoiceIsPlayed() {
        touch(1)
        car.handle(.state(.listening))
        audio.frame?(Array(repeating: 0.1, count: 960))
        audio.frame?(Array(repeating: 0.2, count: 960))
        XCTAssertEqual(flow.sent, [Data("opus960".utf8), Data("opus960".utf8)])
        car.handle(.state(.speaking))
        car.handle(.audio(Data([1, 2, 3])))
        XCTAssertEqual(audio.played, [[0.5, 0.5, 0.5]])
        // Then it listens again by itself.
        car.handle(.state(.listening))
        XCTAssertTrue(audio.capturing)
    }

    func testTheTwoSoundsOfTheWaitPlayUntilTheSessionIsLetGoAndNeverTakeItBack() {
        // ESC-986: « entendu », at the end of a sentence, comes while the core still listens; « je réfléchis » after it.
        touch(1)
        car.handle(.state(.listening))
        car.handle(.audio(Data([1])))
        XCTAssertEqual(audio.played.count, 1)
        car.handle(.state(.thinking))
        car.handle(.audio(Data([1])))
        XCTAssertEqual(audio.played.count, 2)
        // A long turn: the session is let go (Apple), and the sound that goes on does not take it back.
        work.fire()
        XCTAssertFalse(audio.isActive)
        let activations = audio.activations
        car.handle(.audio(Data([1])))
        XCTAssertFalse(audio.isActive)
        XCTAssertEqual(audio.activations, activations)
        XCTAssertEqual(audio.played.count, 2)
        // The answer does.
        car.handle(.state(.speaking))
        car.handle(.audio(Data([1])))
        XCTAssertTrue(audio.isActive)
        XCTAssertEqual(audio.played.count, 3)
        // « Arrêter » while the agent still works: once the core thinks again, its sounds and its next answer play.
        car.talk()
        car.handle(.audio(Data([1])))
        XCTAssertEqual(audio.played.count, 3)
        car.handle(.state(.thinking))
        car.handle(.audio(Data([1])))
        car.handle(.state(.speaking))
        car.handle(.audio(Data([1])))
        XCTAssertEqual(audio.played.count, 5)
    }

    func testArreterInterruptsTheReadingAndItsSoundIsNoLongerPlayed() {
        touch(1)
        car.handle(.state(.speaking))
        car.handle(.audio(Data([1])))
        car.talk() // what « Parler » / « Arrêter » does
        XCTAssertEqual(flow.interrupted, 1)
        XCTAssertEqual(audio.stoppedPlaying, 1)
        car.handle(.audio(Data([1, 2])))
        XCTAssertEqual(audio.played.count, 1)
        car.handle(.state(.listening))
        XCTAssertTrue(audio.capturing)
        // « Parler » while it listens does nothing more.
        car.talk()
        XCTAssertEqual(flow.interrupted, 1)
    }

    func testTheFallbackV3HearsOnThePhoneAndSendsTheText() {
        touch(1)
        car.handle(.state(.listening))
        // The core no longer hears (its voice failed): the iPhone's recognizer, the text sent to the agent.
        car.handle(.closed(.byCore("failed")))
        XCTAssertTrue(car.call?.fallback ?? false)
        XCTAssertEqual(mouth.said.last, CarWords.french.phoneEars)
        XCTAssertFalse(audio.capturing)
        car.talk()
        XCTAssertNotNil(ears.heard)
        XCTAssertTrue(audio.isActive)
        ears.heard?("lance les tests de l'API")
        XCTAssertEqual(space.texts.map { $0.agent }, ["a1"])
        XCTAssertEqual(space.texts.map { $0.text }, ["lance les tests de l'API"])
        XCTAssertEqual(mouth.said.last, CarWords.french.sent)
        // The exchange is over: the session let go until « Parler ».
        XCTAssertFalse(audio.isActive)
        // Nothing heard: said, nothing sent.
        car.talk()
        ears.heard?(nil)
        XCTAssertEqual(space.texts.count, 1)
        XCTAssertEqual(mouth.said.last, CarWords.french.notHeard)
    }

    func testTheFallbackHoldsTheSentenceWithoutTheNetworkThenGivesItUp() {
        car.retry = 5
        touch(1)
        car.handle(.closed(.failed))
        space.textFails = .unreachable
        car.talk()
        ears.heard?("où en es-tu ?")
        XCTAssertTrue(screens.presented is CPAlertTemplate)
        XCTAssertEqual(mouth.said.last, CarWords.french.retrying)
        // Back: sent, the alert gone.
        space.textFails = nil
        work.fire()
        XCTAssertEqual(space.texts.map { $0.text }, ["où en es-tu ?"])
        XCTAssertNil(screens.presented)
        // Past the hold: given up.
        car.hold = 0
        space.textFails = .unreachable
        car.talk()
        ears.heard?("encore")
        XCTAssertEqual(mouth.said.last, CarWords.french.notSent)
        XCTAssertTrue(work.timers.isEmpty)
    }

    func testTheOverseerHasNoFallbackAPhoneDoesNotWriteToIt() {
        touch(0)
        car.handle(.closed(.byCore("failed")))
        XCTAssertNil(car.call)
        XCTAssertEqual(mouth.said.last, CarWords.french.voiceGone)
        XCTAssertTrue(space.texts.isEmpty)
    }

    func testNoNetwork() {
        // The call cannot be opened: « Pas de réseau », and back to the list.
        space.openFails = .unreachable
        touch(1)
        let alert = try! XCTUnwrap(screens.presented as? CPAlertTemplate)
        XCTAssertEqual(alert.titleVariants, ["Pas de réseau"])
        XCTAssertNil(car.call)
        XCTAssertFalse(audio.isActive)
        alert.actions.first?.handler(alert.actions.first!)
        XCTAssertNil(screens.presented)
        // The tunnel falls during a call: the alert, the service phrase; back, the alert goes.
        space.openFails = nil
        touch(1)
        car.handle(.state(.listening))
        car.handle(.reconnecting)
        XCTAssertTrue(screens.presented is CPAlertTemplate)
        XCTAssertEqual(mouth.said.last, CarWords.french.retrying)
        XCTAssertNotNil(car.call)
        car.handle(.resumed)
        XCTAssertNil(screens.presented)
        // What was said without the tunnel was given up.
        car.handle(.notSent)
        XCTAssertEqual(mouth.said.last, CarWords.french.notSent)
        // A refusal of the core is no « Pas de réseau ».
        car.hangUp()
        space.openFails = .refused("Refused")
        touch(1)
        XCTAssertNil(screens.presented)
        XCTAssertEqual(mouth.said.last, CarWords.french.voiceGone)
    }

    func testTheBackButtonHangsUpAndTheSceneGoneTellsTheCore() {
        touch(1)
        let template = car.call!.template
        // Another template going away is not the call's.
        car.templateGone(CPListTemplate(title: nil, sections: []))
        XCTAssertNotNil(car.call)
        car.templateGone(template)
        XCTAssertNil(car.call)
        XCTAssertTrue(flow.hungUp)
        XCTAssertFalse(audio.isActive)
        touch(1)
        car.disconnect()
        XCTAssertNil(car.call)
        XCTAssertEqual(space.driving, [true, false])
    }

    func testTheWordsInEnglish() {
        let english = CarController(spaces: { [unowned self] in [self.space] }, screens: screens, audio: audio,
                                    codec: { FakeCodec() }, ears: ears, mouth: mouth, work: work, words: .english, pump: false)
        screens.root = nil
        english.refresh()
        XCTAssertEqual(items.map { $0.detailText }, ["waits for you", "Atlas · waits for you", "Atlas · working"])
    }
}

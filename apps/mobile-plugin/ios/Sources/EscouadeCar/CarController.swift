import CarPlay
import Foundation

/// A call under way: the agent called, its screen, its flow, and where it stands.
public final class CarCall {
    public let space: CarSpace
    public let line: CarLine
    public let callee: CarCallee
    /// The call's screen (`CPVoiceControlTemplate`): the agent's name and its states, « Parler » and « Raccrocher ».
    public let template: CPVoiceControlTemplate
    public let talkButton: CPBarButton
    public let hangUpButton: CPBarButton
    public internal(set) var flow: CarFlow?
    public internal(set) var phase: CarPhase?
    /// The core no longer hears: the iPhone's recognizer hears, the text is sent (V3).
    public internal(set) var fallback = false
    /// « Arrêter » pressed: what comes of the reading is not played, until the core listens or thinks again.
    public internal(set) var muted = false
    /// A sentence of the fallback that waits for the network, in memory alone, and since when.
    var waiting: (text: String, since: Date)?
    let codec: CarCodec?
    /// Each change of phase: what a timer set before it belongs to.
    var turn = 0

    init(space: CarSpace, line: CarLine, callee: CarCallee, template: CPVoiceControlTemplate, talk: CPBarButton,
         hangUp: CPBarButton, codec: CarCodec?) {
        self.space = space
        self.line = line
        self.callee = callee
        self.template = template
        talkButton = talk
        hangUpButton = hangUp
        self.codec = codec
    }
}

/// Escouade under CarPlay: the list of the agents that run, then the call of the one touched. One call at a time; the
/// audio session held only during the exchange; the sound to the core and Escouade's voice played; the fallback V3 when
/// the core no longer hears; « Pas de réseau ». Called on the main thread.
public final class CarController {
    /// The identifiers of the call's states.
    public enum StateID {
        public static let calling = "calling"
        public static let listening = "listening"
        public static let thinking = "thinking"
        public static let speaking = "speaking"
    }

    /// The most lines of the list (§ 5.1).
    public static let maxLines = 12

    let spaces: () -> [CarSpace]
    let screens: CarScreens
    let audio: CarAudio
    let codec: () -> CarCodec?
    let ears: CarEars
    let mouth: CarMouth
    let work: CarWork
    public let words: CarWords
    /// Whether a thread reads each flow's events (the tests hand them over themselves).
    let pump: Bool

    /// How long a turn may think before the audio session is let go (Apple: held only during the exchange).
    public var longTurn: TimeInterval = 8
    /// How long the fallback keeps a sentence it could not send (§ 4.3: two minutes, then « pas envoyé »).
    public var hold: TimeInterval = 120
    /// Between two tries of the fallback.
    public var retry: TimeInterval = 5

    public private(set) var list: CPListTemplate?
    /// What the list shows, line by line: the space and its line.
    public private(set) var shown: [(space: CarSpace, line: CarLine)] = []
    public private(set) var call: CarCall?
    /// « Pas de réseau » is on the screen.
    public private(set) var alert: CPAlertTemplate?

    public init(spaces: @escaping () -> [CarSpace], screens: CarScreens, audio: CarAudio, codec: @escaping () -> CarCodec?,
                ears: CarEars, mouth: CarMouth, work: CarWork = CarQueues(), words: CarWords = .current, pump: Bool = true) {
        self.spaces = spaces
        self.screens = screens
        self.audio = audio
        self.codec = codec
        self.ears = ears
        self.mouth = mouth
        self.work = work
        self.words = words
        self.pump = pump
    }

    // ---------- the scene ----------

    /// The CarPlay scene is connected: the core is told the user drives, the list is drawn.
    public func connect() {
        let spaces = self.spaces()
        work.background { spaces.forEach { $0.setDriving(true) } }
        refresh()
    }

    /// The scene is gone: the call hung up, the core told the user no longer drives.
    public func disconnect() {
        hangUp()
        dismissAlert()
        let spaces = self.spaces()
        work.background { spaces.forEach { $0.setDriving(false) } }
    }

    /// Every 10 s: the list read again (not during a call: its screen is on top).
    public func tick() {
        if call == nil { refresh() }
    }

    /// Every 10 minutes: the core told again that the user drives (it forgets after 15).
    public func stillDriving() {
        let spaces = self.spaces()
        work.background { spaces.forEach { $0.setDriving(true) } }
    }

    // ---------- the list ----------

    /// Reads `car_agents` of each space, then draws the list.
    public func refresh() {
        let spaces = self.spaces()
        work.background { [weak self] in
            var lines: [(space: CarSpace, line: CarLine)] = []
            var unreachable = !spaces.isEmpty
            for space in spaces {
                do {
                    lines += try space.agents().map { (space: space, line: $0) }
                    unreachable = false
                } catch let failure as CarFailure where failure == .unreachable {
                    continue
                } catch {
                    unreachable = false
                }
            }
            self?.work.main { self?.draw(lines, unreachable: unreachable) }
        }
    }

    /// The order of the list (§ 5.1): the Overseer first, then the agents that wait, then those that work, then the
    /// spaces shown as numbers; within each, as the core gave them (the most recent first). 12 lines at most.
    public static func ordered(_ lines: [(space: CarSpace, line: CarLine)]) -> [(space: CarSpace, line: CarLine)] {
        func rank(_ l: CarLine) -> Int {
            switch (l.kind, l.state) {
            case (.overseer, _): return 0
            case (.agent, .waiting): return 1
            case (.agent, .working): return 2
            case (.space, _): return 3
            }
        }
        let ranked = lines.enumerated().sorted { a, b in
            let (ra, rb) = (rank(a.element.line), rank(b.element.line))
            return ra != rb ? ra < rb : a.offset < b.offset
        }
        return Array(ranked.map { $0.element }.prefix(maxLines))
    }

    /// A line's words: its name (« 3 agents » for a space), then its project and its state. Nothing else.
    public func texts(_ line: CarLine, space: CarSpace, spaces: Int) -> (text: String, detail: String) {
        let state = line.state == .waiting ? words.waiting : words.working
        switch line.kind {
        case .overseer:
            return (line.name, spaces > 1 ? "\(space.name) · \(state)" : state)
        case .agent:
            let project = line.project.map { "\($0) · " } ?? ""
            return (line.name, project + state)
        case .space:
            return (words.agents(line.count ?? 0), line.name)
        }
    }

    func draw(_ lines: [(space: CarSpace, line: CarLine)], unreachable: Bool) {
        shown = Self.ordered(lines)
        let count = Set(shown.map { ObjectIdentifier($0.space) }).count
        let items: [CPListItem] = shown.enumerated().map { index, entry in
            let t = texts(entry.line, space: entry.space, spaces: count)
            let item = CPListItem(text: t.text, detailText: t.detail)
            if entry.line.kind != .space {
                item.handler = { [weak self] _, done in
                    self?.dial(index)
                    done()
                }
            }
            return item
        }
        let sections = [CPListSection(items: items)]
        if let list {
            list.updateSections(sections)
        } else {
            let made = CPListTemplate(title: words.title, sections: sections)
            list = made
            screens.setRoot(made)
        }
        list?.emptyViewTitleVariants = [unreachable ? words.noNetwork : words.empty]
    }

    // ---------- the call ----------

    /// Touching the line `index` calls its agent; a call under way is hung up first.
    public func dial(_ index: Int) {
        guard shown.indices.contains(index) else { return }
        let (space, line) = shown[index]
        guard line.kind != .space else { return }
        hangUp()
        let callee: CarCallee = line.kind == .overseer ? .overseer : .agent(line.id)
        let states = [
            CPVoiceControlState(identifier: StateID.calling, titleVariants: ["\(line.name) · \(words.calling)", words.calling],
                                image: nil, repeats: false),
            CPVoiceControlState(identifier: StateID.listening, titleVariants: ["\(line.name) · \(words.listening)", words.listening],
                                image: nil, repeats: true),
            CPVoiceControlState(identifier: StateID.thinking, titleVariants: ["\(line.name) · \(words.thinking)", words.thinking],
                                image: nil, repeats: true),
            CPVoiceControlState(identifier: StateID.speaking, titleVariants: ["\(line.name) · \(words.speaking)", words.speaking],
                                image: nil, repeats: true),
        ]
        let template = CPVoiceControlTemplate(voiceControlStates: states)
        let talk = CPBarButton(title: words.talk) { [weak self] _ in self?.talk() }
        let end = CPBarButton(title: words.hangUp) { [weak self] _ in self?.hangUp() }
        // « Parler » (or « Arrêter ») and « Raccrocher » in the bar, where the template takes them; else the back
        // button hangs up too (`templateGone`).
        if let bar = template as? CPBarButtonProviding {
            bar.leadingNavigationBarButtons = [talk]
            bar.trailingNavigationBarButtons = [end]
        }
        let made = CarCall(space: space, line: line, callee: callee, template: template, talk: talk, hangUp: end, codec: codec())
        call = made
        screens.push(template)
        template.activateVoiceControlState(withIdentifier: StateID.calling)
        do {
            try audio.activate()
        } catch {
            mouth.say(words.voiceGone, lang: words.lang)
        }
        work.background { [weak self] in
            let opened: Result<CarFlow, Error> = Result { try space.call(callee) }
            self?.work.main { self?.opened(made, opened) }
        }
    }

    func opened(_ made: CarCall, _ result: Result<CarFlow, Error>) {
        guard call === made else {
            // Hung up meanwhile: the flow that came late is closed.
            if case let .success(flow) = result { flow.hangUp() }
            return
        }
        switch result {
        case let .success(flow):
            made.flow = flow
            if pump { read(flow, of: made) }
        case let .failure(error):
            switch error as? CarFailure {
            case .unreachable?:
                noNetwork()
                finish()
            default:
                mouth.say(words.voiceGone, lang: words.lang)
                finish()
            }
        }
    }

    /// A thread reads the flow's events and hands them to the main thread, until its end.
    func read(_ flow: CarFlow, of made: CarCall) {
        work.background { [weak self] in
            while true {
                guard let event = flow.nextEvent(timeoutMs: 250) else {
                    if self == nil { return }
                    continue
                }
                self?.work.main { self?.handle(event, of: made) }
                if case .closed = event { return }
            }
        }
    }

    /// What the flow of the call under way says.
    public func handle(_ event: CarFlowEvent) {
        if let call { handle(event, of: call) }
    }

    func handle(_ event: CarFlowEvent, of made: CarCall) {
        guard call === made else { return }
        switch event {
        case let .state(phase):
            enter(phase, made)
        case let .audio(opus):
            guard !made.muted, let codec = made.codec else { return }
            // The voice takes the session back. The two sounds of the wait (ESC-986: a sentence taken, the agent that
            // thinks) play only while it is held: a long turn let it go, as Apple wants, and they leave it so.
            let voice = made.phase == .speaking || made.phase == nil
            guard voice || audio.isActive else { return }
            guard let pcm = try? codec.decode(opus) else { return }
            if !audio.isActive { try? audio.activate() }
            audio.play(pcm)
        case .reconnecting:
            noNetwork()
            mouth.say(words.retrying, lang: words.lang)
        case .resumed:
            dismissAlert()
        case .notSent:
            mouth.say(words.notSent, lang: words.lang)
        case let .closed(end):
            closed(end, made)
        }
    }

    func enter(_ phase: CarPhase, _ made: CarCall) {
        made.phase = phase
        made.turn += 1
        let turn = made.turn
        switch phase {
        case .listening:
            made.muted = false
            made.template.activateVoiceControlState(withIdentifier: StateID.listening)
            made.talkButton.title = words.talk
            if !audio.isActive { try? audio.activate() }
            capture(made)
        case .thinking:
            made.muted = false
            audio.stopCapture()
            made.template.activateVoiceControlState(withIdentifier: StateID.thinking)
            made.talkButton.title = words.talk
            // A long turn: the session is let go until the voice comes back.
            work.after(longTurn) { [weak self] in
                guard let self, self.call === made, made.turn == turn, made.phase == .thinking else { return }
                self.audio.deactivate()
            }
        case .speaking:
            // The sound is not heard while Escouade speaks: « Arrêter » interrupts (a car's echo would fool a voice).
            audio.stopCapture()
            made.template.activateVoiceControlState(withIdentifier: StateID.speaking)
            made.talkButton.title = words.stop
            if !audio.isActive { try? audio.activate() }
        }
    }

    /// The microphone to the core, in Opus, while it listens.
    func capture(_ made: CarCall) {
        guard let flow = made.flow, let codec = made.codec else { return }
        try? audio.startCapture { pcm in
            if let opus = try? codec.encode(pcm) { try? flow.send(opus) }
        }
    }

    /// « Parler », or « Arrêter » while Escouade speaks.
    public func talk() {
        guard let made = call else { return }
        if made.fallback {
            listenOnPhone(made)
            return
        }
        guard made.phase == .speaking else { return }
        made.muted = true
        audio.stopPlaying()
        let flow = made.flow
        work.background { try? flow?.interrupt() }
    }

    func closed(_ end: CarEnd, _ made: CarCall) {
        made.flow = nil
        audio.stopCapture()
        audio.stopPlaying()
        switch end {
        case .byCore("failed"?), .failed:
            // The core no longer hears: the fallback V3, for an agent (a phone does not write to the Overseer).
            if case .agent = made.callee {
                made.fallback = true
                made.phase = nil
                made.template.activateVoiceControlState(withIdentifier: StateID.listening)
                made.talkButton.title = words.talk
                mouth.say(words.phoneEars, lang: words.lang)
            } else {
                mouth.say(words.voiceGone, lang: words.lang)
                finish()
            }
        default:
            finish()
        }
    }

    // ---------- the fallback V3 ----------

    /// One sentence heard by the iPhone, on the device, then sent as text; the session let go after.
    func listenOnPhone(_ made: CarCall) {
        guard case let .agent(agent) = made.callee else { return }
        mouth.hush()
        do {
            if !audio.isActive { try audio.activate() }
            made.template.activateVoiceControlState(withIdentifier: StateID.listening)
            try ears.listen(lang: words.lang) { [weak self] text in
                guard let self, self.call === made else { return }
                guard let text = text?.trimmingCharacters(in: .whitespacesAndNewlines), !text.isEmpty else {
                    self.mouth.say(self.words.notHeard, lang: self.words.lang)
                    return
                }
                made.waiting = (text, Date())
                made.template.activateVoiceControlState(withIdentifier: StateID.thinking)
                self.sendHeard(made, agent: agent)
            }
        } catch {
            mouth.say(words.voiceGone, lang: words.lang)
        }
    }

    /// The sentence waiting sent; without the network, tried again until the hold, then given up.
    func sendHeard(_ made: CarCall, agent: String) {
        guard let waiting = made.waiting else { return }
        let space = made.space
        work.background { [weak self] in
            let sent: Result<Void, Error> = Result { try space.sendText(agent: agent, text: waiting.text) }
            self?.work.main {
                guard let self, self.call === made else { return }
                switch sent {
                case .success:
                    made.waiting = nil
                    self.dismissAlert()
                    self.mouth.say(self.words.sent, lang: self.words.lang)
                case let .failure(error as CarFailure) where error == .unreachable && Date().timeIntervalSince(waiting.since) < self.hold:
                    self.noNetwork()
                    self.mouth.say(self.words.retrying, lang: self.words.lang)
                    self.work.after(self.retry) { [weak self] in
                        guard let self, self.call === made else { return }
                        self.sendHeard(made, agent: agent)
                    }
                    return
                case .failure:
                    made.waiting = nil
                    self.mouth.say(self.words.notSent, lang: self.words.lang)
                }
                // The exchange is over: the session let go until « Parler ».
                self.audio.deactivate()
            }
        }
    }

    // ---------- the end ----------

    /// « Raccrocher »: the flow closed, the session given back, the list again.
    public func hangUp() {
        guard let made = call else { return }
        made.flow?.hangUp()
        call = nil
        ears.stop()
        mouth.hush()
        releaseAudio()
        screens.popToRoot()
        refresh()
    }

    /// The call ended on the other side.
    func finish() {
        guard let made = call else { return }
        made.flow = nil
        call = nil
        ears.stop()
        releaseAudio()
        screens.popToRoot()
        refresh()
    }

    func releaseAudio() {
        audio.stopCapture()
        audio.stopPlaying()
        audio.deactivate()
    }

    /// The call's screen went away (the back button): the call is hung up.
    public func templateGone(_ template: CPTemplate) {
        guard let made = call, made.template === template else { return }
        made.flow?.hangUp()
        call = nil
        ears.stop()
        mouth.hush()
        releaseAudio()
        refresh()
    }

    // ---------- « Pas de réseau » ----------

    func noNetwork() {
        guard alert == nil else { return }
        let made = CPAlertTemplate(titleVariants: [words.noNetwork],
                                   actions: [CPAlertAction(title: words.ok, style: .cancel) { [weak self] _ in self?.dismissAlert() }])
        alert = made
        screens.present(made)
    }

    func dismissAlert() {
        guard alert != nil else { return }
        alert = nil
        screens.dismiss()
    }
}

import Foundation

/// What the car's screen and the service phrases say, in French or in English (the phone's language).
public struct CarWords: Equatable {
    public let lang: String
    public let title: String
    public let empty: String
    public let noNetwork: String
    public let waiting: String
    public let working: String
    public let calling: String
    public let listening: String
    public let thinking: String
    public let speaking: String
    public let talk: String
    public let stop: String
    public let hangUp: String
    public let ok: String
    /// « 3 agents » on a space that shows numbers only.
    public let agents: (UInt32) -> String
    // The service phrases (AVSpeechSynthesizer), the only ones the iPhone's voice says.
    public let retrying: String
    public let notSent: String
    public let phoneEars: String
    public let sent: String
    public let notHeard: String
    public let voiceGone: String

    public static func == (a: CarWords, b: CarWords) -> Bool { a.lang == b.lang }

    public static let french = CarWords(
        lang: "fr-FR",
        title: "Escouade",
        empty: "Aucun agent ne tourne",
        noNetwork: "Pas de réseau",
        waiting: "t’attend",
        working: "travaille",
        calling: "Appel…",
        listening: "Je t’écoute",
        thinking: "Il réfléchit",
        speaking: "Il te parle",
        talk: "Parler",
        stop: "Arrêter",
        hangUp: "Raccrocher",
        ok: "OK",
        agents: { n in n == 1 ? "1 agent" : "\(n) agents" },
        retrying: "Pas de réseau, je réessaie.",
        notSent: "Pas envoyé, redis-le.",
        phoneEars: "La voix d’Escouade ne m’entend plus : je t’écoute sur le téléphone. Touche Parler.",
        sent: "C’est envoyé. Sa réponse sera sur ton téléphone.",
        notHeard: "Je n’ai rien entendu.",
        voiceGone: "La voix d’Escouade ne répond plus. Rappelle plus tard."
    )

    public static let english = CarWords(
        lang: "en-US",
        title: "Escouade",
        empty: "No agent is running",
        noNetwork: "No network",
        waiting: "waits for you",
        working: "working",
        calling: "Calling…",
        listening: "I’m listening",
        thinking: "Thinking",
        speaking: "Speaking",
        talk: "Talk",
        stop: "Stop",
        hangUp: "Hang up",
        ok: "OK",
        agents: { n in n == 1 ? "1 agent" : "\(n) agents" },
        retrying: "No network, trying again.",
        notSent: "Not sent, say it again.",
        phoneEars: "Escouade’s voice no longer hears me: I’m listening on the phone. Touch Talk.",
        sent: "Sent. Its answer will be on your phone.",
        notHeard: "I heard nothing.",
        voiceGone: "Escouade’s voice no longer answers. Call again later."
    )

    /// The phone's language: French when it is the first, English otherwise.
    public static var current: CarWords {
        (Locale.preferredLanguages.first ?? "en").hasPrefix("fr") ? .french : .english
    }
}

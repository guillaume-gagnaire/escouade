import EscouadeMobileCore
import Foundation
import Security

/// A space's way: its tunnel, or a proxy to its address.
enum Way {
    case tunnel(MobileTunnel)
    case direct(MobileDirect)

    func status() -> MobileTunnelStatus {
        switch self {
        case let .tunnel(t): return t.status()
        case let .direct(d): return d.status()
        }
    }

    func stop() {
        switch self {
        case let .tunnel(t): t.stop()
        case let .direct(d): d.stop()
        }
    }

    /// The car's client of this space (CAR-2).
    func car(_ version: String) -> MobileCar {
        switch self {
        case let .tunnel(t): return t.car(appVersion: version)
        case let .direct(d): return d.car(appVersion: version)
        }
    }

    /// The same running way: one WireGuard key, one tunnel (two would fight over the core's session).
    func same(_ other: Way) -> Bool {
        switch (self, other) {
        case let (.tunnel(a), .tunnel(b)): return a === b
        case let (.direct(a), .direct(b)): return a === b
        default: return false
        }
    }
}

/// The ways to the spaces, shared by the app (its WebView, through the plugin) and the CarPlay scene (CAR-4): one way
/// per space, kept while one of them holds it. The app lets its ways go in the background; a call from the car keeps
/// its own. And each space's keys and token in the Keychain (SR1-15, ESC-570), readable after the first unlock, on this
/// device alone.
final class SpaceWays {
    static let shared = SpaceWays()

    enum Holder: Hashable {
        case app
        case car
    }

    private var ways: [String: Way] = [:]
    private var holders: [String: Set<Holder>] = [:]
    private let lock = NSLock()

    // ---------- the Keychain ----------

    private let service = "dev.escouade.mobile.spaces"

    private func query(_ space: String) -> [String: Any] {
        [kSecClass as String: kSecClassGenericPassword, kSecAttrService as String: service, kSecAttrAccount as String: space]
    }

    func keep(_ space: String, _ kept: [String: String]) -> Bool {
        guard let data = try? JSONSerialization.data(withJSONObject: kept) else { return false }
        SecItemDelete(query(space) as CFDictionary)
        var add = query(space)
        add[kSecValueData as String] = data
        add[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        return SecItemAdd(add as CFDictionary, nil) == errSecSuccess
    }

    func kept(_ space: String) -> [String: String]? {
        var q = query(space)
        q[kSecReturnData as String] = true
        q[kSecMatchLimit as String] = kSecMatchLimitOne
        var out: AnyObject?
        guard SecItemCopyMatching(q as CFDictionary, &out) == errSecSuccess, let data = out as? Data else { return nil }
        return (try? JSONSerialization.jsonObject(with: data)) as? [String: String]
    }

    func forget(_ space: String) {
        SecItemDelete(query(space) as CFDictionary)
    }

    // ---------- the ways ----------

    private static func start(_ kept: [String: String]) throws -> Way {
        let token = kept["token"].flatMap { $0.isEmpty ? nil : $0 }
        if kept["kind"] == "direct" {
            return .direct(try MobileDirect.start(api: kept["api"] ?? "", deviceToken: token))
        }
        let config = MobileTunnelConfig(
            privateKey: kept["privateKey"] ?? "",
            peerPublicKey: kept["peerPublicKey"] ?? "",
            presharedKey: nil,
            endpoint: kept["endpoint"] ?? "",
            address: kept["address"] ?? "",
            api: kept["api"] ?? "",
            keepaliveSecs: nil,
            deviceToken: token
        )
        return .tunnel(try MobileTunnel.start(config: config))
    }

    /// The way of `space` held by `holder`, with what is kept of it. The app starts it again (its `startTunnel` comes
    /// when it is stopped or failed); the car takes the one that runs, if any.
    func hold(_ space: String, _ kept: [String: String], by holder: Holder) throws -> Way {
        lock.lock()
        defer { lock.unlock() }
        if let way = ways[space] {
            let state = way.status().state
            let running = state == .up || state == .connecting
            let others = holders[space, default: []].subtracting([holder])
            if running && (holder == .car || !others.isEmpty) {
                holders[space, default: []].insert(holder)
                return way
            }
            way.stop()
            ways.removeValue(forKey: space)
        }
        let way = try Self.start(kept)
        ways[space] = way
        holders[space, default: []].insert(holder)
        return way
    }

    /// `holder` lets the way go; it stops once nobody holds it.
    func release(_ space: String, by holder: Holder) {
        lock.lock()
        defer { lock.unlock() }
        holders[space]?.remove(holder)
        if holders[space]?.isEmpty ?? true {
            holders.removeValue(forKey: space)
            ways.removeValue(forKey: space)?.stop()
        }
    }

    /// Everything `holder` holds let go.
    func releaseAll(by holder: Holder) {
        lock.lock()
        let held = holders.filter { $0.value.contains(holder) }.map { $0.key }
        lock.unlock()
        held.forEach { release($0, by: holder) }
    }

    /// The way of `space` stopped whoever holds it (a pairing changes its keys, the space is forgotten).
    func drop(_ space: String) {
        lock.lock()
        defer { lock.unlock() }
        holders.removeValue(forKey: space)
        ways.removeValue(forKey: space)?.stop()
    }

    func way(_ space: String) -> Way? {
        lock.lock()
        defer { lock.unlock() }
        return ways[space]
    }
}

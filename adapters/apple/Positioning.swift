import Foundation
#if canImport(hp_ffi)
import hp_ffi
#endif

enum PositioningError: Error {
    case incompatibleABI
    case missingHandle
    case closed
    case native(UInt32)
}

private func checkStatus(_ status: UInt32) throws {
    guard status == hpOK else { throw PositioningError.native(status) }
}

// One owner per device, clock epoch and mode. The handle never escapes.
final class Positioning {
    private let lock = NSLock()
    private var handle: OpaquePointer?

    init(mode: UInt32 = hpIndependentMode) throws {
        guard hp_abi_version() == hpBaseVersion,
              MemoryLayout<hp_v2_config>.stride == Int(hpConfigBytes),
              MemoryLayout<hp_v2_event>.stride == Int(hpEventBytes),
              MemoryLayout<hp_v2_decision>.stride == Int(hpDecisionBytes),
              MemoryLayout<hp_v2_xyz>.stride == Int(hpXyzBytes)
        else { throw PositioningError.incompatibleABI }

        var config = hp_v2_config()
        try checkStatus(hp_v2_default_config(&config))
        config.mode = mode
        try checkStatus(hp_v2_create(&config, &handle))
        guard handle != nil else { throw PositioningError.missingHandle }
    }

    func push(_ observation: hp_v2_event) throws -> hp_v2_decision {
        lock.lock()
        defer { lock.unlock() }
        guard let live = handle else { throw PositioningError.closed }

        var input = observation
        var output = hp_v2_decision()
        let status = hp_v2_push(live, &input, &output)
        if status == hpInternal {
            handle = nil
            _ = hp_v2_destroy(live)
        }
        try checkStatus(status)
        return output
    }

    @discardableResult
    func close() -> UInt32 {
        lock.lock()
        defer { lock.unlock() }
        guard let live = handle else { return hpOK }
        handle = nil
        return hp_v2_destroy(live)
    }

    deinit { close() }
}

extension hp_v2_event {
    init(kind: UInt32, measuredMS: UInt64, receivedMS: UInt64, source: UInt32 = hpVerifiedSource) {
        self.init()
        self.kind = kind
        self.measured_ms = measuredMS
        self.received_ms = receivedMS
        self.source = source
    }
}

extension hp_v2_decision {
    func xyz() throws -> hp_v2_xyz? {
        var snapshot = self
        var result = hp_v2_xyz()
        try checkStatus(hp_v2_get_xyz(&snapshot, &result))
        return result.has_xyz == 1 ? result : nil
    }

    var east: Double? { has_local == 1 ? local_east_m : nil }
    var north: Double? { has_local == 1 ? local_north_m : nil }
    var up: Double? { has_vertical_up == 1 ? vertical_up_m : nil }
    var altitude: Double? { has_vertical_msl == 1 ? vertical_msl_m : nil }
    var positionAltitude: Double? { has_msl == 1 ? msl_m : nil }
}

import CoreLocation
import Foundation
#if canImport(hp_ffi)
import hp_ffi
#endif

// Synthetic observations only. Keep checks active in optimized builds.
func checkSources() throws {
    let independent = try Positioning()
    defer { independent.close() }
    let comparison = try Positioning(mode: hpSystemMode)
    defer { comparison.close() }

    func sample(_ horizontal: Double, _ vertical: Double) -> hp_v2_event? {
        let location = CLLocation(coordinate: CLLocationCoordinate2D(latitude: 37, longitude: 127),
                                  altitude: 0, horizontalAccuracy: horizontal,
                                  verticalAccuracy: vertical, timestamp: Date(timeIntervalSince1970: 0))
        return AppleInput.comparison(location, measuredMS: 0, receivedMS: 0)
    }
    guard sample(-1, 4) == nil, let missing = sample(3, 0), let system = sample(3, 4)
    else { fatalError("Unexpected location validity") }
    precondition(missing.has_msl == 0 && missing.has_vertical_error == 0)
    precondition(system.has_msl == 1 && system.has_vertical_error == 1 && system.vertical_error_m == 4)

    if #available(iOS 15, macOS 12, watchOS 8, tvOS 15, *) {
        let info = CLLocationSourceInformation(softwareSimulationState: true, andExternalAccessoryState: false)
        let mock = CLLocation(coordinate: CLLocationCoordinate2D(latitude: 37, longitude: 127),
                              altitude: 0, horizontalAccuracy: 3, verticalAccuracy: 4,
                              course: 0, courseAccuracy: 1, speed: 0, speedAccuracy: 1,
                              timestamp: Date(timeIntervalSince1970: 0), sourceInfo: info)
        precondition(AppleInput.comparison(mock, measuredMS: 0, receivedMS: 0) == nil)
    }

    // Deliberately misroute one synthetic fix to verify the exclusion policy.
    let excluded = try independent.push(system)
    precondition(excluded.reason == hpExcluded && excluded.has_position == 0 && excluded.altitude == nil)
    let zero = try comparison.push(system)
    precondition(zero.has_source == 1 && zero.source == hpSystemSource && zero.positionAltitude == 0)
    precondition(zero.has_vertical_measured_ms == 1 && zero.vertical_measured_ms == 0)
}

func checkXYZ() throws {
    let track = try Positioning()
    defer { track.close() }

    var fix = hp_v2_event(kind: hpFix, measuredMS: 1000, receivedMS: 1000)
    fix.latitude_deg = 37
    fix.longitude_deg = 127
    fix.horizontal_error_m = 3
    fix.has_msl = 1
    fix.msl_m = 50
    _ = try track.push(fix)
    let baseline = try track.push(AppleInput.pressure(kPa: 100, measuredMS: 1000, receivedMS: 1000))
    precondition(baseline.up == 0)

    var motion = hp_v2_event(kind: hpMotion, measuredMS: 2000, receivedMS: 2000, source: hpInertialSource)
    motion.east_m = 3
    motion.north_m = 4
    motion.error_m = 0.5
    let moved = try track.push(motion)
    precondition(moved.synchronized == 0 && moved.altitude == 50 && moved.positionAltitude == nil)
    let unsynchronized = try moved.xyz()
    precondition(unsynchronized == nil)
    let snapshot = try track.push(AppleInput.pressure(kPa: 99.964, measuredMS: 2000, receivedMS: 2000))
    guard let east = snapshot.east, let north = snapshot.north, let up = snapshot.up, let altitude = snapshot.altitude
    else { fatalError("Missing XYZ") }
    precondition(east == 3 && north == 4 && abs(up - 3.0368645) < 1e-6)
    precondition(abs(altitude - 53.0368645) < 1e-6 && snapshot.positionAltitude == altitude)
    precondition(snapshot.has_position == 1 && snapshot.synchronized == 1)
    guard let point = try snapshot.xyz() else { fatalError("Missing combined coordinates") }
    precondition(point.x_m == east && point.y_m == north && point.z_m == up)
    precondition(point.reference_ms == 1000 && point.horizontal_ms == 2000 && point.vertical_ms == 2000)
    var horizontalOnly = hp_v2_event(kind: hpFix, measuredMS: 2100, receivedMS: 2100)
    horizontalOnly.latitude_deg = fix.latitude_deg
    horizontalOnly.longitude_deg = fix.longitude_deg
    horizontalOnly.horizontal_error_m = 3
    let freshOrigin = try track.push(horizontalOnly)
    let differentOrigins = try freshOrigin.xyz()
    precondition(freshOrigin.synchronized == 1 && freshOrigin.up != nil && differentOrigins == nil)
    print(String(format: "Synthetic E=%.1f N=%.1f U=%.6f MSL=%.6f m", east, north, up, altitude))

    let revoked = try track.push(hp_v2_event(kind: hpRevoke, measuredMS: 3000, receivedMS: 3000))
    precondition(revoked.state == hpDisabled && revoked.has_position == 0 && revoked.east == nil)
    precondition(revoked.altitude == nil && revoked.up == nil)
    let grant = hp_v2_event(kind: hpGrant, measuredMS: 4000, receivedMS: 4000)
    let granted = try track.push(grant)
    precondition(granted.has_position == 0 && granted.up == nil)

    let status = track.close()
    precondition(status == hpOK)
    do {
        _ = try track.push(grant)
        fatalError("Push after close succeeded")
    } catch PositioningError.closed {}
}

try checkSources()
try checkXYZ()
print("Swift binding checks passed")
